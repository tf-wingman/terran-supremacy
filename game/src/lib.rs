//! Bevy systems shared by native and WebAssembly clients.
mod deck;
mod flight;
mod hud;
mod link;
mod scene;
mod shipyard;
pub mod voice;

use bevy::prelude::*;

pub fn run() {
    #[cfg(not(target_arch = "wasm32"))]
    let fullscreen = std::env::var_os("TERRAN_FULLSCREEN").is_some_and(|v| v == "1");
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::BLACK))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Terran Supremacy".into(),
                name: Some("terran-supremacy".into()),
                resolution: (1600, 900).into(),
                #[cfg(not(target_arch = "wasm32"))]
                mode: if fullscreen {
                    bevy::window::WindowMode::BorderlessFullscreen(
                        bevy::window::MonitorSelection::Current,
                    )
                } else {
                    default()
                },
                canvas: Some("#station".into()),
                fit_canvas_to_parent: true,
                ..default()
            }),
            ..default()
        }))
        .add_plugins((
            scene::ScenePlugin,
            link::LinkPlugin,
            flight::FlightPlugin,
            deck::DeckPlugin,
            hud::HudPlugin,
        ));
    #[cfg(not(target_arch = "wasm32"))]
    if !fullscreen && std::env::var_os("TERRAN_MAXIMIZED").is_some() {
        app.add_systems(Startup, |mut window: Single<&mut Window>| {
            window.set_maximized(true)
        });
    }
    app.run();
}
