//! Browser-local imports and downloads. A picker owns its event listeners for
//! the lifetime of the editor, including file drops on the Bevy canvas.
use super::{
    Event, Format, Outcome,
    files::{self, Export, ExportKind, MAX_IMPORT},
};
use std::sync::mpsc::Sender;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Blob, BlobPropertyBag, Document, DragEvent, Event as DomEvent, EventTarget, FileList,
    HtmlAnchorElement, HtmlInputElement, Url,
};

fn document() -> Result<Document, JsValue> {
    web_sys::window()
        .and_then(|w| w.document())
        .ok_or(JsValue::UNDEFINED)
}

fn receive(files: Option<FileList>, tx: &Sender<Outcome>) {
    let Some(list) = files else { return };
    if list.length() > 1 {
        let _ = tx.send(Err("Drop one project at a time".into()));
        return;
    }
    let Some(file) = list.get(0) else { return };
    if file.size() > MAX_IMPORT as f64 {
        let _ = tx.send(Err("Choose a diagram up to 8 MiB".into()));
        return;
    }
    let tx = tx.clone();
    spawn_local(async move {
        let result = JsFuture::from(file.array_buffer())
            .await
            .map_err(|_| "Could not read the selected diagram".to_owned())
            .and_then(|bytes| files::decode(&js_sys::Uint8Array::new(&bytes).to_vec()));
        let _ = tx.send(result);
    });
}

struct Listener {
    target: EventTarget,
    name: &'static str,
    callback: Closure<dyn FnMut(DomEvent)>,
}
impl Listener {
    fn new(
        target: &EventTarget,
        name: &'static str,
        f: impl FnMut(DomEvent) + 'static,
    ) -> Result<Self, JsValue> {
        let callback = Closure::wrap(Box::new(f) as Box<dyn FnMut(DomEvent)>);
        target.add_event_listener_with_callback_and_bool(
            name,
            callback.as_ref().unchecked_ref(),
            true,
        )?;
        Ok(Self {
            target: target.clone(),
            name,
            callback,
        })
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback_and_bool(
            self.name,
            self.callback.as_ref().unchecked_ref(),
            true,
        );
    }
}

struct Picker {
    input: HtmlInputElement,
    _listeners: [Listener; 3],
}

impl Picker {
    fn new(tx: Sender<Outcome>) -> Result<Self, JsValue> {
        let doc = document()?;
        let input = doc
            .create_element("input")?
            .dyn_into::<HtmlInputElement>()?;
        input.set_type("file");
        input.set_accept(".drawio,.xml,.json,.svg");
        input.set_hidden(true);
        input.set_attribute("aria-label", "Import project")?;
        let change = Listener::new(&input, "change", {
            let tx = tx.clone();
            move |e| {
                if let Some(field) = e
                    .target()
                    .and_then(|el| el.dyn_into::<HtmlInputElement>().ok())
                {
                    receive(field.files(), &tx);
                    field.set_value("");
                }
            }
        })?;
        let listen = |name: &'static str| {
            let tx = tx.clone();
            Listener::new(&doc, name, move |event| {
                let Some(data) = event
                    .dyn_ref::<DragEvent>()
                    .and_then(DragEvent::data_transfer)
                else {
                    return;
                };
                if !data.types().includes(&"Files".into(), 0) {
                    return;
                }
                event.prevent_default();
                event.stop_propagation();
                if name == "drop" {
                    receive(data.files(), &tx)
                } else {
                    data.set_drop_effect("copy")
                }
            })
        };
        let listeners = [change, listen("dragover")?, listen("drop")?];
        doc.body().ok_or(JsValue::UNDEFINED)?.append_child(&input)?;
        Ok(Self {
            input,
            _listeners: listeners,
        })
    }
}
impl Drop for Picker {
    fn drop(&mut self) {
        self.input.remove()
    }
}

fn download(file: &Export) -> Result<(), JsValue> {
    let win = web_sys::window().ok_or(JsValue::UNDEFINED)?;
    let anchor = document()?
        .create_element("a")?
        .dyn_into::<HtmlAnchorElement>()?;
    anchor.set_download(&file.name);
    let options = BlobPropertyBag::new();
    options.set_type(match file.kind {
        ExportKind::Diagram(Format::Drawio) => "application/xml",
        ExportKind::Diagram(Format::Json) => "application/json",
        ExportKind::Diagram(Format::Svg) => "image/svg+xml",
        ExportKind::Diagram(Format::Markdown) => "text/markdown;charset=utf-8",
        ExportKind::Source => "application/zip",
    });
    let blob = Blob::new_with_u8_array_sequence_and_options(
        &js_sys::Array::of1(&js_sys::Uint8Array::from(file.bytes.as_slice())),
        &options,
    )?;
    let url = Url::create_object_url_with_blob(&blob)?;
    anchor.set_href(&url);
    anchor.click();
    // Let the browser begin consuming the object URL before releasing it.
    let revoke = Closure::once_into_js(move || {
        let _ = Url::revoke_object_url(&url);
    });
    win.set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 10_000)?;
    Ok(())
}

pub(super) struct Platform {
    tx: Sender<Outcome>,
    picker: Option<Picker>,
}
impl Platform {
    pub fn new(tx: Sender<Outcome>) -> Self {
        let picker = Picker::new(tx.clone()).ok();
        Self { tx, picker }
    }
    pub fn import(&self) {
        if let Some(p) = &self.picker {
            p.input.click()
        } else {
            let _ = self
                .tx
                .send(Err("Browser file picker is unavailable".into()));
        }
    }
    pub fn save(&self, file: Export) {
        let result = download(&file)
            .map(|_| Event::Saved(file.name))
            .map_err(|_| "Could not start the download".into());
        let _ = self.tx.send(result);
    }
}
