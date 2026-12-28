//! Local duplex protocol for native and browser clients. Neither the bearer
//! credential nor raw OpenAI events leave the server.
mod dialogue;
#[cfg(test)]
mod live;
mod settings;
mod transcripts;

use axum::extract::ws::{Message, WebSocket};
use base64::{Engine, engine::general_purpose::STANDARD};
use dialogue::{
    Dialogue,
    SendTo::{self, Audio, Editor, OpenAi},
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{
    net::TcpStream,
    time::{interval, timeout},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message as Frame, client::IntoClientRequest, http::HeaderValue},
};
use transcripts::Transcripts;

type Upstream = WebSocketStream<MaybeTlsStream<TcpStream>>;
// Never forward upstream errors verbatim. A provider rejection can quote an
// API credential, a project fragment or other sensitive request contents.
type Result<T> = std::result::Result<T, &'static str>;
const TIMEOUT: Duration = Duration::from_secs(12);
const DISCONNECTED: &str = "Realtime disconnected. Reconnect to continue.";
const EXPIRED: &str = "Voice session expired. Reconnect to continue.";
const EDITOR_CLOSED: &str = "Editor disconnected";

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Command {
    Say {
        text: String,
        #[serde(default)]
        text_only: bool,
    },
    Context {
        text: String,
        turn_stamp: Option<String>,
    },
    Result {
        call_id: String,
        output: String,
    },
    Interrupt {
        played_ms: Option<u64>,
    },
    Finish,
}

pub async fn serve(mut socket: WebSocket, dictation: bool) {
    if let Err(text) = session(&mut socket, dictation).await {
        let frame = Message::Text(terminal_error(text).to_string().into());
        let _ = timeout(TIMEOUT, socket.send(frame)).await;
    }
    let _ = timeout(TIMEOUT, socket.send(Message::Close(None))).await;
}

fn terminal_error(text: &'static str) -> Value {
    json!({"type":"error", "text":text, "retryable":matches!(text, DISCONNECTED | EXPIRED)})
}

async fn connect(dictation: bool) -> Result<Upstream> {
    let key = crate::config::openai_key()
        .ok_or("Set OPENAI_API_KEY on the server to enable voice and Emma.")?;
    let url = if dictation {
        settings::DICTATION_URL
    } else {
        settings::EMMA_URL
    };
    let mut request = url
        .into_client_request()
        .map_err(|_| "Invalid Realtime endpoint")?;
    let mut bearer = HeaderValue::from_str(&format!("Bearer {key}"))
        .map_err(|_| "Check the OpenAI key on the server.")?;
    bearer.set_sensitive(true);
    request.headers_mut().insert("Authorization", bearer);
    let (ws, _) = connect_async(request).await.map_err(|e| match e {
        tokio_tungstenite::tungstenite::Error::Http(response) => match response.status().as_u16() {
            401 | 403 => "Check the server's OpenAI key and model access.",
            429 => "OpenAI is at capacity or out of quota. Check usage.",
            _ => "OpenAI could not start this session.",
        },
        _ => "Could not reach OpenAI Realtime. Check connectivity.",
    })?;
    Ok(ws)
}

async fn provider_event(ws: &mut Upstream) -> Result<Value> {
    loop {
        match ws.next().await {
            Some(Ok(Frame::Text(s))) => {
                return serde_json::from_str(&s).map_err(|_| "Unexpected Realtime event");
            }
            Some(Ok(Frame::Ping(_) | Frame::Pong(_))) => {}
            _ => return Err(DISCONNECTED),
        }
    }
}

fn failure(event: &Value) -> &'static str {
    match event["error"]["code"].as_str().unwrap_or_default() {
        "invalid_api_key" | "model_not_found" => {
            "Check the server's OpenAI key and Realtime model access."
        }
        "rate_limit_exceeded" | "insufficient_quota" => {
            "Check OpenAI usage and quota before reconnecting."
        }
        "session_expired" => EXPIRED,
        _ => "OpenAI rejected the Realtime request. Reconnect and retry.",
    }
}

async fn start(dictation: bool, tools: &[Value]) -> Result<Upstream> {
    let mut ws = connect(dictation).await?;
    ws.send(Frame::Text(
        settings::update(dictation, tools).to_string().into(),
    ))
    .await
    .map_err(|_| DISCONNECTED)?;
    loop {
        let event = provider_event(&mut ws).await?;
        match event["type"].as_str() {
            Some("session.updated") => return Ok(ws),
            Some("error") => return Err(failure(&event)),
            _ => {}
        }
    }
}

