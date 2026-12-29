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

fn project_root() -> tempfile::TempDir {
    // macOS normally puts TMPDIR under /var, a symlink to /private/var.
    // Exercise release validation with a physical root on every platform.
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}

fn fixture() -> (tempfile::TempDir, Id, Id, PathBuf) {
    let root = project_root();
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

// Only for test roots generated by publish, without any external links.
fn unseal(dir: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            unseal(&entry.path());
        }
    }
}

#[test]
fn publish_preserves_code_and_document_history_without_shared_inodes() {
    use std::os::unix::fs::MetadataExt;
    let temp = project_root();
    let root = &temp.path().join("new/project-root");
    let (project, r1, r2) = (Id::now_v7(), Id::now_v7(), Id::now_v7());
    let first = output(&[("index.html", "first"), ("src/js/app.js", "copy me")]);
    publish(root, project, r1, None, &first, &[("PLAN", "plan one")]).unwrap();
    let next = output(&[
        ("index.html", "second"),
        ("src/js/app.js", "copy me"),
        ("README.md", "docs"),
    ]);
    let changed = publish(root, project, r2, Some(r1), &next, &[("PLAN", "plan two")]).unwrap();
    assert_eq!(changed, ["index.html", "README.md"]);
    assert_eq!(file(root, project, r1, "index.html").unwrap(), "first");
    assert_eq!(file(root, project, r2, "index.html").unwrap(), "second");
    assert_eq!(file(root, project, r2, "src/js/app.js").unwrap(), "copy me");
    assert_eq!(source(root, project, r2).unwrap().len(), 3);
    let p = root.join(project.to_string());
    for (id, expected) in [(r1, "plan one"), (r2, "plan two")] {
        let path = format!("DIRECTIVES/{id}/PLAN.md");
        assert_eq!(file(root, project, r2, &path).unwrap(), expected);
    }
    for path in ["src/js/app.js", "src/js", "index.html", ""] {
        let a = fs::metadata(p.join(r1.to_string()).join(path)).unwrap();
        let b = fs::metadata(p.join(r2.to_string()).join(path)).unwrap();
        assert_ne!(a.ino(), b.ino());
        assert_eq!(a.mode() & 0o777, if a.is_dir() { 0o500 } else { 0o400 });
        assert_eq!(a.mode(), b.mode());
    }
    unseal(root);
    temp.close().unwrap();
}

#[test]
fn publication_never_replaces_an_empty_directory_or_a_symlink() {
    let (temp, p, r, dir) = fixture();
    let root = temp.path();
    let payload = output(&[("src/lib.rs", "pub fn ok() {}")]);
    assert!(publish(root, p, r, None, &payload, &[("PLAN", "one")]).is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir(&dir).unwrap();
    symlink(root, &dir).unwrap();
    assert!(publish(root, p, r, None, &payload, &[]).is_err());
    assert_eq!(fs::read_link(&dir).unwrap(), root);
    assert_eq!(fs::read_dir(dir.parent().unwrap()).unwrap().count(), 1);
    assert!(!root.join("src").exists());
}

#[test]
fn concurrent_publishers_commit_exactly_one_complete_snapshot() {
    let temp = project_root();
    let root = temp.path();
    let (p, r) = (Id::now_v7(), Id::now_v7());
    let gate = std::sync::Barrier::new(6);
    let winners: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..6)
            .map(|i| {
                let gate = &gate;
                scope.spawn(move || {
                    let body = format!("writer {i}");
                    let payload = output(&[("x", "a"), ("src/a", &body), ("src/b", &body)]);
                    gate.wait();
                    publish(root, p, r, None, &payload, &[("SCOPE", &body)])
                        .ok()
                        .map(|_| body)
                })
            })
            .collect();
        workers
            .into_iter()
            .filter_map(|w| w.join().unwrap())
            .collect()
    });
    assert_eq!(winners.len(), 1);
    for path in ["src/a", "src/b", &format!("DIRECTIVES/{r}/SCOPE.md")] {
        assert_eq!(file(root, p, r, path).unwrap(), winners[0]);
    }
    assert_eq!(fs::read_dir(root.join(p.to_string())).unwrap().count(), 1);
    unseal(root);
    temp.close().unwrap();
}

#[test]
fn fail_closed_before_publishing_bad_input_or_contaminated_baselines() {
    let (temp, p, old, dir) = fixture();
    let root = temp.path();
    let r = Id::now_v7();
    let proposal = output(&[("index.html", "ok")]);
    assert!(publish(root, p, r, None, &proposal, &[("../traversal", "doc")]).is_err());
    assert!(publish(root, p, r, Some(Id::now_v7()), &proposal, &[]).is_err());
    fs::write(dir.join(".env"), "private").unwrap();
    assert!(publish(root, p, r, Some(old), &proposal, &[]).is_err());
    fs::remove_file(dir.join(".env")).unwrap();
    symlink(root, dir.join("external")).unwrap();
    assert!(publish(root, p, r, Some(old), &proposal, &[]).is_err());
    assert_eq!(fs::read_dir(dir.parent().unwrap()).unwrap().count(), 1);
    assert!(!dir.parent().unwrap().join(r.to_string()).exists());
}
