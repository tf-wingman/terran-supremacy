//! Model output is data. Only the server reads or materializes a managed release.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use station::Id;
use std::collections::{BTreeMap, BTreeSet};

mod storage;
pub use storage::{file, publish, source};

type Tree = BTreeMap<String, String>;
const MAX_FILES: usize = 256;
const MAX_FILE: usize = 128 * 1024;
const MAX_TOTAL: usize = 512 * 1024;
const DOCS: &str = "DIRECTIVES";
const MAX_DOCS: usize = 4096;
const MAX_HISTORY: usize = 8 * 1024 * 1024;

/// Shared structured-output contract for both local agent runtimes.
pub fn schema() -> Value {
    json!({
        "type":"object", "additionalProperties":false, "required":["summary","files"],
        "properties":{
            "summary":{"type":"string"},
            "files":{"type":"array", "items":{
                "type":"object", "additionalProperties":false, "required":["path","content"],
                "properties":{"path":{"type":"string"}, "content":{"type":"string"}}
            }}
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal<'a> {
    summary: &'a str,
    #[serde(borrow)]
    files: Vec<Edit<'a>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit<'a> {
    path: &'a str,
    content: &'a str,
}

fn sensitive(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let stem = name.split('.').next().unwrap_or_default();
    matches!(
        stem,
        "id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519" | "authorized_keys" | "kubeconfig"
    ) || matches!(
        name.as_str(),
        "auth.json" | "service-account.json" | "service_account.json"
    ) || name.split(['.', '-', '_']).any(|word| {
        matches!(
            word,
            "env"
                | "secret"
                | "secrets"
                | "credentials"
                | "credential"
                | "passwd"
                | "password"
                | "token"
                | "tokens"
                | "pem"
                | "key"
                | "keystore"
                | "jks"
                | "p12"
                | "pfx"
                | "apikey"
        )
    })
}

fn source_path(path: &str) -> Result<()> {
    ensure!(
        path.len() <= 240 && path.split('/').count() <= 16,
        "A source path may have up to 240 bytes and 16 components"
    );
    for part in path.split('/') {
        ensure!(
            !part.is_empty()
                && !part.starts_with(['.', '-'])
                && !part.ends_with('.')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-+@.[]()".contains(&b)),
            "Use a relative source path with simple names and no hidden or parent directories"
        );
        ensure!(
            !part.eq_ignore_ascii_case(DOCS),
            "DIRECTIVES belongs to the server"
        );
        ensure!(
            !sensitive(part),
            "Credential files cannot be used as source"
        );
    }
    Ok(())
}

fn document_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 64
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

fn text(path: &str, body: &str) -> Result<()> {
    ensure!(body.len() <= MAX_FILE, "{path} exceeds 128 KiB");
    ensure!(
        !body
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')),
        "Expected plain UTF-8 text in {path}"
    );
    Ok(())
}

/// Validate the complete replacement set against the previous snapshot. All
/// changes are in memory until the entire proposal passes.
fn merge(tree: &mut Tree, output: &Value) -> Result<Vec<String>> {
    let proposal = Proposal::deserialize(output).context("Invalid implementation response")?;
    ensure!(
        !proposal.summary.trim().is_empty(),
        "Missing implementation summary"
    );
    text("Implementation summary", proposal.summary)?;
    ensure!(
        (1..=MAX_FILES).contains(&proposal.files.len()),
        "Expected 1–256 file edits"
    );
    let mut changed = Vec::new();
    let mut seen = BTreeSet::new();
    let mut bytes = 0;
    for Edit { path, content } in proposal.files {
        source_path(path)?;
        ensure!(seen.insert(path), "Duplicate edit for {path}");
        text(path, content)?;
        bytes += content.len();
        ensure!(bytes <= MAX_TOTAL, "File edits exceed 512 KiB");
        if tree.get(path).is_none_or(|old| old != content) {
            changed.push(path.to_string());
            tree.insert(path.to_string(), content.to_string());
        }
    }
    ensure!(
        !changed.is_empty(),
        "Implementation produced no source changes"
    );
    let code = tree
        .iter()
        .filter(|(path, _)| !path.starts_with("DIRECTIVES/"));
    ensure!(
        code.clone().count() <= MAX_FILES,
        "Release exceeds 256 source files"
    );
    ensure!(
        code.map(|(_, body)| body.len()).sum::<usize>() <= MAX_TOTAL,
        "Release exceeds 512 KiB of source"
    );
    for path in tree.keys() {
        for (i, _) in path.match_indices('/') {
            ensure!(
                !tree.contains_key(&path[..i]),
                "A file shadows a directory in {path}"
            );
        }
    }
    Ok(changed)
}

fn add_documents(tree: &mut Tree, run: Id, documents: &[(&str, &str)]) -> Result<()> {
    ensure!(documents.len() <= MAX_DOCS, "Too many release documents");
    let mut bytes = 0;
    for &(slug, body) in documents {
        ensure!(document_slug(slug), "Use a simple document slug");
        let path = format!("{DOCS}/{run}/{slug}.md");
        text(&path, body)?;
        bytes += body.len();
        ensure!(bytes <= MAX_HISTORY, "Release documents exceed 8 MiB");
        ensure!(!tree.contains_key(&path), "Duplicate document {slug}");
        tree.insert(path, body.to_string());
    }
    let docs = tree
        .iter()
        .filter(|(path, _)| path.starts_with("DIRECTIVES/"));
    ensure!(
        docs.clone().count() <= MAX_DOCS,
        "Too many archived documents"
    );
    ensure!(
        docs.map(|(_, body)| body.len()).sum::<usize>() <= MAX_HISTORY,
        "Document history exceeds 8 MiB"
    );
    Ok(())
}

#[cfg(test)]
mod tests;
