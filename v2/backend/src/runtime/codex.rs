//! One signed-in Codex app-server thread. Only the CLI sees its read-only
//! auth file. There is no host config, shell, tool server, skill or project.
use super::transport::{Frame, Rpc, failure, isolated};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    env,
    path::{Path, PathBuf},
};
use tokio::sync::mpsc::UnboundedSender;

fn connect() -> Result<Rpc> {
    let home = if let Some(directory) = env::var_os("CODEX_HOME") {
        PathBuf::from(directory)
    } else {
        PathBuf::from(env::var_os("HOME").context("Missing home directory")?).join(".codex")
    };
    let login = home.join("auth.json");
    ensure!(
        login.is_file(),
        "Sign in using codex login before running Codex"
    );
    ensure!(
        Path::new("/usr/bin/codex").is_file(),
        "Install Codex at /usr/bin/codex"
    );
    let mut cli = isolated();
    cli.env("CODEX_HOME", "/home/agent/.codex")
        .arg("--ro-bind")
        .arg(login)
        .args([
            "/home/agent/.codex/auth.json",
            "/usr/bin/codex",
            "app-server",
            "--listen",
            "stdio://",
            "--disable",
            "apps",
            "--disable",
            "plugins",
            "--disable",
            "hooks",
            "--disable",
            "shell_tool",
            "--disable",
            "unified_exec",
            "--disable",
            "multi_agent",
            "--disable",
            "multi_agent_v2",
            "-c",
            "web_search=\"disabled\"",
        ]);
    Rpc::spawn(cli)
}

pub(super) async fn run(
    prompt: &str,
    schema: &Value,
    progress: &UnboundedSender<String>,
) -> Result<String> {
    let _ = progress.send("Starting isolated Codex".into());
    let mut rpc = connect()?;
    rpc.call(
        "initialize",
        json!({
            "clientInfo":{"name":"terran_supremacy","version":env!("CARGO_PKG_VERSION")},
            "capabilities":{"experimentalApi":true}
        }),
    )
    .await?;
    rpc.send(json!({"method":"initialized"})).await?;
    let started = rpc
        .call(
            "thread/start",
            json!({
                "cwd":"/work","ephemeral":true,"approvalPolicy":"never","sandbox":"read-only",
                "environments":[],
                "developerInstructions":super::INSTRUCTIONS
            }),
        )
        .await?;
    let thread = started["thread"]["id"]
        .as_str()
        .context("Codex did not create a thread")?;
    let _ = progress.send("Codex is reading the assignment".into());
    let started = rpc
        .call(
            "turn/start",
            json!({
                "threadId":thread,"outputSchema":schema,
                "input":[{"type":"text","text":prompt,"text_elements":[]}]
            }),
        )
        .await?;
    let turn = started["turn"]["id"]
        .as_str()
        .context("Codex did not start a turn")?;
    let mut answer = None;
    let mut writing = false;
    loop {
        let Frame::Notification(event) = rpc.next().await? else {
            bail!("Unexpected Codex response")
        };
        let params = &event["params"];
        if params["threadId"] != thread {
            continue;
        }
        if event["method"] == "turn/completed" && params["turn"]["id"] == turn {
            ensure!(
                params["turn"]["status"] == "completed",
                "{}",
                failure(&params["turn"]["error"])
            );
            return answer.context("Codex completed without a response");
        }
        if params["turnId"] != turn {
            continue;
        }
        match event["method"].as_str() {
            Some("item/agentMessage/delta") if !writing => {
                writing = true;
                let _ = progress.send("Codex is drafting its response".into());
            }
            Some("item/completed")
                if params["item"]["type"] == "agentMessage"
                    && params["item"]["phase"] != "commentary" =>
            {
                answer = params["item"]["text"].as_str().map(str::to_owned);
            }
            Some("error") if params["willRetry"] == false => bail!("{}", failure(&params["error"])),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "Sends a synthetic prompt through the operator's signed-in local Codex"]
    async fn live_structured_turn() {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let schema = json!({"type":"object", "required":["status"], "additionalProperties":false,
            "properties":{"status":{"type":"string","enum":["ready"]}}});
        let text = run(
            "Respond with JSON containing only status set to ready.",
            &schema,
            &tx,
        )
        .await
        .unwrap();
        assert_eq!(
            super::super::response::parse(&text, &schema).unwrap(),
            json!({"status":"ready"})
        );
    }
}
