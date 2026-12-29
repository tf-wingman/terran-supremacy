//! Each test owns a fresh SQLx database, two loopback listeners and a private
//! release tree. The caller selects either the gated fixture or the real CLI.
use anyhow::{Context, Result, ensure};
use reqwest::{Client, Response};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::json;
use sqlx::PgPool;
use station::{
    Id, Kind, Library, Link, Node, Project, Provider,
    fleet::{Phase, RequestPlan, Run},
};
use std::{fs, net::Ipv4Addr, os::unix::fs::PermissionsExt, path::Path, time::Duration};
use tempfile::TempDir;
use tokio::{
    net::TcpListener,
    task::JoinHandle,
    time::{sleep, timeout},
};

pub struct Editor {
    base: String,
    preview_port: u16,
    client: Client,
    root: TempDir,
    tasks: [JoinHandle<()>; 2],
}

impl Editor {
    pub async fn start(pool: PgPool, provider: Provider) -> Result<(Self, Library, RequestPlan)> {
        let project = Project::new("Orbital counter");
        let blank = Library {
            revision: 0,
            projects: vec![project],
        };
        terran_server::store::seed(&pool, &blank).await?;
        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
        let editor = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let preview = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = editor.local_addr()?.port();
        let preview_port = preview.local_addr()?.port();
        let fleet = crate::fleet::Fleet::new(pool, root.path().to_owned(), preview_port);
        let app = crate::api::router(fleet, port);
        let view = terran_server::preview::router(root.path().to_owned(), preview_port);
        let server = Self {
            base: format!("http://127.0.0.1:{port}/api"),
            preview_port,
            client: Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(10))
                .build()?,
            root,
            tasks: [
                tokio::spawn(async move { axum::serve(editor, app).await.unwrap() }),
                tokio::spawn(async move { axum::serve(preview, view).await.unwrap() }),
            ],
        };
        // Exercise the real save endpoint instead of seeding a finished graph.
        let mut library: Library = server.get("library").await?;
        assert_eq!(library, blank);
        let page = &mut library.projects[0].diagrams[0];
        let actor = Node::new(Kind::User, 0., 0.);
        let mut counter = Node::new(Kind::App, 210., 0.);
        counter.label = "Orbital counter".into();
        counter.note = "Start at zero. Keep the count in memory.".into();
        let mut edge = Link::new(actor.id, counter.id);
        edge.note = "Each click on Add orbit increments the count by one.".into();
        page.nodes = vec![actor, counter, Node::new(Kind::Note, 300., 200.)];
        page.links.push(edge);
        let selection = page.scope(&[page.nodes[0].id, page.nodes[1].id]);
        page.set_lock(&selection, true);
        let diagram = page.id;
        library.revision = server.post("library", &library).await?;
        let request = RequestPlan {
            revision: library.revision, diagram, selection, provider,
            instruction: "Build one standalone index.html for Orbital counter using HTML, CSS and classic JavaScript. No external resources. Keep the proposal brief.".into(),
        };
        Ok((server, library, request))
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        Ok(self
            .client
            .get(format!("{}/{path}", self.base))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?)
    }

    pub async fn send(&self, path: &str, body: &impl Serialize) -> Result<Response> {
        Ok(self
            .client
            .post(format!("{}/{path}", self.base))
            .header("x-terran", "editor")
            .json(body)
            .send()
            .await?)
    }

    pub async fn post<T: DeserializeOwned>(&self, path: &str, body: &impl Serialize) -> Result<T> {
        Ok(self
            .send(path, body)
            .await?
            .error_for_status()?
            .json()
            .await?)
    }

    pub async fn wait(&self, id: Id, phase: Phase, limit: Duration) -> Result<Run> {
        let interval = if limit > Duration::from_secs(60) {
            Duration::from_secs(1)
        } else {
            Duration::from_millis(100)
        };
        timeout(limit, async {
            loop {
                let runs: Vec<Run> = self.get("runs").await?;
                let run = runs
                    .into_iter()
                    .find(|r| r.id == id)
                    .context("Missing fleet job")?;
                if run.phase == phase {
                    return Ok(run);
                }
                ensure!(
                    run.phase.active(),
                    "Unexpected {:?}. {}",
                    run.phase,
                    run.progress
                );
                sleep(interval).await;
            }
        })
        .await
        .with_context(|| format!("Timed out waiting for {phase:?}"))?
    }

    pub async fn file(&self, id: Id, path: &str) -> Result<String> {
        self.post("file", &json!({"run":id,"path":path})).await
    }

    pub async fn verify_page(&self, run: &Run) -> Result<String> {
        let html = self.file(run.id, "index.html").await?;
        assert!(!html.trim().is_empty());
        let preview = run.preview.as_ref().context("Missing page preview")?;
        let local = terran_server::preview::url(self.preview_port, run.brief.project_id, run.id);
        assert_eq!(preview, &local);
        let frame = self
            .client
            .get(format!("{preview}index.html"))
            .header("sec-fetch-dest", "iframe")
            .send()
            .await?
            .error_for_status()?;
        assert!(
            frame.headers()["content-security-policy"]
                .to_str()?
                .contains("connect-src 'none'")
        );
        assert_eq!(html, frame.text().await?);
        Ok(html)
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort()
        }
        // Published directories are sealed read-only. Unseal only directories
        // created under this test's private root so TempDir can unlink them.
        fn unseal(dir: &Path) -> std::io::Result<()> {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    unseal(&entry.path())?;
                }
            }
            Ok(())
        }
        let _ = unseal(self.root.path());
    }
}
