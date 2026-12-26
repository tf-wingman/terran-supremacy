//! Nonblocking editor transport shared by the desktop window and WASM.
mod wire;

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

mod library;
use crate::book::Book;
use station::Id;
use wire::Stream;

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
}

impl Net {
    pub fn status(&self) -> &str {
        self.sync.status()
    }
    pub fn synced(&self, book: &Book) -> bool {
        self.sync.synced(book)
    }
    pub fn reload(&mut self) {
        self.sync.reload()
    }

    pub fn poll(&mut self, book: &mut Book, now: f64, editing: bool) -> Vec<Event> {
        let updates = self.stream.poll(now);
        let mut events = vec![];
        self.sync
            .poll(book, now, editing, updates.library, &mut events);
        events
    }
}
