//! Choose one Bevy build before the browser streams the editor module.
fn main() {}

#[cfg(target_arch = "wasm32")]
mod browser {
    use js_sys::{Function, Promise, Reflect};
    use wasm_bindgen::{JsCast, JsValue, prelude::wasm_bindgen};
    use wasm_bindgen_futures::JsFuture;

    async fn adapter(
        navigator: &web_sys::Navigator,
        allow_software: bool,
    ) -> Result<bool, JsValue> {
        let gpu = Reflect::get(navigator, &"gpu".into())?;
        let request = Reflect::get(&gpu, &"requestAdapter".into())?.dyn_into::<Function>()?;
        let adapter = JsFuture::from(Promise::resolve(&request.call0(&gpu)?)).await?;
        if adapter.is_null() || adapter.is_undefined() {
            return Ok(false);
        }
        // Some browsers expose CPU WebGPU and hardware WebGL on the same machine.
        let fallback = Reflect::get(&adapter, &"info".into())
            .and_then(|info| Reflect::get(&info, &"isFallbackAdapter".into()))
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        Ok(allow_software || !fallback)
    }
    // Bevy cannot reuse a lost WebGL device. The launcher lives in a separate
    // WASM instance so it can recover even when the renderer has stopped.
    fn watch_context(window: &web_sys::Window, on_failure: Function) {
        use wasm_bindgen::closure::Closure;
        const LAST_RETRY: &str = "terran.v2.webgl.retry";
        let Some(canvas) = window
            .document()
            .and_then(|d| d.get_element_by_id("station"))
        else {
            return;
        };
        let browser = window.clone();
        let on_loss = Closure::wrap(Box::new(move || {
            // Reloading opens a new snapshot, never a replay of a pending edit.
            // Avoid a reload loop if graphics initialization consistently fails.
            if let Ok(Some(storage)) = browser.session_storage() {
                let now = js_sys::Date::now();
                let last = storage
                    .get_item(LAST_RETRY)
                    .ok()
                    .flatten()
                    .and_then(|last| last.parse::<f64>().ok())
                    .unwrap_or_default();
                if now - last > 60_000.
                    && storage.set_item(LAST_RETRY, &now.to_string()).is_ok()
                    && browser.location().reload().is_ok()
                {
                    return;
                }
            }
            // Startup removes the loading element. The page can reattach it
            // with recovery controls even after the first frame was drawn.
            let _ = on_failure.call0(&JsValue::NULL);
        }) as Box<dyn FnMut()>);
        if canvas
            .add_event_listener_with_callback("webglcontextlost", on_loss.as_ref().unchecked_ref())
            .is_ok()
        {
            on_loss.forget();
        }
    }

    #[wasm_bindgen]
    pub async fn renderer(on_failure: Function) -> Result<String, JsValue> {
        let window = web_sys::window().ok_or("No browser window")?;
        let mode = window.location().search().unwrap_or_default();
        if mode != "?webgl"
            && adapter(&window.navigator(), mode == "?webgpu")
                .await
                .unwrap_or(false)
        {
            Ok("webgpu".into())
        } else {
            watch_context(&window, on_failure);
            Ok("webgl".into())
        }
    }
}
