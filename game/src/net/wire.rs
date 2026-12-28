//! HTTP carries the authoritative snapshots. Socket messages only invalidate
//! the matching cache, so a dropped socket can recover with two ordinary reads.
use ewebsock::{WsEvent, WsMessage, WsReceiver, WsSender};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

#[derive(Debug, PartialEq)]
pub enum Fault {
    Unavailable(String),
    Rejected(String),
}
impl Fault {
    pub fn message(self) -> String {
        match self {
            Self::Unavailable(text) | Self::Rejected(text) => text,
        }
    }
}

type Reply<T> = Result<T, Fault>;

fn decode<T: DeserializeOwned>(response: ehttp::Result<ehttp::Response>) -> Reply<T> {
    let response =
        response.map_err(|_| Fault::Unavailable("Local editor service unavailable".into()))?;
    if !response.ok {
        let message = response
            .text()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(720).collect())
            .unwrap_or_else(|| format!("Editor request failed ({})", response.status));
        return Err(if response.status >= 500 {
            Fault::Unavailable(message)
        } else {
            Fault::Rejected(message)
        });
    }
    serde_json::from_slice(&response.bytes)
        .map_err(|_| Fault::Unavailable("Unexpected response from the local editor".into()))
}

fn write(path: &str, data: &impl Serialize) -> Reply<ehttp::Request> {
    let body = serde_json::to_vec(data)
        .map_err(|_| Fault::Rejected("Unable to encode this request".into()))?;
    let mut request = ehttp::Request::post(format!("{}{path}", super::base()), body);
    request.headers =
        ehttp::Headers::new(&[("content-type", "application/json"), ("x-terran", "editor")]);
    Ok(request)
}

pub struct Pending<T> {
    rx: Receiver<Reply<T>>,
    deadline: f64,
}

impl<T: DeserializeOwned + Send + 'static> Pending<T> {
    pub fn get(path: &str, now: f64) -> Self {
        Self::start(
            Ok(ehttp::Request::get(format!("{}{path}", super::base()))),
            now,
            15,
        )
    }

    pub fn post(path: &str, data: &impl Serialize, now: f64) -> Self {
        let timeout = match path {
            "/api/search" | "/api/browser" => 90,
            _ => 30,
        };
        Self::start(write(path, data), now, timeout)
    }

    fn start(request: Reply<ehttp::Request>, now: f64, seconds: u64) -> Self {
        let (tx, rx) = mpsc::channel();
        match request {
            Ok(request) => {
                let request = request.with_timeout(Some(Duration::from_secs(seconds)));
                ehttp::fetch(request, move |reply| {
                    let _ = tx.send(decode(reply));
                });
            }
            Err(error) => {
                let _ = tx.send(Err(error));
            }
        }
        Self {
            rx,
            deadline: now + seconds as f64,
        }
    }

    pub fn poll(&self, now: f64) -> Option<Reply<T>> {
        match self.rx.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) if now < self.deadline => None,
            // Browser fetch does not honor ehttp's native timeout. Dropping
            // this receiver also prevents a late response advancing any state.
            Err(_) => Some(Err(Fault::Unavailable(
                "The local editor did not respond in time".into(),
            ))),
        }
    }

    #[cfg(test)]
    pub fn ready(result: Reply<T>) -> Self {
        let (tx, rx) = mpsc::channel();
        tx.send(result).unwrap();
        Self { rx, deadline: 0. }
    }
}

#[derive(Default)]
pub struct Refresh {
    pub library: bool,
    pub fleet: bool,
}

impl Refresh {
    fn invalidate(&mut self, message: &str) {
        self.library |= matches!(message, "all" | "library");
        self.fleet |= matches!(message, "all" | "fleet");
    }
}

#[derive(Default)]
pub struct Stream {
    socket: Option<(WsSender, WsReceiver)>,
    connected: bool,
    retry: f64,
    refresh: f64,
}

impl Stream {
    pub fn poll(&mut self, now: f64) -> Refresh {
        if self.socket.is_none() && now >= self.retry {
            self.retry = now + 2.;
            let url = super::base().replacen("http", "ws", 1) + "/api/events";
            self.socket = ewebsock::connect(
                url,
                ewebsock::Options {
                    max_incoming_frame_size: 1024,
                    ..Default::default()
                },
            )
            .ok();
        }
        let mut updates = Refresh::default();
        while let Some(event) = self.socket.as_ref().and_then(|(_, rx)| rx.try_recv()) {
            match event {
                WsEvent::Opened => {
                    self.connected = true;
                    self.refresh = now;
                }
                WsEvent::Message(WsMessage::Text(message)) => updates.invalidate(&message),
                WsEvent::Closed | WsEvent::Error(_) => {
                    self.socket = None;
                    self.connected = false;
                    self.retry = now + 2.;
                    self.refresh = self.refresh.min(self.retry);
                }
                _ => (),
            }
        }
        // Periodically reconcile even if a suspended tab missed an event.
        if now >= self.refresh {
            updates.invalidate("all");
            self.refresh = now + if self.connected { 30. } else { 4. };
        }
        updates
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writes_are_same_service_marked_json() {
        let request = write("/api/approve", &"sample").unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.url, format!("{}/api/approve", super::super::base()));
        assert_eq!(request.headers.get("x-terran"), Some("editor"));
        assert_eq!(
            request.headers.get("Content-Type"),
            Some("application/json")
        );
        assert_eq!(request.body, br#""sample""#);
    }

    #[test]
    fn invalidations_accumulate_without_crossing_topics() {
        let mut update = Refresh::default();
        update.invalidate("library");
        assert!(update.library && !update.fleet);
        update.invalidate("fleet");
        assert!(update.library && update.fleet);
        let mut update = Refresh::default();
        update.invalidate("all");
        assert!(update.library && update.fleet);
    }

    #[test]
    fn a_dropped_request_does_not_hang_the_editor() {
        let (_tx, rx) = mpsc::channel();
        let request = Pending::<String> { rx, deadline: 3. };
        assert!(request.poll(1.).is_none());
        assert!(matches!(request.poll(3.), Some(Err(Fault::Unavailable(_)))));
        assert_eq!(Pending::ready(Ok(7)).poll(1.), Some(Ok(7)));
    }
}
