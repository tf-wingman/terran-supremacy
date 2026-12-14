//! Isolated, text-only working copies for new projects. No host file tool is
//! exposed to the model. It proposes changes to an in-memory snapshot.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use station::work::Delta;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

pub mod tools;

const MAX_FILES: usize = 1024;
const MAX_FILE: usize = 1024 * 1024;
const MAX_TOTAL: usize = 16 * MAX_FILE;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tree(BTreeMap<String, String>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Change {
    pub path: String,
    before: Option<String>,
    after: Option<String>,
}

fn valid(path: &str) -> bool {
    path.len() <= 240
        && path.split('/').all(|part| {
            matches!(part, ".gitignore" | ".dockerignore")
                || (!part.is_empty()
                    && !part.starts_with('.')
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-+@.[]()".contains(&b)))
        })
}

impl Tree {
    /// Hash length-delimited pairs in BTreeMap order. This identifies the
    /// exact input tree independently of graph revision and review order.
    pub fn fingerprint(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        for (path, body) in &self.0 {
            for part in [path, body] {
                hash.update((part.len() as u64).to_be_bytes());
                hash.update(part.as_bytes());
            }
        }
        format!("{:x}", hash.finalize())
    }

    pub fn paths(&self) -> impl Iterator<Item = &String> {
        self.0.keys()
    }

    pub fn read(&self, path: &str) -> Option<&str> {
        self.0.get(path).map(String::as_str)
    }

    pub fn set(&mut self, path: &str, body: Option<String>) -> Result<()> {
        ensure!(
            valid(path),
            "Use a project-relative source path without hidden or parent directories"
        );
        if let Some(text) = body {
            ensure!(
                text.len() <= MAX_FILE && !text.contains('\0'),
                "Expected a text file up to 1 MiB"
            );
            let mut total = text.len();
            for (p, s) in &self.0 {
                if p != path {
                    total += s.len();
                    ensure!(
                        !Path::new(path).starts_with(p) && !Path::new(p).starts_with(path),
                        "A file would shadow a directory"
                    );
                }
            }
            ensure!(total <= MAX_TOTAL, "Project exceeds 16 MiB of source");
            ensure!(
                self.0.len() < MAX_FILES || self.0.contains_key(path),
                "Too many project files"
            );
            self.0.insert(path.to_owned(), text);
        } else {
            self.0.remove(path).context("File not found")?;
        }
        Ok(())
    }

    pub fn changes(&self, next: &Self) -> Vec<Change> {
        self.paths()
            .chain(next.paths().filter(|k| !self.0.contains_key(*k)))
            .filter(|p| self.0.get(*p) != next.0.get(*p))
            .map(|p| Change {
                path: p.clone(),
                before: self.0.get(p).cloned(),
                after: next.0.get(p).cloned(),
            })
            .collect()
    }

    /// Multiple agents can merge disjoint paths from the same starting revision.
    pub fn merge(&self, changes: &[Change]) -> Result<Self> {
        let mut next = self.clone();
        for change in changes {
            ensure!(
                self.0.get(&change.path) == change.before.as_ref(),
                "Conflict in {}. Re-run against the current files",
                change.path
            );
            next.set(&change.path, change.after.clone())?;
        }
        Ok(next)
    }

    pub fn stage(&self, root: &Path) -> Result<TempDir> {
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let staged = builder
            .prefix(".terran-")
            .tempdir_in(root.parent().context("No project parent")?)?;
        for (path, content) in &self.0 {
            ensure!(valid(path), "Invalid project path");
            let file = staged.path().join(path);
            fs::create_dir_all(file.parent().unwrap())?;
            fs::write(file, content)?;
        }
        Ok(staged)
    }

    /// Reject an unexpected file, empty directory, symlink or externally edited
    /// source. Never ingest unrelated material from the host into a prompt.
    pub fn verify(&self, root: &Path) -> Result<()> {
        ensure!(
            root.canonicalize()? == root && root.parent().is_some(),
            "Select a dedicated workspace directory"
        );
        let mut pending = vec![root.to_path_buf()];
        let mut count = 0;
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let file = entry.path();
                let key = file
                    .strip_prefix(root)?
                    .to_str()
                    .context("Unexpected workspace entry")?;
                if entry.file_type()?.is_dir() {
                    ensure!(
                        self.paths().any(|p| Path::new(p).starts_with(key)),
                        "Unmanaged directory {key}"
                    );
                    pending.push(file);
                } else {
                    let expected = self
                        .read(key)
                        .context("Use an empty or IDE-managed project folder")?;
                    ensure!(
                        entry.file_type()?.is_file()
                            && entry.metadata()?.len() == expected.len() as u64
                            && fs::read(&file)? == expected.as_bytes(),
                        "External change to {key}. Preserving local files"
                    );
                    count += 1;
                }
            }
        }
        ensure!(
            count == self.0.len(),
            "Files missing from the project directory"
        );
        Ok(())
    }

    pub fn replace(&self, root: &Path, next: &Tree) -> Result<Switch> {
        self.verify(root)?;
        let stage = next.stage(root)?;
        swap(root, stage.path())?;
        let guard = Switch {
            root: root.to_owned(),
            old: Some(stage),
        };
        self.verify(guard.old.as_ref().unwrap().path())?;
        Ok(guard)
    }
}

