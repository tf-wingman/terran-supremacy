//! Opt-in smoke test. Only synthetic speech and a two-page fixture are
//! transmitted. No editor, real project, microphone or worker is involved.
use super::*;
use std::process::Command as Process;

fn utterance() -> Vec<u8> {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("command.wav");
    let synth = Process::new("espeak-ng")
        .args(["-v", "en-us", "-s", "140", "-w"])
        .arg(&path)
        .arg("Open the project diagram.")
        .status()
        .expect("Install espeak-ng to run the Realtime smoke test");
    assert!(synth.success());
    let pcm = Process::new("ffmpeg")
        .args(["-loglevel", "error", "-i"])
        .arg(&path)
        .args([
            "-ar",
            "24000",
            "-ac",
            "1",
            "-af",
            "adelay=250,apad=pad_dur=1.8",
            "-f",
            "s16le",
            "pipe:1",
        ])
        .output()
        .expect("Install ffmpeg to run the Realtime smoke test");
    assert!(pcm.status.success());
    assert!((4_800..=192_000 * 2).contains(&pcm.stdout.len()));
    pcm.stdout
}

async fn probe(dictation: bool, pcm: &[u8]) -> Result<()> {
    let tools = crate::emma::tools();
    let mut ws = start(dictation, &tools).await?;
    let mut bridge = Bridge {
        dialogue: (!dictation).then(|| Dialogue::new(&tools)),
        ..Bridge::default()
    };
    let mut out = vec![];
    let context = "Project Charts. Diagrams named Project and Auth. Current diagram Auth.";
    bridge.client(
        Message::Text(json!({"type":"context","text":context}).to_string().into()),
        &mut out,
    )?;
    for chunk in pcm.chunks(4_800) {
        bridge.client(Message::Binary(chunk.to_vec().into()), &mut out)?;
    }
    let (mut heard, mut navigated, mut spoke, mut confirmed) = (false, false, false, false);
    loop {
        for action in std::mem::take(&mut out) {
            match action {
                OpenAi(event) => ws
                    .send(Frame::Text(event.to_string().into()))
                    .await
                    .map_err(|_| DISCONNECTED)?,
                Audio(pcm) => {
                    assert!(!dictation);
                    spoke |= pcm.iter().any(|b| *b != 0);
                }
                Editor(event) => match event["type"].as_str() {
                    Some("error") => return Err("Realtime returned an error"),
                    Some("user") => {
                        let text = event["text"].as_str().unwrap().to_lowercase();
                        assert!(text.contains("project diagram"));
                        heard = true;
                    }
                    Some("call") => {
                        assert!(!dictation);
                        let result = match event["name"].as_str() {
                            Some("inspect") => context,
                            Some("navigate") => {
                                let args = &event["arguments"];
                                assert_eq!(args["target"], "diagram");
                                assert_eq!(args["name"], "Project");
                                assert!(!navigated);
                                navigated = true;
                                "Success. Project is the active diagram."
                            }
                            _ => return Err("Unexpected tool request"),
                        };
                        bridge.dialogue.as_mut().unwrap().result(
                            event["call_id"].as_str().unwrap(),
                            result,
                            &mut out,
                        );
                    }
                    Some("emma") => confirmed |= navigated && event["text"] != "",
                    _ => {}
                },
            }
        }
        if heard && (dictation || (navigated && spoke && confirmed)) {
            return Ok(());
        }
        if out.is_empty() {
            bridge.provider(provider_event(&mut ws).await?, &mut out)?;
        }
    }
}

#[tokio::test]
#[ignore = "Sends one synthetic utterance to each OpenAI Realtime mode"]
async fn dictate_and_navigate_by_voice() {
    let sample = utterance();
    for dictation in [true, false] {
        timeout(Duration::from_secs(40), probe(dictation, &sample))
            .await
            .expect("Voice smoke test timed out")
            .unwrap();
    }
}
