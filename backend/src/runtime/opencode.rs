//! OpenCode v2 ACP launches its own private server. Use an empty location,
//! a deny-all primary agent and a fixed provider for structured output.
use super::{
    response::MAX_OUTPUT,
    transport::{Frame, Rpc, isolated},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
use tokio::{sync::mpsc::UnboundedSender, time::timeout};

const MODEL: &str = "openai/gpt-5.4-mini";

fn settings(schema: &Value) -> Value {
    let deny = json!([{"action":"*", "resource":"*", "effect":"deny"}]);
    json!({
        "default_agent":"terran","model":MODEL,
        "share":"disabled","snapshots":false,"update":"disable","warming":false,
        "permissions":deny,
        "agents":{
            "terran":{"mode":"primary","model":MODEL,"system":super::INSTRUCTIONS,"permissions":deny},
            "title":{"disabled":true},"summary":{"disabled":true}
        },
        "providers":{"openai":{"body":{
            "store":false,
            "text":{"format":{"type":"json_schema","name":"terran_result","strict":true,"schema":schema}}
        }}}
    })
}

fn selected(options: &Value, key: &str, expected: &str) -> bool {
    options.as_array().is_some_and(|entries| {
        entries
            .iter()
            .any(|opt| opt["id"] == key && opt["currentValue"] == expected)
    })
}

fn check_settings(options: &Value) -> Result<()> {
    ensure!(
        selected(options, "mode", "terran"),
        "OpenCode did not activate the restricted agent"
    );
    ensure!(
        selected(options, "model", MODEL),
        "OpenCode did not select {MODEL}"
    );
    Ok(())
}

async fn start(schema: &Value, progress: &UnboundedSender<String>) -> Result<(Rpc, String)> {
    ensure!(
        Path::new("/usr/bin/opencode").is_file(),
        "Install OpenCode v2 at /usr/bin/opencode"
    );
    let key = crate::config::openai_key()
        .context("Configure the OpenAI API key before running OpenCode")?;
    // Never put a credential on the command line or in the configuration file.
    let mut config = tempfile::NamedTempFile::new()?;
    serde_json::to_writer(&mut config, &settings(schema))?;
    let mut cli = isolated();
    cli.env("OPENAI_API_KEY", key)
        .arg("--ro-bind")
        .arg(config.path())
        .args([
            "/home/agent/.config/opencode/opencode.json",
            "/usr/bin/opencode",
            "acp",
        ]);
    let mut rpc = Rpc::spawn(cli)?;
    let hello = rpc
        .call(
            "initialize",
            json!({
                "protocolVersion":1,"clientCapabilities":{},
                "clientInfo":{"name":"terran-supremacy","version":env!("CARGO_PKG_VERSION")}
            }),
        )
        .await?;
    ensure!(hello["protocolVersion"] == 1, "OpenCode requires ACP v1");
    let _ = progress.send("Selecting the restricted OpenCode agent".into());
    let session = rpc
        .call("session/new", json!({"cwd":"/work","mcpServers":[]}))
        .await?;
    let id = session["sessionId"]
        .as_str()
        .context("OpenCode did not create a session")?;
    // The session/new response can precede location configuration, including
    // an unrelated fallback model. Set and confirm both before sending text.
    for (key, value) in [("mode", "terran"), ("model", MODEL)] {
        let result = rpc
            .call(
                "session/set_config_option",
                json!({
                    "sessionId":id,"configId":key,"value":value
                }),
            )
            .await?;
        if key == "model" {
            check_settings(&result["configOptions"])?
        }
    }
    Ok((rpc, id.into()))
}

pub(super) async fn run(
    prompt: &str,
    schema: &Value,
    progress: &UnboundedSender<String>,
) -> Result<String> {
    let _ = progress.send("Starting private OpenCode ACP server".into());
    let (mut rpc, session) = timeout(Duration::from_secs(75), start(schema, progress))
        .await
        .context("OpenCode startup timed out. Check the installation and provider connection")??;
    let _ = progress.send(format!("OpenCode is reading the assignment with {MODEL}"));
    rpc.request(
        "session/prompt",
        json!({
            "sessionId":session,"prompt":[{"type":"text","text":format!("Assignment\n{prompt}")}]
        }),
    )
    .await?;
    let mut answer = String::new();
    loop {
        match rpc.next().await? {
            Frame::Reply(result) => {
                ensure!(
                    result["stopReason"] == "end_turn",
                    "OpenCode stopped before completing the assignment"
                );
                ensure!(!answer.is_empty(), "OpenCode completed without a response");
                return Ok(answer);
            }
            Frame::Notification(event) if event["method"] == "session/update" => {
                let params = &event["params"];
                let update = &params["update"];
                ensure!(
                    params["sessionId"] == session
                        && update["_meta"].get("opencode/child-session").is_none(),
                    "Unexpected OpenCode session"
                );
                match update["sessionUpdate"].as_str() {
                    Some("tool_call" | "tool_call_update") => {
                        bail!("OpenCode attempted to run a tool")
                    }
                    Some("config_option_update") => check_settings(&update["configOptions"])?,
                    Some("agent_message_chunk") if update["content"]["type"] == "text" => {
                        let chunk = update["content"]["text"]
                            .as_str()
                            .context("Invalid OpenCode response")?;
                        if answer.is_empty() && !chunk.is_empty() {
                            let _ = progress.send("OpenCode is drafting its response".into());
                        }
                        ensure!(
                            answer.len() + chunk.len() <= MAX_OUTPUT,
                            "OpenCode output is too large"
                        );
                        answer.push_str(chunk);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_unconfigured_or_fallback_sessions() {
        let safe =
            json!([{"id":"mode","currentValue":"terran"},{"id":"model","currentValue":MODEL}]);
        check_settings(&safe).unwrap();
        let mut wrong = safe.clone();
        wrong[0]["currentValue"] = json!("build");
        assert!(check_settings(&wrong).is_err());
        wrong = safe;
        wrong[1]["currentValue"] = json!("unknown");
        assert!(check_settings(&wrong).is_err());
    }

    #[test]
    fn enforce_no_tools_and_schema_without_credentials() {
        let schema = json!({"type":"object"});
        let config = settings(&schema);
        assert_eq!(
            config["agents"]["terran"]["permissions"],
            json!([{"action":"*","resource":"*","effect":"deny"}])
        );
        assert_eq!(
            config["providers"]["openai"]["body"]["text"]["format"]["schema"],
            schema
        );
        assert!(!config.to_string().contains("OPENAI_API_KEY"));
    }

    #[tokio::test]
    #[ignore = "Sends a synthetic prompt through OpenCode and the configured OpenAI API key"]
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
