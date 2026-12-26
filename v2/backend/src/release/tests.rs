use super::*;
use std::{fs, os::unix::fs::symlink, path::PathBuf};

fn output(files: &[(&str, &str)]) -> Value {
    let files: Vec<_> = files
        .iter()
        .map(|(path, content)| json!({"path":path,"content":content}))
        .collect();
    json!({"summary":"Updated the app", "files":files})
}

#[test]
fn only_accept_the_closed_structured_file_contract() {
    let contract = schema();
    assert_eq!(contract["additionalProperties"], false);
    let edit = &contract["properties"]["files"]["items"];
    assert_eq!(edit["additionalProperties"], false);
    assert_eq!(edit["required"], json!(["path", "content"]));
    let mut unexpected = output(&[("main.rs", "fn main() {}")]);
    unexpected["shell"] = "echo unsafe".into();
    let mut file_extra = output(&[("main.rs", "fn main() {}")]);
    file_extra["files"][0]["delete"] = true.into();
    for malformed in [
        unexpected,
        file_extra,
        json!({}),
        output(&[]),
        json!({"summary":"Delete","files":[{"path":"main.rs","content":null}]}),
        output(&[("a", "first"), ("a", "second")]),
        output(&[("a/b", "file"), ("a", "directory")]),
        output(&[("a", "null\0byte")]),
        output(&[("a", "\u{7f}control")]),
        output(&[("index.html", &"z".repeat(MAX_FILE + 1))]),
    ] {
        assert!(merge(&mut Tree::new(), &malformed).is_err());
    }
}

#[test]
fn disallow_ambiguous_paths_and_local_credentials() {
    for path in [
        "",
        "/root",
        "../escape",
        "a/../escape",
        "./index.html",
        "dir/",
        "dir//nested",
        "a\\b",
        "C:/windows",
        "name.",
        "a/b\n",
        "shell;touch",
        "a/%2e%2e/file",
        "a/.git/config",
        ".env.toml.example",
        "user.CREDENTIALS.json",
        "key.pem",
        "config.env",
        "id_ed25519",
        "Api-Key.txt",
        "src/secret/config",
        "DIRECTIVES/PLAN.md",
        "directives",
        "dir/Directives/file",
    ] {
        assert!(source_path(path).is_err(), "accepted {path:?}");
    }
    for path in [
        "index.html",
        "src/main.rs",
        "Cargo.toml",
        "app/users/[id]/page.tsx",
        "login/auth.js",
    ] {
        source_path(path).unwrap();
    }
}

#[test]
fn source_limits_include_unchanged_files_and_exclude_directives() {
    let mut tree = Tree::new();
    let body = "x".repeat(MAX_FILE);
    for path in ["a", "b", "c", "d"] {
        tree.insert(path.into(), body.clone());
    }
    add_documents(&mut tree, Id::now_v7(), &[("SPEC", &body)]).unwrap();
    let too_big = output(&[("e", "x")]);
    assert!(merge(&mut tree.clone(), &too_big).is_err());
    let result = merge(
        &mut tree,
        &output(&[("a", &body), ("b", "new"), ("dir/c", "extra")]),
    )
    .unwrap();
    assert_eq!(result, ["b", "dir/c"]);
    assert_eq!(tree["c"], body);
    assert!(merge(&mut tree, &output(&[("b", "new")])).is_err());
}

#[test]
fn keep_generated_documents_in_run_specific_directories() {
    let mut tree = Tree::new();
    let (first, second) = (Id::now_v7(), Id::now_v7());
    add_documents(&mut tree, first, &[("PLAN", "initial plan")]).unwrap();
    add_documents(&mut tree, second, &[("PLAN", "another plan")]).unwrap();
    assert_eq!(tree[&format!("DIRECTIVES/{first}/PLAN.md")], "initial plan");
    assert!(add_documents(&mut tree, second, &[("PLAN", "replacement")]).is_err());
    assert!(add_documents(&mut tree, second, &[("../../escape", "bad")]).is_err());
}

fn fixture() -> (tempfile::TempDir, Id, Id, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let (p, r) = (Id::now_v7(), Id::now_v7());
    let release = root.path().join(p.to_string()).join(r.to_string());
    fs::create_dir_all(&release).unwrap();
    (root, p, r, release)
}

#[test]
fn source_context_excludes_dotfiles_credentials_and_history() {
    let (temp, p, r, dir) = fixture();
    let root = temp.path();
    let plan = format!("DIRECTIVES/{r}/PLAN.md");
    fs::create_dir_all(dir.join(&plan).parent().unwrap()).unwrap();
    fs::write(dir.join(&plan), "a plan").unwrap();
    fs::write(dir.join(".env"), "secret").unwrap();
    fs::write(dir.join("key.pem"), "secret").unwrap();
    fs::create_dir(dir.join("src")).unwrap();
    fs::write(dir.join("src/app.js"), "hello").unwrap();
    fs::write(dir.join("src/secrets.json"), "secret").unwrap();
    fs::write(dir.join("index.html"), "hi").unwrap();
    assert_eq!(
        source(root, p, r).unwrap(),
        vec![
            ("index.html".into(), "hi".into()),
            ("src/app.js".into(), "hello".into())
        ]
    );
    assert_eq!(file(root, p, r, "src/app.js").unwrap(), "hello");
    assert_eq!(file(root, p, r, &plan).unwrap(), "a plan");
    for path in [
        ".env",
        "key.pem",
        "src/secrets.json",
        "DIRECTIVES/PLAN.md",
        "src/../.env",
    ] {
        assert!(file(root, p, r, path).is_err());
    }
}

#[test]
fn readers_never_follow_links_or_read_special_files() {
    let (temp, p, r, dir) = fixture();
    let root = temp.path();
    fs::write(root.join("outside.txt"), "private").unwrap();
    let leak = dir.join("leak");
    symlink(root, &leak).unwrap();
    assert!(file(root, p, r, "leak/outside.txt").is_err());
    assert!(source(root, p, r).is_err());
    fs::remove_file(&leak).unwrap();
    symlink(root.join("outside.txt"), &leak).unwrap();
    assert!(file(root, p, r, "leak").is_err());
    assert!(source(root, p, r).is_err());
    fs::remove_file(&leak).unwrap();
    fs::hard_link(root.join("outside.txt"), &leak).unwrap();
    assert!(file(root, p, r, "leak").is_err());
    assert!(source(root, p, r).is_err());
    fs::remove_file(&leak).unwrap();
    rustix::fs::mkfifoat(rustix::fs::CWD, &leak, rustix::fs::Mode::RWXU).unwrap();
    assert!(file(root, p, r, "leak").is_err());
    assert!(source(root, p, r).is_err());
}

#[test]
fn validate_the_whole_release_path_and_bound_external_data() {
    let (temp, p, r, dir) = fixture();
    let root = temp.path();
    let alias = Id::now_v7();
    symlink(&dir, dir.parent().unwrap().join(alias.to_string())).unwrap();
    symlink(dir.parent().unwrap(), root.join(alias.to_string())).unwrap();
    symlink(root, root.join("alias")).unwrap();
    fs::write(dir.join("index.html"), "ok").unwrap();
    assert!(source(root, p, alias).is_err());
    assert!(source(root, alias, r).is_err());
    assert!(file(&root.join("alias"), p, r, "index.html").is_err());
    for bytes in [vec![0xff], vec![0], vec![b'x'; MAX_FILE + 1]] {
        fs::write(dir.join("index.html"), bytes).unwrap();
        assert!(file(root, p, r, "index.html").is_err());
        assert!(source(root, p, r).is_err());
    }
}
