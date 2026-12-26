//! Nonblocking editor transport shared by the desktop window and WASM.
mod fleet;
mod library;
mod wire;

use crate::book::Book;
use station::{Id, fleet::Run};
use wire::{Pending, Stream};

pub fn base() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.location().origin().ok())
            .unwrap_or_default()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let port = std::env::var("TERRAN_PORT")
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|&port| port != 0)
            .unwrap_or(7420);
        format!("http://127.0.0.1:{port}")
    }
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Loaded,
    Notice(String),
    Error(String),
    Run(Id),
    Tool(String, Result<String, String>),
}

#[derive(Default)]
pub struct Net {
    sync: library::Sync,
    stream: Stream,
    pub runs: Vec<Run>,
    fleet: fleet::Fleet,
    now: f64,
    tools: Vec<(String, Pending<String>)>,
    events: Vec<Event>,
}

impl Net {
    pub fn status(&self) -> &str {
        self.sync.status()
    }
    pub fn synced(&self, book: &Book) -> bool {
        self.sync.synced(book)
    }
    pub fn reload(&mut self) {
        self.sync.reload();
        self.fleet.reset();
    }

    pub fn poll(&mut self, book: &mut Book, now: f64, editing: bool) -> Vec<Event> {
        self.now = now;
        let updates = self.stream.poll(now);
        let mut events = std::mem::take(&mut self.events);
        self.sync
            .poll(book, now, editing, updates.library, &mut events);
        self.poll_fleet(book, updates.fleet, &mut events);
        self.tools.retain(|(call, request)| {
            if let Some(reply) = request.poll(now) {
                events.push(Event::Tool(
                    call.clone(),
                    reply.map_err(wire::Fault::message),
                ));
                false
            } else {
                true
            }
        });
        events
    }

    /// These are the only model-facing POST routes. Approval stays on the
    /// separate human control, even if a model supplies an unexpected path.
    pub fn tool(&mut self, call_id: String, path: &str, args: serde_json::Value) {
        if matches!(
            path,
            "/api/file" | "/api/browser" | "/api/search" | "/api/manifest"
        ) {
            self.tools
                .push((call_id, Pending::post(path, &args, self.now)));
        } else {
            self.events
                .push(Event::Tool(call_id, Err("Unknown editor tool".into())));
        }
    }
}
