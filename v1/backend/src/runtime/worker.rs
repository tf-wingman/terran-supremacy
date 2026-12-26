//! One short-lived, isolated Codex app-server per station job. The runtime
//! sees neither the host workspace nor the new project on disk.
use super::{Command, Rpc, Stdio};
use crate::worktree::tools::{Editor, definitions};
use anyhow::{Context, Result, bail, ensure};
use serde_json::json;
use station::work::{Job, Model};
use std::path::PathBuf;
use tokio::{io::AsyncBufReadExt, io::BufReader, process::Child, sync::mpsc::UnboundedSender};

pub struct Worker {
    rpc: Rpc,
    _child: Child,
}

fn isolated() -> Result<Command> {
    let home = PathBuf::from(std::env::var_os("HOME").context("No home directory")?);
    let login = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".codex"))
        .join("auth.json");
    ensure!(
        login.is_file(),
        "Sign in with codex login before starting a worker"
    );
    let mut cmd = Command::new("/usr/bin/bwrap");
    cmd.env_clear().args([
        "--die-with-parent",
        "--new-session",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-uts",
        "--ro-bind",
        "/usr",
        "/usr",
        "--symlink",
        "usr/bin",
        "/bin",
        "--symlink",
        "usr/lib",
        "/lib",
        "--symlink",
        "usr/lib",
        "/lib64",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--tmpfs",
        "/tmp",
        "--dir",
        "/work",
        "--dir",
        "/home/agent/.codex",
    ]);
    for path in [
        "/etc/ssl",
        "/etc/ca-certificates",
        "/etc/resolv.conf",
        "/etc/nsswitch.conf",
        "/etc/hosts",
    ] {
        cmd.args(["--ro-bind-try", path, path]);
    }
    // Only the trusted CLI gets read access to its login. No model-facing
    // shell, plugins, user config, writable credential or Docker socket.
    cmd.arg("--ro-bind").arg(login).args([
        "/home/agent/.codex/auth.json",
        "--clearenv",
        "--setenv",
        "HOME",
        "/home/agent",
        "--setenv",
        "PATH",
        "/usr/bin",
        "--setenv",
        "LANG",
        "C.UTF-8",
        "--setenv",
        "CODEX_HOME",
        "/home/agent/.codex",
        "--chdir",
        "/work",
        "/usr/bin/codex",
        "app-server",
        "--listen",
        "stdio://",
        "--disable",
        "apps",
        "--disable",
        "plugins",
        "--disable",
        "shell_tool",
        "--disable",
        "hooks",
        "-c",
        "web_search=\"disabled\"",
    ]);
    Ok(cmd)
}

