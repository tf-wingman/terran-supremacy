//! PostgreSQL persistence for the shared diagram library.
//! The wire format is nested. The database keeps typed rows with stable IDs.
use anyhow::{Result, bail};
use serde::Serialize;
use sqlx::{Connection, PgConnection, PgPool, types::Json};
use station::{Id, Library};

/// Call inside a transaction before checking a plan or its locked objects.
/// Planning, approval and editing must all acquire this row first.
pub async fn lock(connection: &mut PgConnection) -> Result<()> {
    sqlx::query("SELECT id FROM design.library FOR UPDATE")
        .fetch_one(connection)
        .await?;
    Ok(())
}

/// One statement gives a coherent MVCC snapshot even outside a transaction.
/// Aggregate links and nodes separately so joining them never duplicates shapes.
pub async fn load(connection: &mut PgConnection) -> Result<Library> {
    let Json(library) = sqlx::query_scalar::<_, Json<Library>>(
        "WITH nodes AS (
            SELECT n.diagram_id, json_agg(json_build_object(
                'id', n.id, 'kind', k.code, 'label', n.label, 'stack', n.stack,
                'note', n.note, 'x', n.x, 'y', n.y, 'w', n.width, 'h', n.height,
                'locked', n.locked, 'detail', n.detail_diagram_id, 'color', n.color
            ) ORDER BY n.ordinal) AS items
            FROM design.node n JOIN design.node_kind k ON k.id = n.node_kind_id
            GROUP BY n.diagram_id
        ), links AS (
            SELECT diagram_id, json_agg(json_build_object(
                'id', id, 'from', source_node_id, 'to', target_node_id,
                'from_port', from_port, 'to_port', to_port,
                'kind', link_kind, 'cardinality', cardinality, 'trace', trace,
                'label', label, 'note', note, 'route', route, 'arrows', arrows,
                'color', color, 'locked', locked,
                'bend', CASE WHEN bend_x IS NOT NULL THEN json_build_array(bend_x, bend_y) END
            ) ORDER BY ordinal) AS items
            FROM design.link GROUP BY diagram_id
        ), pages AS (
            SELECT d.project_id, json_agg(json_build_object(
                'id', d.id, 'name', d.name, 'locked', d.locked,
                'nodes', coalesce(n.items, '[]'), 'links', coalesce(l.items, '[]')
            ) ORDER BY d.ordinal) AS items
            FROM design.diagram d
            LEFT JOIN nodes n ON n.diagram_id = d.id
            LEFT JOIN links l ON l.diagram_id = d.id
            GROUP BY d.project_id
        ), projects AS (
            SELECT p.library_id, json_agg(json_build_object(
                'id', p.id, 'name', p.name, 'diagrams', coalesce(d.items, '[]')
            ) ORDER BY p.ordinal) AS items
            FROM design.project p LEFT JOIN pages d ON d.project_id = p.id
            GROUP BY p.library_id
        )
        SELECT json_build_object('revision', l.revision, 'projects', coalesce(p.items, '[]'))
        FROM design.library l LEFT JOIN projects p ON p.library_id = l.id",
    )
    .fetch_one(connection)
    .await?;
    library.validate().map_err(anyhow::Error::msg)?;
    Ok(library)
}

