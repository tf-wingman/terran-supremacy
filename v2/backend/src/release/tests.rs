use super::*;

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