impl Worker {
    pub async fn connect() -> Result<Self> {
        let mut child = isolated()?
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("Starting isolated Codex. Check bubblewrap and /usr/bin/codex")?;
        let mut rpc = Rpc {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()).lines(),
        };
        rpc.call(
            1,
            "initialize",
            json!({
                "clientInfo":{"name":"terran_supremacy","version":env!("CARGO_PKG_VERSION")},
                "capabilities":{"experimentalApi":true}
            }),
        )
        .await?;
        rpc.send(json!({"method":"initialized"})).await?;
        Ok(Self { rpc, _child: child })
    }

    pub async fn models(&mut self) -> Result<Vec<Model>> {
        let result = self.rpc.call(2, "model/list", json!({"limit":100})).await?;
        let mut models = vec![];
        for entry in result["data"].as_array().context("Missing model catalog")? {
            let Some(name) = entry["model"].as_str() else {
                continue;
            };
            let efforts: Vec<String> = entry["supportedReasoningEfforts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e["reasoningEffort"].as_str())
                .filter(|value| matches!(*value, "low" | "medium" | "high" | "xhigh"))
                .map(String::from)
                .collect();
            if !efforts.is_empty() {
                models.push(Model {
                    id: name.to_owned(),
                    efforts,
                });
            }
        }
        ensure!(!models.is_empty(), "No compatible Codex models");
        Ok(models)
    }

    async fn start(&mut self, job: &Job, comparing: bool) -> Result<String> {
        let session = self.rpc.call(3, "thread/start",json!({
            "model":job.model, "allowProviderModelFallback":false,
            "cwd":"/work","ephemeral":true,"approvalPolicy":"never","sandbox":"read-only",
            "environments":[], "dynamicTools":definitions(job.task, comparing),
            "developerInstructions":"Work only through the supplied project tools in the private change set. There is no host shell. Use project_files first and read the contract when present. Never request privileges, access other sources, or embed secrets. Deployment and testing are separate operator actions. Do not claim tests ran. Respond using the supplied schema. Your card is for the operator. Give up to six concrete behavior findings, most serious first. Include short ordered steps a user could try in the app, and the specific undesirable effect to watch for. Use at most seven steps per finding. Use empty steps and effect None if there is no useful browser scenario. A Concern or Regression needs a reachable sequence explained in the private handoff. Label speculation or missing evidence Unverified. Do not claim reproduction from static inspection. Choose teams that must act next. Mark unchanged or added checks accurately. If a check is loosened, bypassed or removed without equivalent replacement, report Weakened and explain why in the handoff. A proposed change is never a passed test. Keep the full technical report, evidence, limitations, alternatives and handoffs for other agents in the private handoff field, up to 11000 characters."
        })).await?;
        ensure!(
            session["model"] == job.model,
            "Codex did not select the requested model"
        );
        Ok(session["thread"]["id"]
            .as_str()
            .context("No Codex thread")?
            .to_owned())
    }

    pub async fn run(
        mut self,
        job: &Job,
        prompt: &str,
        editor: &mut Editor,
        progress: UnboundedSender<String>,
    ) -> Result<String> {
        let thread = self.start(job, editor.baseline.is_some()).await?;
        let turn = self
            .rpc
            .call(
                4,
                "turn/start",
                json!({
                    "threadId":thread,"model":job.model,"effort":job.effort,
                    "outputSchema":station::work::briefing::Card::response_schema(),
                    "input":[{"type":"text","text":prompt,"text_elements":[]}]
                }),
            )
            .await?;
        let turn = turn["turn"]["id"].as_str().context("No Codex turn")?;
        let mut answer = String::new();
        loop {
            let event = self.rpc.receive().await?;
            let p = &event["params"];
            if let Some(id) = event.get("id") {
                ensure!(
                    event["method"] == "item/tool/call"
                        && p["threadId"] == thread
                        && p["turnId"] == turn,
                    "Unexpected permission or tool request from Codex"
                );
                let name = p["tool"].as_str().context("Missing project tool")?;
                let args = &p["arguments"];
                let response = editor.execute(name, args);
                let success = response.is_ok();
                let _ = progress.send(editor.activity(name, args, success));
                let text = response.unwrap_or_else(|e| e.to_string());
                self.rpc
                    .send(json!({"id":id,"result":{
                        "success":success, "contentItems":[{"type":"inputText","text":text}]
                    }}))
                    .await?;
                continue;
            }
            if p["threadId"] != thread {
                continue;
            }
            if event["method"] == "item/completed"
                && p["turnId"] == turn
                && p["item"]["type"] == "agentMessage"
                && let Some(text) = p["item"]["text"].as_str()
            {
                answer = text.chars().take(24000).collect();
            }
            if event["method"] == "turn/completed" && p["turn"]["id"] == turn {
                if p["turn"]["status"] != "completed" {
                    let reason = p["turn"]["error"]["message"]
                        .as_str()
                        .unwrap_or("Codex turn failed");
                    bail!("{}", reason.chars().take(400).collect::<String>());
                }
                return Ok(answer);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use station::work::Task;
    #[tokio::test]
    #[ignore = "Requires the signed-in local Codex app-server and bubblewrap. Does not open a model turn."]
    async fn codex_accepts_an_isolated_tool_only_session() {
        let mut worker = Worker::connect().await.unwrap();
        let model = worker.models().await.unwrap().remove(0);
        let job = Job {
            revision: 0,
            subject: None,
            route: None,
            module: None,
            task: Task::Implement,
            model: model.id,
            effort: model.efforts[0].clone(),
        };
        assert!(!worker.start(&job, false).await.unwrap().is_empty());
    }
}