fn append(pcm: &[u8]) -> SendTo {
    OpenAi(json!({"type":"input_audio_buffer.append","audio":STANDARD.encode(pcm)}))
}

#[derive(Default)]
struct Bridge {
    turns: Transcripts,
    dialogue: Option<Dialogue>,
}

impl Bridge {
    fn client(&mut self, frame: Message, out: &mut Vec<SendTo>) -> Result<()> {
        match frame {
            Message::Binary(pcm) if !self.turns.finishing() => {
                if pcm.is_empty() || !pcm.len().is_multiple_of(2) || pcm.len() > 192_000 {
                    return Err("Expected 24 kHz mono PCM16 voice packets");
                }
                out.push(append(&pcm));
            }
            Message::Text(s) => {
                if s.len() > 256 * 1024 {
                    return Err("Voice command too large");
                }
                let command: Command =
                    serde_json::from_str(&s).map_err(|_| "Invalid voice command")?;
                let Some(d) = self.dialogue.as_mut() else {
                    if matches!(command, Command::Finish) && !self.turns.finishing() {
                        // Complete a final VAD turn even if the user stops the
                        // microphone right after the last syllable.
                        self.turns.finish();
                        out.push(append(&vec![0; 48_000]));
                    }
                    return Ok(());
                };
                match command {
                    Command::Context { text, turn_stamp } => d.context(text, turn_stamp),
                    Command::Say { text, text_only } if !text.trim().is_empty() => {
                        d.say(text.trim(), text_only, out)
                    }
                    Command::Result { call_id, output } => d.result(&call_id, &output, out),
                    Command::Interrupt { played_ms } => d.interrupt(false, played_ms, out),
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn provider(&mut self, event: Value, out: &mut Vec<SendTo>) -> Result<()> {
        let item = event["item_id"].as_str().unwrap_or_default();
        match event["type"].as_str().unwrap_or_default() {
            "input_audio_buffer.speech_started" => {
                let start = event["audio_start_ms"].as_u64();
                self.turns
                    .started(item, start.filter(|_| self.dialogue.is_none()));
                if let Some(d) = &mut self.dialogue {
                    d.speech_started(item, start, out);
                }
                out.push(Editor(json!({"type":"status","text":"Listening"})));
            }
            "input_audio_buffer.committed" => {
                self.turns.commit(item);
                if let Some(d) = &mut self.dialogue {
                    d.speech_committed(item, out)
                } else {
                    out.push(Editor(json!({"type":"status","text":"Transcribing"})));
                }
            }
            "conversation.item.input_audio_transcription.completed" => {
                self.turns.complete(item, event["transcript"].as_str(), out);
                if self.dialogue.is_none() {
                    out.push(Editor(json!({"type":"status","text":"Ready"})));
                }
            }
            "conversation.item.input_audio_transcription.failed" => {
                self.turns.complete(item, None, out)
            }
            "error" => {
                // Cancellation can race a response that completed in transit.
                if event["error"]["code"] != "response_cancel_not_active" {
                    return Err(failure(&event));
                }
            }
            _ => {
                if let Some(d) = &mut self.dialogue {
                    d.event(&event, out)?
                }
            }
        }
        Ok(())
    }
}

async fn dispatch(ws: &mut Upstream, editor: &mut WebSocket, out: &mut Vec<SendTo>) -> Result<()> {
    for action in out.drain(..) {
        match action {
            OpenAi(event) => ws
                .send(Frame::Text(event.to_string().into()))
                .await
                .map_err(|_| DISCONNECTED)?,
            Editor(event) => editor
                .send(Message::Text(event.to_string().into()))
                .await
                .map_err(|_| EDITOR_CLOSED)?,
            Audio(pcm) => editor
                .send(Message::Binary(pcm.into()))
                .await
                .map_err(|_| EDITOR_CLOSED)?,
        }
    }
    Ok(())
}

async fn session(editor: &mut WebSocket, dictation: bool) -> Result<()> {
    let tools = if dictation {
        vec![]
    } else {
        crate::emma::tools()
    };
    let mut ws = timeout(TIMEOUT, start(dictation, &tools))
        .await
        .map_err(|_| "OpenAI Realtime connection timed out.")??;
    let mut bridge = Bridge {
        dialogue: (!dictation).then(|| Dialogue::new(&tools)),
        ..Bridge::default()
    };
    let mut tick = interval(Duration::from_millis(250));
    let mut out = vec![Editor(json!({"type":"ready"}))];
    loop {
        timeout(TIMEOUT, dispatch(&mut ws, editor, &mut out))
            .await
            .map_err(|_| DISCONNECTED)??;
        tokio::select! {
            frame = editor.recv() => match frame {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(frame)) => bridge.client(frame, &mut out)?,
            },
            event = provider_event(&mut ws) => bridge.provider(event?, &mut out)?,
            _ = tick.tick() => {
                if bridge.turns.finished()? {
                    // A normal close and a broken socket look identical to
                    // some clients. Confirm delivery after the last transcript.
                    let frame = Message::Text(json!({"type":"finished"}).to_string().into());
                    let _ = timeout(TIMEOUT, editor.send(frame)).await;
                    break;
                }
                if let Some(d) = &mut bridge.dialogue {
                    d.expire(&mut out);
                }
            }
        }
    }
    let _ = timeout(TIMEOUT, ws.close(None)).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(value: Value) -> Message {
        Message::Text(value.to_string().into())
    }

    #[test]
    fn no_project_content_or_tool_commands_cross_into_dictation() {
        let mut bridge = Bridge::default();
        let mut out = vec![];
        for cmd in [
            json!({"type":"context","text":"sensitive project notes"}),
            json!({"type":"say","text":"Open a diagram"}),
            json!({"type":"result","call_id":"123","output":"secret"}),
        ] {
            bridge.client(command(cmd), &mut out).unwrap();
        }
        assert!(out.is_empty());
        bridge
            .client(command(json!({"type":"finish"})), &mut out)
            .unwrap();
        bridge
            .client(command(json!({"type":"finish"})), &mut out)
            .unwrap();
        bridge
            .client(Message::Binary(vec![1, 2].into()), &mut out)
            .unwrap();
        assert_eq!(out.len(), 1);
        assert!(matches!(&out[0], OpenAi(v) if v["type"]=="input_audio_buffer.append"));
    }

    #[test]
    fn only_dictation_reports_turn_timing_to_the_editor() {
        for dictation in [true, false] {
            let mut bridge = Bridge {
                dialogue: (!dictation).then(|| Dialogue::new(&[])),
                ..Bridge::default()
            };
            let mut out = vec![];
            for event in [
                json!({"type":"input_audio_buffer.speech_started","item_id":"a","audio_start_ms":717}),
                json!({"type":"input_audio_buffer.committed","item_id":"a"}),
                json!({"type":"conversation.item.input_audio_transcription.completed",
                    "item_id":"a","transcript":"Use Postgres."}),
            ] {
                bridge.provider(event, &mut out).unwrap();
            }
            let transcript = out
                .iter()
                .find_map(|e| match e {
                    Editor(v) if v["type"] == "user" => Some(v),
                    _ => None,
                })
                .unwrap();
            assert_eq!(transcript["text"], "Use Postgres.");
            if dictation {
                assert_eq!(transcript["item_id"], "a");
                assert_eq!(transcript["audio_start_ms"], 717);
                assert_eq!(
                    transcript["prefix_padding_ms"],
                    settings::DICTATION_PREFIX_MS
                );
            } else {
                assert_eq!(transcript, &json!({"type":"user","text":"Use Postgres."}));
            }
        }
    }

    #[test]
    fn rejects_partial_pcm_and_malformed_commands() {
        let mut bridge = Bridge::default();
        let mut out = vec![];
        assert!(
            bridge
                .client(Message::Binary(vec![1, 2, 3].into()), &mut out)
                .is_err()
        );
        assert!(
            bridge
                .client(command(json!({"type":"session.update"})), &mut out)
                .is_err()
        );
        assert!(out.is_empty());
    }

    #[test]
    fn hides_provider_error_detail() {
        let mut bridge = Bridge::default();
        let mut out = vec![];
        let event =
            json!({"type":"error","error":{"code":"invalid_api_key","message":"example-secret"}});
        let error = bridge.provider(event, &mut out).unwrap_err();
        assert!(!error.contains("example-secret"));
        assert_eq!(terminal_error(error)["retryable"], false);
        assert!(out.is_empty());
    }

    #[test]
    fn allow_recovery_only_for_interrupted_or_expired_connections() {
        let expired = failure(&json!({"error":{"code":"session_expired"}}));
        assert_eq!(terminal_error(expired)["retryable"], true);
        assert_eq!(terminal_error(DISCONNECTED)["retryable"], true);
        let quota = failure(&json!({"error":{"code":"insufficient_quota"}}));
        assert_eq!(terminal_error(quota)["retryable"], false);
    }
}
