//! Replace only the model boundary. Each worker waits for a test-supplied
//! response so lock, cancellation and replay assertions are deterministic.
use anyhow::{Context, Result};
use serde_json::Value;
use station::fleet::{Documents, Phase, Run};
use std::sync::OnceLock;
use tokio::sync::{mpsc, oneshot};

pub struct Turn {
    pub run: Run,
    pub code: Vec<(String, String)>,
    pub reply: oneshot::Sender<Value>,
}

// One offline workflow per test binary. No provider process can start here.
static TURNS: OnceLock<mpsc::UnboundedSender<Turn>> = OnceLock::new();

pub fn subscribe() -> mpsc::UnboundedReceiver<Turn> {
    let (tx, rx) = mpsc::unbounded_channel();
    TURNS.set(tx).unwrap();
    rx
}

pub async fn plan(
    run: &Run,
    code: &[(String, String)],
    progress: mpsc::UnboundedSender<String>,
) -> Result<Documents> {
    assert_eq!(run.phase, Phase::Planning);
    Ok(serde_json::from_value(
        dispatch(run, code, progress).await?,
    )?)
}

pub async fn implement(
    run: &Run,
    code: &[(String, String)],
    progress: mpsc::UnboundedSender<String>,
) -> Result<Value> {
    assert_eq!(run.phase, Phase::Building);
    dispatch(run, code, progress).await
}

async fn dispatch(
    run: &Run,
    code: &[(String, String)],
    progress: mpsc::UnboundedSender<String>,
) -> Result<Value> {
    let (reply, result) = oneshot::channel();
    let _ = progress.send("Waiting for fixture".into());
    TURNS
        .get()
        .context("Missing test worker")?
        .send(Turn {
            run: run.clone(),
            code: code.to_vec(),
            reply,
        })
        .map_err(|_| anyhow::anyhow!("Test stopped"))?;
    Ok(result.await?)
}
