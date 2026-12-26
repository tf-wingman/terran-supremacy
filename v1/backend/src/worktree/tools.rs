//! The worker's only project interface. All paths, including reads, resolve
//! in the job's private tree. The role check is independent of instructions.
use super::Tree;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use station::work::{Scope, Task};

pub struct Editor {
    pub tree: Tree,
    pub baseline: Option<Tree>,
    pub task: Task,
    pub scope: Scope,
}

fn spec(name: &str, description: &str, keys: &[&str]) -> Value {
    let mut props = json!({});
    for key in keys {
        props[key] = if *key == "line" {
            json!({"type":"integer","minimum":1})
        } else {
            json!({"type":"string"})
        };
    }
    json!({"type":"function","name":name,"description":description,"deferLoading":false,
        "inputSchema":{"type":"object","properties":props,"required":keys,"additionalProperties":false}})
}

pub fn definitions(task: Task, comparing: bool) -> Vec<Value> {
    let mut tools = vec![
        spec(
            "project_files",
            "List the current project files and sizes.",
            &[],
        ),
        spec(
            "project_read",
            "Read a project file starting at a one-based line, up to 32000 characters.",
            &["path", "line"],
        ),
        spec(
            "project_search",
            "Find literal text in project files with line numbers.",
            &["text"],
        ),
    ];
    if matches!(task, Task::Review | Task::Repair) && comparing {
        tools.push(spec(
            "project_before",
            "Read the approved version before the proposal, starting at a one-based line.",
            &["path", "line"],
        ));
    }
    if !task.read_only_agent() {
        tools.extend([
            spec("project_write", "Create or replace a complete UTF-8 source file in the assigned area. Directories are implicit.", &["path","content"]),
            spec("project_edit", "Replace one exact, unique occurrence of old with new in an existing project file.", &["path","old","new"]),
            spec("project_remove", "Remove a file from the proposed change.", &["path"]),
        ]);
    }
    tools
}

impl Editor {
    pub fn activity(&self, name: &str, args: &Value, success: bool) -> String {
        let path = args["path"].as_str().filter(|s| super::valid(s));
        if name == "project_read"
            && !success
            && let Some(p) = path
            && self.tree.read(p).is_none()
        {
            return format!(
                "No existing file   /   {}",
                p.chars().take(90).collect::<String>()
            );
        }
        let action = match name {
            "project_files" => "List files",
            "project_search" => "Search source",
            "project_write" => "Write",
            "project_read" | "project_before" => "Read",
            "project_edit" => "Edit",
            "project_remove" => "Remove",
            _ => "Project action",
        };
        let status = if success { "" } else { " · rejected" };
        let detail = path
            .map(|p| format!(" {}", p.chars().take(90).collect::<String>()))
            .unwrap_or_default();
        format!("{action}{detail}{status}")
    }

