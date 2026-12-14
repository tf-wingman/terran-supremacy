use super::{dispatch, stack::Stack, store::Store};
use crate::{
    runtime::worker::Worker,
    worktree::{Change, Tree, tools::Editor},
};
use anyhow::{Result, ensure};
use station::{
    Station,
    work::{Board, Decision, Job, Model, Status, Task},
};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::{
    sync::{Mutex, OnceCell, mpsc, oneshot},
    time::timeout,
};

struct Active {
    job: Job,
    cancel: Option<oneshot::Sender<()>>,
}

pub struct Desk {
    pub store: Store,
    stack: Stack,
    catalog: OnceCell<Vec<Model>>,
    active: Mutex<HashMap<String, Active>>,
}

impl Desk {
    pub async fn open(store: Store, port: u16) -> Result<Arc<Self>> {
        ensure!(port >= 1024, "Choose a non-privileged application port");
        let stack = Stack {
            name: format!("terran_{}", store.id.replace('-', "")),
            port,
            key: store.database_key().await?,
        };
        Ok(Arc::new(Self {
            store,
            stack,
            catalog: OnceCell::new(),
            active: Mutex::new(HashMap::new()),
        }))
    }

    async fn models(&self) -> Result<&[Model]> {
        let catalog = self
            .catalog
            .get_or_try_init(|| async {
                timeout(Duration::from_secs(12), async {
                    Worker::connect().await?.models().await
                })
                .await?
            })
            .await?;
        Ok(catalog)
    }

    pub async fn board(&self) -> Result<Board> {
        // Keep Docker controls and history available if Codex is offline.
        let models = self.models().await.unwrap_or_default().to_owned();
        Ok(Board {
            workspace: self.store.root.display().to_string(),
            address: self.stack.address(),
            files: self.store.tree().await?.paths().cloned().collect(),
            runs: self.store.history().await?,
            models,
        })
    }

    pub async fn launch(self: &Arc<Self>, city: Station, job: Job) -> Result<String> {
        ensure!(
            city.revision == job.revision,
            "Architecture changed. Review the selection"
        );
        if job.task.agent() {
            ensure!(
                self.models()
                    .await?
                    .iter()
                    .any(|m| m.id == job.model && m.efforts.contains(&job.effort)),
                "Select an available Codex model and effort"
            );
        } else {
            ensure!(
                job.subject.is_none(),
                "Docker operations target the project"
            );
        }
        let mut active = self.active.lock().await;
        ensure!(active.len() < 5, "All five worker slots are busy");
        for other in active.values() {
            ensure!(
                independent(&job, &other.job),
                "This scope is busy. Choose another service"
            );
        }
        let tree = self.store.tree().await?;
        if !matches!(job.task, Task::Logs | Task::Stop) {
            tree.verify(&self.store.root)?;
        }
        let scope = job
            .subject
            .and_then(|id| city.get(id))
            .map_or(city.name.as_str(), |n| n.name.as_str());
        let prompt = if job.task.agent() {
            let diagnostics = if matches!(job.task, Task::Repair | Task::Review) {
                self.store.diagnostics().await?
            } else {
                String::new()
            };
            dispatch::prompt(&city, &job, &diagnostics)?
        } else {
            String::new()
        };
        let key = self.store.begin(&job, scope, &prompt).await?;
        let (tx, rx) = oneshot::channel();
        active.insert(
            key.clone(),
            Active {
                job: job.clone(),
                cancel: Some(tx),
            },
        );
        let desk = self.clone();
        let id = key.clone();
        tokio::spawn(async move {
            let outcome = desk.perform(&id, city, job, tree, prompt, rx).await;
            let (status, text, changes) = match outcome {
                Ok((Status::Proposed, text, changes)) if changes.is_empty() => (
                    Status::Failed,
                    format!("No files proposed\n{text}"),
                    changes,
                ),
                Ok(ok) => ok,
                Err(e) => (Status::Failed, format!("{e:#}"), vec![]),
            };
            let text = text.replace('\0', "");
            if let Err(e) = desk.store.finish(&id, status, &text, &changes).await {
                eprintln!("Unable to save run {id}: {e}");
            }
            desk.active.lock().await.remove(&id);
        });
        Ok(key)
    }

    async fn perform(
        &self,
        id: &str,
        city: Station,
        job: Job,
        tree: Tree,
        prompt: String,
        mut cancel: oneshot::Receiver<()>,
    ) -> Result<(Status, String, Vec<Change>)> {
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let work = async {
            if job.task.agent() {
                let mut editor = Editor {
                    tree: tree.clone(),
                    task: job.task,
                    role: job.subject.and_then(|n| city.role(n)),
                };
                let answer = Worker::connect()
                    .await?
                    .run(&job, &prompt, &mut editor, tx)
                    .await?;
                let changes = tree.changes(&editor.tree);
                let status = if job.task == Task::Review {
                    Status::Succeeded
                } else {
                    Status::Proposed
                };
                Ok((status, answer, changes))
            } else {
                let text = self
                    .stack
                    .execute(job.task, &city, &tree, &self.store.root, &tx)
                    .await?;
                if job.task == Task::Discard {
                    self.store.publish(None).await?;
                }
                Ok((Status::Succeeded, text, vec![]))
            }
        };
        tokio::pin!(work);
        let deadline = tokio::time::sleep(Duration::from_secs(2400));
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                result = &mut work => return result,
                _ = &mut deadline => anyhow::bail!("Run exceeded 40 minutes"),
                _ = &mut cancel => return Ok((Status::Canceled,"Stopped before applying changes".into(),vec![])),
                Some(msg)=rx.recv()=> {self.store.progress(id,&msg).await?;}
            }
        }
    }

    pub async fn decide(&self, key: &str, decision: Decision) -> Result<()> {
        let mut active = self.active.lock().await;
        match decision {
            Decision::Cancel => {
                let Some(run) = active.get_mut(key) else {
                    anyhow::bail!("Run ended")
                };
                ensure!(
                    run.job.task.agent(),
                    "Wait for the Docker operation to complete"
                );
                if let Some(tx) = run.cancel.take() {
                    let _ = tx.send(());
                }
                Ok(())
            }
            Decision::Apply => {
                ensure!(
                    active.values().all(|a| a.job.task.agent()),
                    "Wait for the Docker operation to complete"
                );
                self.store.publish(Some(key)).await
            }
            Decision::Reject => self.store.reject(key).await,
        }
    }
}

fn independent(a: &Job, b: &Job) -> bool {
    a.task.agent()
        && b.task.agent()
        && a.subject.is_some()
        && b.subject.is_some()
        && a.subject != b.subject
        && a.task != Task::Contract
        && b.task != Task::Contract
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_tasks_and_docker_actions_are_exclusive() {
        let web = Job {
            revision: 1,
            subject: Some(5),
            task: Task::Implement,
            model: "test".into(),
            effort: "medium".into(),
        };
        let mut api = web.clone();
        assert!(!independent(&api, &web));
        api.subject = Some(2);
        assert!(independent(&api, &web));
        api.task = Task::Contract;
        assert!(!independent(&api, &web));
        api.task = Task::Discard;
        assert!(!independent(&web, &api));
        api.task = Task::Repair;
        api.subject = None;
        assert!(!independent(&web, &api));
    }
}
