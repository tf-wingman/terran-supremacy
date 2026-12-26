//! On-demand adapters for local coding tools. No model is contacted at startup.
pub mod worker;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{env, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{ChildStdin, ChildStdout, Command},
};

struct Rpc {
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
}

impl Rpc {
    async fn send(&mut self, data: Value) -> Result<()> {
        let mut line = serde_json::to_vec(&data)?;
        line.push(b'\n');
        self.input.write_all(&line).await?;
        self.input.flush().await?;
        Ok(())
    }
    async fn receive(&mut self) -> Result<Value> {
        let line = self
            .output
            .next_line()
            .await?
            .context("Codex disconnected")?;
        let frame: Value = serde_json::from_str(&line)?;
        if let Some(error) = frame.get("error") {
            bail!(
                "Codex RPC: {}",
                error["message"]
                    .as_str()
                    .unwrap_or("unexpected response")
                    .chars()
                    .take(340)
                    .collect::<String>()
            );
        }
        Ok(frame)
    }
    async fn next(&mut self) -> Result<Value> {
        let frame = self.receive().await?;
        ensure!(
            !(frame.get("method").is_some() && frame.get("id").is_some()),
            "Codex asked for additional permissions"
        );
        Ok(frame)
    }
    async fn call(&mut self, id: u32, method: &str, params: Value) -> Result<Value> {
        self.send(json!({"method":method,"id":id,"params":params}))
            .await?;
        loop {
            let response = self.next().await?;
            if response["id"] == id {
                return Ok(response["result"].clone());
            }
        }
    }
}

pub async fn codex(cwd: &Path, prompt: &str) -> Result<String> {
    let mut child = Command::new("codex")
        .args(["app-server", "--listen", "stdio://"])
        .current_dir(cwd)
        .env_remove("TERRAN_DATABASE_URL")
        .env_remove("OPENCODE_SERVER_PASSWORD")
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut rpc = Rpc {
        input: child.stdin.take().unwrap(),
        output: BufReader::new(child.stdout.take().unwrap()).lines(),
    };
    rpc.call(
        1,
        "initialize",
        json!({"clientInfo":{"name":"terran_supremacy","version":"0.1.0"}}),
    )
    .await?;
    rpc.send(json!({"method":"initialized"})).await?;
    let thread = rpc
        .call(
            2,
            "thread/start",
            json!({"cwd":cwd,"ephemeral":true,"sandbox":"read-only","approvalPolicy":"never"}),
        )
        .await?;
    let id = thread["thread"]["id"].as_str().context("No thread id")?;
    let result = rpc
        .call(
            3,
            "turn/start",
            json!({"threadId":id,"input":[{"type":"text","text":prompt,"text_elements":[]}]}),
        )
        .await?;
    let turn = result["turn"]["id"].as_str().context("No turn id")?;
    let mut text = String::new();
    loop {
        let event = rpc.next().await?;
        let p = &event["params"];
        if p["threadId"] != id {
            continue;
        }
        if event["method"] == "item/completed"
            && p["turnId"] == turn
            && p["item"]["type"] == "agentMessage"
            && let Some(part) = p["item"]["text"].as_str()
        {
            text = part.into()
        }
        if event["method"] == "turn/completed" && p["turn"]["id"] == turn {
            ensure!(p["turn"]["status"] == "completed", "Codex turn failed");
            return Ok(text);
        }
    }
}

fn answer(data: &Value) -> Option<String> {
    let messages = data["data"].as_array()?;
    let message = messages.iter().find(|m| m["type"] == "assistant")?;
    let text = message["content"]
        .as_array()?
        .iter()
        .filter(|part| part["type"] == "text")
        .filter_map(|part| part["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    (!text.trim().is_empty()).then_some(text)
}

pub async fn opencode(cwd: &Path, prompt: &str, key: &str) -> Result<String> {
    let port = env::var("TERRAN_OPENCODE_PORT")?.parse::<u16>()?;
    let root = format!("http://127.0.0.1:{port}/api");
    let password = env::var("OPENCODE_SERVER_PASSWORD")?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()?;
    let auth = |r: reqwest::RequestBuilder| r.basic_auth("opencode", Some(&password));
    let id = format!("ses_{key}");
    let created: Value = auth(client.post(format!("{root}/session")))
        .json(&json!({"id":id,"title":"Terran Supremacy","location":{"directory":cwd}}))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    ensure!(
        created["id"] == id && created["location"]["directory"] == json!(cwd),
        "Unexpected OpenCode session"
    );
    let path = format!("{root}/session/{id}");
    let message = format!("msg_{key}");
    let receipt: Value = auth(client.post(format!("{path}/prompt")))
        .json(&json!({"id":message,"text":prompt,"resume":true}))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    ensure!(receipt["id"] == message, "Unexpected OpenCode response");
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let active: Value = auth(client.get(format!("{root}/session/active")))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if active.get(&id).is_some() {
            continue;
        }
        if !active.is_object() {
            bail!("Unrecognized OpenCode status")
        }
        let page = auth(client.get(format!("{path}/message?limit=50")))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if let Some(reply) = answer(&page) {
            return Ok(reply);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opencode_keeps_only_assistant_text() {
        let data = json!({"data":[{"type":"assistant","content":[{"type":"tool","text":"internal"},{"type":"text","text":"spec"}]},{"type":"user","text":"prompt"}]});
        assert_eq!(answer(&data).as_deref(), Some("spec"));
    }
}