    pub fn execute(&mut self, name: &str, args: &Value) -> Result<String> {
        let field = |k: &str| args[k].as_str().with_context(|| format!("Expected {k}"));
        match name {
            "project_files" => {
                return Ok(self
                    .tree
                    .paths()
                    .map(|k| format!("{k} ({} bytes)", self.tree.read(k).unwrap().len()))
                    .collect::<Vec<_>>()
                    .join("\n"));
            }
            "project_search" => {
                let needle = field("text")?;
                ensure!(!needle.is_empty(), "Empty search");
                let results = self.tree.paths().flat_map(|path| {
                    self.tree
                        .read(path)
                        .unwrap()
                        .lines()
                        .enumerate()
                        .filter(move |(_, l)| l.contains(needle))
                        .map(move |(i, line)| {
                            format!(
                                "{path}:{}: {}",
                                i + 1,
                                line.chars().take(240).collect::<String>()
                            )
                        })
                });
                return Ok(results.take(80).collect::<Vec<_>>().join("\n"));
            }
            _ => {}
        }
        let path = field("path")?;
        let read = || {
            self.tree
                .read(path)
                .context("File not found. Check project_files")
        };
        if matches!(name, "project_read" | "project_before") {
            let contents = if name == "project_before" {
                ensure!(
                    matches!(self.task, Task::Review | Task::Repair),
                    "Only reviews and revisions can compare versions"
                );
                self.baseline
                    .as_ref()
                    .context("No comparison requested")?
                    .read(path)
                    .context("Absent from approved version")?
            } else {
                read()?
            };
            let start = args["line"].as_u64().unwrap_or(1).saturating_sub(1) as usize;
            let mut result = String::new();
            for (i, line) in contents.lines().enumerate().skip(start) {
                if result.len() + line.len() > 32_000 && !result.is_empty() {
                    result.push_str(&format!("... continue reading at line {}", i + 1));
                    break;
                }
                result.extend(line.chars().take(32_000));
                result.push('\n');
            }
            return Ok(result);
        }
        ensure!(
            self.scope.writable(self.task, path),
            "This path is outside your assignment"
        );
        let next = match name {
            "project_write" => Some(field("content")?.to_owned()),
            "project_edit" => {
                let (text, old) = (read()?, field("old")?);
                ensure!(
                    !old.is_empty() && text.matches(old).count() == 1,
                    "The original text must match exactly once. Re-read this file."
                );
                Some(text.replacen(old, field("new")?, 1))
            }
            "project_remove" => None,
            _ => bail!("Unsupported tool"),
        };
        self.tree.set(path, next)?;
        Ok(format!("Staged {path} for the operator to review."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn show_missing_reads_separately_and_omit_untrusted_arguments() {
        let e = Editor {
            tree: Tree::default(),
            baseline: None,
            scope: Scope::Project,
            task: Task::Contract,
        };
        let req = json!({"path":"CONTRACT.md"});
        assert_eq!(
            e.activity("project_read", &req, false),
            "No existing file   /   CONTRACT.md"
        );
        assert!(
            e.activity("project_write", &req, false)
                .ends_with("rejected")
        );
        assert_eq!(
            e.activity("project_read", &json!({"path":"../private"}), false),
            "Read · rejected"
        );
        assert_eq!(
            e.activity("project_search", &json!({"text":"private"}), true),
            "Search source"
        );
    }
    #[test]
    fn a_review_can_compare_two_snapshots_without_writing_either() {
        let mut before = Tree::default();
        before.set("item", Some("before".into())).unwrap();
        let mut editor = Editor {
            tree: before.clone(),
            baseline: Some(before),
            task: Task::Review,
            scope: Scope::Project,
        };
        editor.tree.set("item", Some("after".into())).unwrap();
        let args = json!({"path":"item","line":1});
        assert_eq!(editor.execute("project_before", &args).unwrap(), "before\n");
        assert_eq!(editor.execute("project_read", &args).unwrap(), "after\n");
        assert!(editor.execute("project_remove", &args).is_err());
        assert_eq!(definitions(Task::Review, true).len(), 4);
        editor.task = Task::Repair;
        assert_eq!(editor.execute("project_before", &args).unwrap(), "before\n");
        assert!(
            definitions(Task::Repair, true)
                .iter()
                .any(|v| v["name"] == "project_before")
        );
        editor.task = Task::Implement;
        assert!(editor.execute("project_before", &args).is_err());
        assert!(
            definitions(Task::Implement, true)
                .iter()
                .all(|v| v["name"] != "project_before")
        );
    }
    #[test]
    fn role_checks_do_not_rely_on_the_prompt() {
        let mut e = Editor {
            tree: Tree::default(),
            baseline: None,
            scope: Scope::Service(station::project::Role::Api),
            task: Task::Implement,
        };
        for path in [
            "backend/../frontend/x",
            "backend/db/ddl.sql",
            "/tmp/output",
            "frontend/x",
        ] {
            assert!(
                e.execute("project_write", &json!({"path":path,"content":"bad"}))
                    .is_err()
            );
        }
        e.execute(
            "project_write",
            &json!({"path":"backend/api.py","content":"one\ntwo\none"}),
        )
        .unwrap();
        assert!(
            e.execute(
                "project_edit",
                &json!({"path":"backend/api.py","old":"one","new":"x"})
            )
            .is_err()
        );
        e.execute(
            "project_edit",
            &json!({"path":"backend/api.py","old":"two","new":"x"}),
        )
        .unwrap();
        assert_eq!(
            e.execute("project_search", &json!({"text":"x"})).unwrap(),
            "backend/api.py:2: x"
        );
        for task in [Task::Review, Task::Research] {
            e.task = task;
            assert_eq!(definitions(task, false).len(), 3);
            for tool in ["project_write", "project_edit", "project_remove"] {
                assert!(
                    e.execute(
                        tool,
                        &json!({"path":"backend/api.py","content":"new","old":"x","new":"y"})
                    )
                    .is_err()
                );
            }
        }
        assert_eq!(
            e.execute("project_read", &json!({"path":"backend/api.py","line":2}))
                .unwrap(),
            "x\none\n"
        );
        assert!(
            e.execute("project_read", &json!({"path":"/etc/hosts","line":1}))
                .is_err()
        );
        assert!(e.execute("shell", &json!({"command":"hostname"})).is_err());
    }
}
