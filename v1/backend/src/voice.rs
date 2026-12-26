//! Speech is a draft. Only a subsequent, explicit station command saves text.
use super::{Failure, Service, internal};
use axum::{body::Bytes, extract::State, http::StatusCode};
use std::sync::Arc;
use tokio::sync::Semaphore;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

pub(super) type Recognizer = Arc<WhisperContext>;
const RATE: usize = 16_000;

pub(super) fn configured() -> anyhow::Result<Option<Recognizer>> {
    let Ok(path) = std::env::var("TERRAN_WHISPER_MODEL") else {
        return Ok(None);
    };
    let model = WhisperContext::new_with_params(path, WhisperContextParameters::default())?;
    Ok(Some(Arc::new(model)))
}

fn decode(bytes: &[u8]) -> Result<Vec<f32>, Failure> {
    if !bytes.len().is_multiple_of(2) || !(RATE / 2..=RATE * 60).contains(&bytes.len()) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Record between 0.25 and 30 seconds",
        ));
    }
    let samples: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| i16::from_le_bytes(b) as f32 / 32768.)
        .collect();
    if !samples
        .chunks(320)
        .any(|frame| frame.iter().map(|s| s * s).sum::<f32>() > 0.00004 * frame.len() as f32)
    {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "No speech detected"));
    }
    Ok(samples)
}

fn recognize(model: &WhisperContext, samples: &[f32]) -> anyhow::Result<String> {
    let mut state = model.create_state()?;
    let mut options = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    options.set_n_threads(6);
    options.set_language(Some("en"));
    options.set_no_context(true);
    options.set_print_progress(false);
    options.set_print_special(false);
    options.set_print_realtime(false);
    options.set_print_timestamps(false);
    options.set_suppress_nst(true);
    options.set_temperature_inc(0.);
    options.set_initial_prompt("Software project. API, UI, PostgreSQL, Redis, TypeScript, Docker.");
    state.full(options, samples)?;
    let mut text = String::new();
    for segment in state.as_iter() {
        text.push_str(&segment.to_str_lossy()?);
        text.push(' ');
    }
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub(super) async fn transcribe(State(s): State<Service>, bytes: Bytes) -> Result<String, Failure> {
    static SLOT: Semaphore = Semaphore::const_new(1);
    let model = s.voice.ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Set TERRAN_WHISPER_MODEL on the station service",
    ))?;
    let permit = SLOT
        .try_acquire()
        .map_err(|_| (StatusCode::TOO_MANY_REQUESTS, "Transcription busy"))?;
    let samples = decode(&bytes)?;
    let transcript = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        recognize(&model, &samples)
    })
    .await
    .map_err(internal)?
    .map_err(internal)?;
    if !station::valid_text(&transcript, 500) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Try a shorter, clearer sentence",
        ));
    }
    Ok(transcript)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_partial_samples_and_unbounded_recordings_do_not_reach_the_model() {
        for bytes in [
            vec![0; RATE],
            vec![1; RATE + 1],
            vec![1; 12],
            vec![2; RATE * 60 + 2],
        ] {
            assert!(decode(&bytes).is_err());
        }
        let data = [0_i16, i16::MIN, 16384, 0].repeat(RATE / 4);
        let bytes: Vec<_> = data.iter().flat_map(|n| n.to_le_bytes()).collect();
        assert_eq!(decode(&bytes).unwrap()[..4], [0., -1., 0.5, 0.]);
    }
}
