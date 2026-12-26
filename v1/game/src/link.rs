//! One live station per client. Only the service commits connected edits.
//! A disconnected first launch can be used as a non-persistent sandbox.
use crate::scene::City;
use bevy::prelude::*;
use ewebsock::{WsEvent, WsMessage, WsReceiver, WsSender};
use station::{Command, Edit, Station};
use std::sync::mpsc::{self, Receiver};

pub struct LinkPlugin;
impl Plugin for LinkPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SyncState>()
            .insert_non_send_resource(Transport::default())
            .add_systems(PreUpdate, poll)
            .add_systems(PostUpdate, dispatch);
    }
}

#[derive(Resource, Default)]
pub struct SyncState {
    pub online: bool,
    pub sandbox: bool,
    pub busy: bool,
    ever_connected: bool,
    queue: Option<Command>,
    pub notice: Option<(String, f32)>,
}

impl SyncState {
    pub fn describe(&self) -> &'static str {
        if self.sandbox {
            "SANDBOX  /  UNSAVED"
        } else if self.busy {
            "SAVING"
        } else if self.online {
            "SYNCED"
        } else if self.ever_connected {
            "RECONNECTING"
        } else {
            "CONNECTING"
        }
    }
    pub fn show(&mut self, message: impl Into<String>) {
        self.notice = Some((message.into(), 3.5));
    }
    pub fn submit(&mut self, city: &Station, edit: Edit) -> bool {
        if self.busy {
            self.show("Saving previous change");
            return false;
        }
        if !self.sandbox && !self.online {
            self.show("Waiting for station service");
            return false;
        }
        let command = Command {
            revision: city.revision,
            edit,
        };
        if let Err(e) = city.clone().apply(command.clone()) {
            self.show(e);
            return false;
        }
        self.queue = Some(command);
        self.busy = true;
        true
    }
}

#[derive(Default)]
struct Transport {
    socket: Option<(WsSender, WsReceiver)>,
    retry: f32,
    response: Option<Receiver<Result<Station, String>>>,
}

pub fn base() -> String {
    #[cfg(target_arch = "wasm32")]
    return web_sys::window().unwrap().location().origin().unwrap();
    #[cfg(not(target_arch = "wasm32"))]
    format!(
        "http://127.0.0.1:{}",
        std::env::var("TERRAN_PORT").unwrap_or_else(|_| "7410".into())
    )
}

pub fn post(path: &str, body: Vec<u8>) -> ehttp::Request {
    let mut request = ehttp::Request::post(format!("{}{path}", base()), body);
    request.headers = ehttp::Headers::new(&[("Content-Type", "application/json")]);
    request
}

fn dispatch(mut sync: ResMut<SyncState>, mut io: NonSendMut<Transport>, mut city: ResMut<City>) {
    let Some(command) = sync.queue.take() else {
        return;
    };
    if sync.sandbox {
        if let Err(e) = city.0.apply(command) {
            sync.show(e)
        } else {
            sync.show("Session only. Changes will not be saved.")
        }
        sync.busy = false;
        return;
    }
    let request = post("/api/station", serde_json::to_vec(&command).unwrap());
    let (tx, rx) = mpsc::channel();
    io.response = Some(rx);
    ehttp::fetch(request, move |r| {
        let result = r
            .map_err(|_| "Station connection lost".to_string())
            .and_then(|response| {
                if !response.ok {
                    return Err(station::notice::operator(response.text(), "Unable to save").into());
                }
                serde_json::from_slice(&response.bytes).map_err(|_| "Invalid snapshot".into())
            });
        let _ = tx.send(result);
    });
}

fn poll(
    time: Res<Time>,
    mut sync: ResMut<SyncState>,
    mut io: NonSendMut<Transport>,
    mut city: ResMut<City>,
) {
    if let Some((_, remaining)) = &mut sync.notice {
        *remaining -= time.delta_secs();
        if *remaining <= 0. {
            sync.notice = None
        }
    }
    if sync.sandbox {
        return;
    }
    if let Some(Ok(result)) = io.response.as_ref().map(Receiver::try_recv) {
        sync.busy = false;
        io.response = None;
        match result {
            Ok(s) => {
                if city.0.revision < s.revision {
                    city.0 = s
                }
                sync.show("Station saved");
            }
            Err(e) => {
                sync.show(e);
                io.socket = None;
                sync.online = false;
            }
        }
    }
    if io.socket.is_none() {
        io.retry -= time.delta_secs();
        if io.retry > 0. {
            return;
        }
        io.retry = 2.;
        let url = base().replacen("http", "ws", 1) + "/api/live";
        io.socket = ewebsock::connect(url, Default::default()).ok();
        if io.socket.is_none() && !sync.ever_connected {
            sync.sandbox = true
        }
    }
    while let Some(event) = io.socket.as_ref().and_then(|(_, rx)| rx.try_recv()) {
        match event {
            WsEvent::Message(WsMessage::Text(text)) => {
                if let Ok(s) = serde_json::from_str::<Station>(&text) {
                    if !sync.online || city.0.revision < s.revision {
                        city.0 = s
                    }
                    sync.ever_connected = true;
                    sync.online = true;
                }
            }
            WsEvent::Closed | WsEvent::Error(_) => {
                io.socket = None;
                sync.online = false;
                if !sync.ever_connected {
                    sync.sandbox = true;
                    sync.show("No station service. Playing without saving.")
                }
                break;
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_wait_for_confirmation_and_are_serialized() {
        let mut s = SyncState::default();
        let city = Station::default();
        let e = Edit::Remove(1);
        assert!(!s.submit(&city, e.clone()));
        s.online = true;
        assert!(!s.submit(&city, Edit::Remove(200)));
        assert!(s.submit(&city, e.clone()));
        assert!(!s.submit(&city, e.clone()));
        assert_eq!(
            s.queue,
            Some(Command {
                revision: 0,
                edit: e
            })
        );
        assert!(city.get(1).is_some());
    }
}
