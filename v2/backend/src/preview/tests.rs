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

#[test]
fn only_reads_bounded_regular_files_beneath_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("file.js"), "ok").unwrap();
    assert_eq!(read(&root, "file.js").unwrap(), b"ok");
    let alias = dir.path().join("alias");
    symlink("root", &alias).unwrap();
    assert_eq!(read(&alias, "file.js"), None);
    fs::write(dir.path().join("private.js"), "secret").unwrap();
    symlink("../private.js", root.join("symbolic.js")).unwrap();
    symlink("..", root.join("parent")).unwrap();
    fs::hard_link(dir.path().join("private.js"), root.join("hard.js")).unwrap();
    File::create(root.join("large.js"))
        .unwrap()
        .set_len(MAX_ASSET + 1)
        .unwrap();
    for path in [
        "../private.js",
        "parent/private.js",
        "symbolic.js",
        "hard.js",
        "large.js",
        ".",
    ] {
        assert_eq!(read(&root, path), None);
    }
}

async fn fixture(index: &str) -> (tempfile::TempDir, u16, Id, Id) {
    let (project, run) = (Id::now_v7(), Id::now_v7());
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_path_buf();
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
        (client.get(url(port, project, Id::now_v7())), 404),
        (
            client.get(format!("http://127.0.0.1:{port}/api/projects")),
            404,
        ),
    ] {
        assert_eq!(request.send().await.unwrap().status(), status);
    }
}
