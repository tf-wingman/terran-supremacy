use super::*;
use std::{fs, os::unix::fs::symlink};
use tokio::net::TcpListener;

#[test]
fn rejects_noncanonical_paths_and_private_resources() {
    let prefix = format!("/preview/{}/{}/", Id::now_v7(), Id::now_v7());
    assert!(release(&prefix).is_some());
    assert!(release(&format!("{prefix}assets/site-2.min.css")).is_some());
    assert!(release("/preview/no/no/index.html").is_none());
    for path in [
        ".env",
        "../index.html",
        "/index.html",
        "a//b",
        "a/./b",
        "a\\b",
        "%2e%2e/private.js",
        "a%2fb",
    ] {
        assert!(release(&format!("{prefix}{path}")).is_none(), "{path}");
    }
    for path in ["README.md", "Cargo.toml", "session.json", "private.key"] {
        assert_eq!(mime(path), None);
    }
}

async fn fixture(index: &str) -> (tempfile::TempDir, u16, Id, Id) {
    let (project, run) = (Id::now_v7(), Id::now_v7());
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let dir = root.join(project.to_string()).join(run.to_string());
    fs::create_dir_all(dir.join("assets")).unwrap();
    fs::write(dir.join("index.html"), index).unwrap();
    fs::write(dir.join("assets/site.css"), "body{color:navy}").unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, router(root, port)).await.unwrap() });
    (temp, port, project, run)
}

#[tokio::test]
async fn the_preview_cannot_bypass_source_permissions() {
    let (tmp, port, project, run) = fixture("OK").await;
    let dir = tmp.path().join(project.to_string()).join(run.to_string());
    let secret = tmp.path().join("sensitive.js");
    fs::write(&secret, "secret").unwrap();
    symlink(&secret, dir.join("linked.js")).unwrap();
    fs::hard_link(&secret, dir.join("hard.js")).unwrap();
    fs::write(dir.join("credentials.js"), "secret").unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for file in ["linked.js", "hard.js", "credentials.js"] {
        let response = client
            .get(format!("{}{file}", url(port, project, run)))
            .header("Sec-Fetch-Dest", "script")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 404);
    }
}

#[tokio::test]
async fn release_gets_an_isolated_outer_page_and_no_control_plane_routes() {
    let (_tmp, port, project, run) = fixture("<title>generated</title>").await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let root = url(port, project, run);
    let index = format!("{root}index.html");
    let shell = client.get(&root).send().await.unwrap();
    assert_eq!(shell.status(), 200);
    assert!(
        shell.headers()["Content-Security-Policy"]
            .to_str()
            .unwrap()
            .contains(&format!("frame-src {root};"))
    );
    assert_eq!(shell.text().await.unwrap(), SHELL);
    let response = client
        .get(&index)
        .header("Sec-Fetch-Dest", "iframe")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let csp = response.headers()["Content-Security-Policy"]
        .to_str()
        .unwrap();
    assert!(csp.contains("sandbox allow-scripts") && !csp.contains("allow-same-origin"));
    assert!(csp.contains("connect-src 'none'") && csp.contains("form-action 'none'"));
    assert!(csp.contains("webrtc 'block'"));
    assert_eq!(response.text().await.unwrap(), "<title>generated</title>");
    let css = client
        .get(format!("{root}assets/site.css"))
        .header("Sec-Fetch-Dest", "style")
        .send()
        .await
        .unwrap();
    assert_eq!(css.text().await.unwrap(), "body{color:navy}");
    for (request, status) in [
        (client.post(&root), 405),
        (client.get(&index).header("Sec-Fetch-Dest", "document"), 403),
        (client.get(&root).header("Host", "invalid.local"), 403),
        (client.get(&root).header("Origin", "http://localhost"), 403),
        (
            client
                .get(&root)
                .header("Origin", format!("http://127.0.0.1:{port}"))
                .header("Origin", "null"),
            403,
        ),
        (client.get(&root).header("Origin", "null"), 403),
        (client.get(url(port, project, Id::now_v7())), 404),
        (
            client.get(format!("http://127.0.0.1:{port}/api/projects")),
            404,
        ),
    ] {
        assert_eq!(request.send().await.unwrap().status(), status);
    }
}

/// Run with cargo test -p terran-server disposable_browser -- --ignored
#[tokio::test]
#[ignore = "requires agent-browser and /usr/bin/chromium"]
async fn disposable_browser_operates_only_the_selected_release() {
    // A JavaScript fetch rejection alone doesn't distinguish a blocked request
    // from a CORS error after the other server has already received its data.
    use std::sync::atomic::{AtomicBool, Ordering};
    let sensor = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let outside = format!("http://{}", sensor.local_addr().unwrap());
    let reached = Arc::new(AtomicBool::new(false));
    let record = reached.clone();
    tokio::spawn(async move {
        let trap = Router::new().fallback(move || {
            record.store(true, Ordering::SeqCst);
            async { "Unexpected request" }
        });
        axum::serve(sensor, trap).await.unwrap();
    });
    let (temp, port, project, run) = fixture(&format!(
        r#"<!doctype html>
        <link rel="stylesheet" href="./assets/site.css">
        <form id="form">
          <label>Task<input id="task"></label>
          <button>Add task</button>
        </form>
        <h1 id="summary"></h1>
        <p id="scope"></p>
        <img src="{outside}/image" alt="">
        <a id="outside" href="{outside}/leave">Outside preview</a>
        <script src="./assets/tasks.js"></script>"#
    ))
    .await;
    let script = temp
        .path()
        .join(project.to_string())
        .join(run.to_string())
        .join("assets/tasks.js");
    fs::write(script, r#"
        const report = document.getElementById('scope');
        report.textContent = getComputedStyle(document.body).color;
        try { localStorage.setItem('key','demo') } catch { report.textContent += ' storage blocked' }
        fetch(document.getElementById('outside').href).catch(() => { report.textContent += ' network blocked' });
        document.getElementById('form').onsubmit = event => {
          event.preventDefault();
          document.getElementById('summary').textContent = 'Added ' + document.getElementById('task').value;
        };"#).unwrap();
    let tree = browse(port, project, run, "open", "", "").await.unwrap();
    let reference = |name: &str| {
        let row = tree.lines().find(|line| line.contains(name)).unwrap();
        let id = row.split_once("ref=").unwrap().1.split(']').next().unwrap();
        format!("@{id}")
    };
    assert!(
        tree.contains("rgb(0, 0, 128) storage blocked network blocked"),
        "{tree}"
    );
    let field = reference("textbox \"Task\"");
    let button = reference("button \"Add task\"");
    let link = reference("link \"Outside preview\"");
    assert!(
        browse(port, project, Id::now_v7(), "snapshot", "", "")
            .await
            .is_err()
    );
    assert!(
        browse(port, project, run, "fill", &button, "No")
            .await
            .is_err()
    );
    browse(port, project, run, "fill", &field, "Check orbit")
        .await
        .unwrap();
    let updated = browse(port, project, run, "click", &button, "")
        .await
        .unwrap();
    let next = browse(port, project, run, "snapshot", "", "")
        .await
        .unwrap();
    browse(port, project, run, "click", &link, "")
        .await
        .unwrap();
    browse(port, project, run, "close", "", "").await.unwrap();
    assert!(
        !reached.load(Ordering::SeqCst),
        "Request escaped the preview"
    );
    assert!(updated.contains("Added Check orbit"), "{updated}");
    assert!(next.contains("Added Check orbit"), "{next}");
    assert!(
        browse(port, project, run, "snapshot", "", "")
            .await
            .is_err()
    );
}
