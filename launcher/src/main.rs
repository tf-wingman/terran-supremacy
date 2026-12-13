//! Load just one Bevy build after confirming a usable browser GPU adapter.
#[cfg(not(target_arch = "wasm32"))]
fn main() {}

#[cfg(target_arch = "wasm32")]
fn main() {
    use js_sys::{Function, Promise, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    async fn adapter(navigator: &web_sys::Navigator) -> Result<bool, JsValue> {
        let gpu = Reflect::get(navigator, &"gpu".into())?;
        let request = Reflect::get(&gpu, &"requestAdapter".into())?.dyn_into::<Function>()?;
        let adapter = JsFuture::from(Promise::resolve(&request.call0(&gpu)?)).await?;
        Ok(!adapter.is_null() && !adapter.is_undefined())
    }
    spawn_local(async {
        let window = web_sys::window().unwrap();
        let doc = window.document().unwrap();
        let gl = window.location().search().unwrap_or_default() == "?webgl";
        let kind = if !gl && adapter(&window.navigator()).await.unwrap_or(false) {
            "webgpu"
        } else {
            "webgl"
        };
        let script = doc.create_element("script").unwrap();
        script
            .set_attribute("src", &format!("pkg/{kind}/terran.js"))
            .unwrap();
        script.set_attribute("onload", "start_game()").unwrap();
        doc.body().unwrap().append_child(&script).unwrap();
    });
}
