//! Collect a diagram inventory into one portable project for Ctrl+O.
use station::{Library, Project, geometry, interchange};
use std::{env, fs, path::PathBuf};

fn assemble(name: String, mut files: Vec<PathBuf>) -> Result<String, String> {
    if files.is_empty() {
        return Err("Supply a project name followed by draw.io files".into());
    }
    files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    let mut project = Project::new(name);
    project.diagrams.clear();
    for path in files {
        let xml = fs::read_to_string(&path).map_err(|e| format!("{} · {e}", path.display()))?;
        let mut imported =
            interchange::from_drawio(&xml).map_err(|e| format!("{} · {e}", path.display()))?;
        // Copied files can share IDs. Keep each file's internal detail links.
        interchange::fresh_ids(&mut imported);
        project.diagrams.extend(imported.diagrams);
    }
    let library = Library {
        revision: 0,
        projects: vec![project],
    };
    library.validate()?;
    let project = &library.projects[0];
    for d in &project.diagrams {
        for e in &d.links {
            if geometry::path(d, e).len() < 2 {
                return Err(format!("{} · no visible path for {}", d.name, e.label));
            }
        }
        eprintln!(
            "{}  ·  {} nodes, {} links",
            d.name,
            d.nodes.len(),
            d.links.len()
        );
    }
    let output = serde_json::to_string_pretty(project).map_err(|e| e.to_string())?;
    if output.len() + 1 > 8 * 1024 * 1024 {
        return Err("Project exceeds the editor's 8 MiB import limit".into());
    }
    Ok(output)
}

fn main() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let name = args
        .next()
        .and_then(|arg| arg.into_string().ok())
        .ok_or("Supply a UTF-8 project name")?;
    println!("{}", assemble(name, args.map(PathBuf::from).collect())?);
    Ok(())
}

#[test]
fn only_export_usable_inventories() {
    assert!(assemble("Project".into(), vec![]).is_err());
    assert!(assemble("Project".into(), vec!["Cargo.toml".into()]).is_err());
}
