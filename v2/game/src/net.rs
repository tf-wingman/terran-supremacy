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