/// Competing servers may start at once. Only the winner of the singleton
/// insert writes its example, and no client sees a half-created library.
pub async fn seed(pool: &PgPool, initial: &Library) -> Result<()> {
    let mut tx = pool.begin().await?;
    let inserted = sqlx::query_scalar::<_, Id>(
        "INSERT INTO design.library(revision) VALUES ($1) ON CONFLICT DO NOTHING RETURNING id",
    )
    .bind(initial.revision)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(id) = inserted {
        initial.validate().map_err(anyhow::Error::msg)?;
        persist(&mut tx, id, initial).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The caller's transaction retains its lock after this savepoint. On a bare
/// connection the same operation is a transaction in its own right.
pub async fn save(connection: &mut PgConnection, library: &Library) -> Result<i64> {
    library.validate().map_err(anyhow::Error::msg)?;
    let mut tx = connection.begin().await?;
    let Some((id, revision)) = sqlx::query_as::<_, (Id, i64)>(
        "UPDATE design.library SET revision = revision + 1, updated_at = now()
         WHERE revision = $1 RETURNING id, revision",
    )
    .bind(library.revision)
    .fetch_optional(&mut *tx)
    .await?
    else {
        // Dropping a SQLx transaction queues ROLLBACK until the next query.
        // A losing writer must release its lock even if the caller goes idle.
        tx.rollback().await?;
        bail!("The diagram library has changed. Reload before saving.");
    };
    persist(&mut tx, id, library).await?;
    tx.commit().await?;
    Ok(revision)
}

// Use one batch per table, including empty tables. Each bound JSON array is
// unpacked immediately into typed columns. Unchanged rows keep their MVCC
// version and timestamps. Delete only after all moves and rewires are complete
// so cascades cannot discard a row that has acquired a new parent.
#[derive(Serialize)]
struct Placed<'a, T> {
    project_id: Id,
    diagram_id: Id,
    ordinal: usize,
    #[serde(flatten)]
    item: &'a T,
}

async fn persist(db: &mut PgConnection, id: Id, library: &Library) -> Result<()> {
    let mut projects = vec![];
    let mut diagrams = vec![];
    let mut nodes = vec![];
    let mut links = vec![];
    for (i, p) in library.projects.iter().enumerate() {
        projects.push(serde_json::json!({"id":p.id, "name":p.name, "ordinal":i}));
        for (j, d) in p.diagrams.iter().enumerate() {
            diagrams.push(serde_json::json!({
                "id":d.id, "project_id":p.id, "name":d.name, "locked":d.locked, "ordinal":j,
            }));
            for (ordinal, item) in d.nodes.iter().enumerate() {
                nodes.push(Placed {
                    project_id: p.id,
                    diagram_id: d.id,
                    ordinal,
                    item,
                });
            }
            for (ordinal, item) in d.links.iter().enumerate() {
                links.push(Placed {
                    project_id: p.id,
                    diagram_id: d.id,
                    ordinal,
                    item,
                });
            }
        }
    }

    sqlx::query(
        "MERGE INTO design.project p
         USING jsonb_to_recordset($1) AS r(id uuid, name text, ordinal integer)
         ON p.id = r.id
         WHEN MATCHED AND (p.name, p.ordinal) IS DISTINCT FROM (r.name, r.ordinal)
            THEN UPDATE SET name = r.name, ordinal = r.ordinal, updated_at = now()
         WHEN NOT MATCHED THEN INSERT (id, library_id, name, ordinal)
            VALUES (r.id, $2, r.name, r.ordinal)",
    )
    .bind(Json(projects))
    .bind(id)
    .execute(&mut *db)
    .await?;

    sqlx::query(
        "MERGE INTO design.diagram d
         USING jsonb_to_recordset($1) AS r(id uuid, project_id uuid, name text, locked boolean, ordinal integer)
         ON d.id = r.id
         WHEN MATCHED AND (d.project_id, d.name, d.locked, d.ordinal)
            IS DISTINCT FROM (r.project_id, r.name, r.locked, r.ordinal)
            THEN UPDATE SET project_id = r.project_id, name = r.name, locked = r.locked,
                ordinal = r.ordinal, updated_at = now()
         WHEN NOT MATCHED THEN INSERT (id, project_id, name, locked, ordinal)
            VALUES (r.id, r.project_id, r.name, r.locked, r.ordinal)",
    )
    .bind(Json(diagrams))
    .execute(&mut *db)
    .await?;

    sqlx::query(
        "MERGE INTO design.node n USING (
            SELECT v.*, k.id AS kind_id
            FROM jsonb_to_recordset($1) AS v(
                id uuid, project_id uuid, diagram_id uuid, detail uuid, kind text, ordinal integer,
                label text, stack text, note text, x real, y real, w real, h real, locked boolean, color smallint
            ) LEFT JOIN design.node_kind k ON k.code = v.kind
         ) r ON n.id = r.id
         WHEN MATCHED AND
            (n.project_id, n.diagram_id, n.detail_diagram_id, n.node_kind_id, n.ordinal,
             n.label, n.stack, n.note, n.x, n.y, n.width, n.height, n.locked, n.color)
            IS DISTINCT FROM
            (r.project_id, r.diagram_id, r.detail, r.kind_id, r.ordinal,
             r.label, r.stack, r.note, r.x, r.y, r.w, r.h, r.locked, r.color)
            THEN UPDATE SET project_id = r.project_id, diagram_id = r.diagram_id,
                detail_diagram_id = r.detail, node_kind_id = r.kind_id, ordinal = r.ordinal,
                label = r.label, stack = r.stack, note = r.note, x = r.x, y = r.y,
                width = r.w, height = r.h, locked = r.locked, color = r.color, updated_at = now()
         WHEN NOT MATCHED THEN INSERT
            (id, project_id, diagram_id, detail_diagram_id, node_kind_id, ordinal,
             label, stack, note, x, y, width, height, locked, color)
            VALUES (r.id, r.project_id, r.diagram_id, r.detail, r.kind_id, r.ordinal,
                    r.label, r.stack, r.note, r.x, r.y, r.w, r.h, r.locked, r.color)",
    )
    .bind(Json(&nodes))
    .execute(&mut *db)
    .await?;

    sqlx::query(
        r#"MERGE INTO design.link l
         USING (SELECT v.*, coalesce(v.kind, 'Bridge') AS link_kind, coalesce(v.trace, '{}') AS path
         FROM jsonb_to_recordset($1) AS v(
            id uuid, diagram_id uuid, "from" uuid, "to" uuid, ordinal integer, label text,
            note text, route text, arrows text, bend real[], locked boolean, color smallint,
            from_port text, to_port text, kind text, cardinality text[], trace jsonb
         )) r ON l.id = r.id
         WHEN MATCHED AND
            (l.diagram_id, l.source_node_id, l.target_node_id, l.ordinal, l.label, l.note,
             l.route, l.arrows, l.bend_x, l.bend_y, l.locked, l.color, l.from_port, l.to_port,
             l.link_kind, l.cardinality, l.trace)
            IS DISTINCT FROM
            (r.diagram_id, r."from", r."to", r.ordinal, r.label, r.note,
             r.route, r.arrows, r.bend[1], r.bend[2], r.locked, r.color, r.from_port, r.to_port,
             r.link_kind, r.cardinality, r.path)
            THEN UPDATE SET diagram_id = r.diagram_id, source_node_id = r."from",
                target_node_id = r."to", ordinal = r.ordinal, label = r.label, note = r.note,
                route = r.route, arrows = r.arrows, bend_x = r.bend[1], bend_y = r.bend[2],
                from_port = r.from_port, to_port = r.to_port,
                link_kind = r.link_kind, cardinality = r.cardinality, trace = r.path,
                locked = r.locked, color = r.color, updated_at = now()
         WHEN NOT MATCHED THEN INSERT
            (id, diagram_id, source_node_id, target_node_id, ordinal, label, note,
             route, arrows, bend_x, bend_y, locked, color, from_port, to_port,
             link_kind, cardinality, trace)
            VALUES (r.id, r.diagram_id, r."from", r."to", r.ordinal, r.label, r.note,
                    r.route, r.arrows, r.bend[1], r.bend[2], r.locked, r.color, r.from_port, r.to_port,
                    r.link_kind, r.cardinality, r.path)"#,
    )
    .bind(Json(&links))
    .execute(&mut *db)
    .await?;

    let projects = &library.projects;
    let keep: [(&str, Vec<Id>); 4] = [
        ("link", links.iter().map(|r| r.item.id).collect()),
        ("node", nodes.iter().map(|r| r.item.id).collect()),
        (
            "diagram",
            projects
                .iter()
                .flat_map(|p| p.diagrams.iter().map(|d| d.id))
                .collect(),
        ),
        ("project", projects.iter().map(|p| p.id).collect()),
    ];
    for (table, ids) in keep {
        sqlx::query(&format!(
            "DELETE FROM design.{table} WHERE NOT (id = ANY($1))"
        ))
        .bind(ids)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