#[cfg(target_os = "linux")]
fn swap(a: &Path, b: &Path) -> Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    renameat_with(CWD, a, CWD, b, RenameFlags::EXCHANGE)?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn swap(_: &Path, _: &Path) -> Result<()> {
    anyhow::bail!("This workbench needs Linux directory exchange")
}

/// Roll back a directory exchange if the companion database update fails.
pub struct Switch {
    root: PathBuf,
    old: Option<TempDir>,
}

impl Switch {
    pub fn commit(mut self) {
        self.old.take();
    }
}

impl Drop for Switch {
    fn drop(&mut self) {
        if let Some(old) = self.old.take()
            && let Err(e) = swap(&self.root, old.path())
        {
            eprintln!(
                "Rollback failed ({e}). Previous tree preserved at {}",
                old.keep().display()
            );
        }
    }
}

impl Change {
    // Compute the index from the original changes. A line of deleted SQL can
    // itself look exactly like a file header in a unified diff.
    pub fn render(changes: &[Self]) -> (String, Vec<Delta>) {
        let mut patch = String::new();
        let mut sections = Vec::with_capacity(changes.len());
        let mut line = 0;
        for change in changes {
            let text = similar::TextDiff::from_lines(
                change.before.as_deref().unwrap_or(""),
                change.after.as_deref().unwrap_or(""),
            );
            let mut section = Delta {
                path: change.path.clone(),
                line,
                added: 0,
                removed: 0,
            };
            for op in text.iter_all_changes() {
                match op.tag() {
                    similar::ChangeTag::Insert => section.added += 1,
                    similar::ChangeTag::Delete => section.removed += 1,
                    similar::ChangeTag::Equal => (),
                }
            }
            let name = |exists: bool| {
                if exists {
                    change.path.as_str()
                } else {
                    "/dev/null"
                }
            };
            let old = name(change.before.is_some());
            let new = name(change.after.is_some());
            let mut file = text.unified_diff().header(old, new).to_string();
            if file.is_empty() {
                // Creating or removing an empty file still needs a review row.
                file = format!("--- {old}\n+++ {new}\n");
            }
            line += file.lines().count();
            patch.push_str(&file);
            sections.push(section);
        }
        (patch, sections)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_sections_preserve_empty_files_and_ignore_header_like_content() {
        let old = with("a", "-- header\nkeep\n");
        let mut new = with("a", "++ header\nkeep\nmore\n");
        new.set("b", Some(String::new())).unwrap();
        let (patch, index) = Change::render(&old.changes(&new));
        assert_eq!(index.len(), 2);
        assert_eq!((index[0].added, index[0].removed), (2, 1));
        assert_eq!((index[1].added, index[1].removed), (0, 0));
        assert_eq!(patch.lines().nth(index[1].line + 1), Some("+++ b"));
        assert!(patch.contains("--- header\n+++ header"));
    }

    #[test]
    fn source_fingerprints_are_order_independent_and_include_paths() {
        let mut a = with("a", "bc");
        let mut b = with("d", "ef");
        assert_ne!(a.fingerprint(), with("ab", "c").fingerprint());
        a.set("d", Some("ef".into())).unwrap();
        b.set("a", Some("bc".into())).unwrap();
        assert_eq!(a.fingerprint(), b.fingerprint());
        b.set("a", Some("x".into())).unwrap();
        assert_ne!(a.fingerprint(), b.fingerprint());
    }

    fn with(path: &str, text: &str) -> Tree {
        let mut tree = Tree::default();
        tree.set(path, Some(text.to_owned())).unwrap();
        tree
    }

    #[test]
    fn edits_are_bounded_and_relative() {
        let mut t = with("src/first.rs", "fn main() {}");
        for path in [
            "",
            "/",
            "../secret",
            "src//foo",
            ".env",
            "foo/../path",
            ".git/config",
            "src",
            "src/first.rs/nested",
            "a\\b",
            "name\n",
        ] {
            assert!(t.set(path, Some("x".into())).is_err(), "{path}");
        }
        assert!(t.set("large", Some("a".repeat(MAX_FILE + 1))).is_err());
        assert_eq!(t.paths().count(), 1);
    }

    #[test]
    fn independent_changes_merge_and_overlapping_ones_conflict() {
        let root = Tree::default();
        let a = with("frontend/app.ts", "hello");
        let b = with("backend/app.py", "world");
        let patch = root.changes(&a);
        assert!(Change::render(&patch).0.contains("+hello"));
        let merged = b.merge(&patch).unwrap();
        assert_eq!(merged.paths().count(), 2);
        assert!(merged.merge(&patch).is_err());
        assert_eq!(merged.merge(&a.changes(&root)).unwrap(), b);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn disk_exchange_commits_or_reverts_and_discard_preserves_unmanaged_data() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("project");
        fs::create_dir(&root).unwrap();
        let old = Tree::default();
        let next = with("src/first.txt", "hello");
        {
            let _failed = old.replace(&root, &next).unwrap();
            next.verify(&root).unwrap();
        }
        old.verify(&root).unwrap();
        old.replace(&root, &next).unwrap().commit();
        let extra = root.join("user.txt");
        fs::write(&extra, "keep").unwrap();
        assert!(next.replace(&root, &old).is_err());
        assert_eq!(fs::read_to_string(&extra).unwrap(), "keep");
        fs::remove_file(&extra).unwrap();
        let file = root.join("src/first.txt");
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink("/dev/null", file).unwrap();
        assert!(next.replace(&root, &old).is_err());
    }
}
