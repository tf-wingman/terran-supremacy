//! Local-only import and export. Poll once per editor frame.
mod files;
pub use files::{Event, Format};
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
use native::Platform;
#[cfg(target_arch = "wasm32")]
mod web;
use station::{Diagram, Project};
use std::sync::mpsc::{self, Receiver, Sender};
#[cfg(target_arch = "wasm32")]
use web::Platform;

type Outcome = Result<Event, String>;

pub struct Transfer {
    platform: Platform,
    tx: Sender<Outcome>,
    rx: Receiver<Outcome>,
}

impl Default for Transfer {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            platform: Platform::new(tx.clone()),
            tx,
            rx,
        }
    }
}

impl Transfer {
    pub fn import(&mut self) {
        self.platform.import()
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn dropped(&mut self, path: std::path::PathBuf) {
        self.platform.dropped(path)
    }
    pub fn export(&mut self, project: &Project, diagram: &Diagram, format: Format) {
        match format.encode(project, diagram) {
            Ok(file) => self.platform.save(file),
            Err(error) => {
                let _ = self.tx.send(Err(error));
            }
        }
    }
    pub fn poll(&mut self) -> Vec<Outcome> {
        self.rx.try_iter().collect()
    }
}
