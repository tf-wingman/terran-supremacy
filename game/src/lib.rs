//! Bevy systems shared by native and WebAssembly clients.
mod deck;
mod flight;
mod hud;
mod link;
mod scene;
mod shipyard;

use bevy::prelude::*;

pub fn run() {
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::BLACK))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Terran Supremacy".into(),
                name: Some("terran-supremacy".into()),
                resolution: (1600, 900).into(),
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
    if std::env::var_os("TERRAN_MAXIMIZED").is_some() {
        app.add_systems(Startup, |mut window: Single<&mut Window>| {
            window.set_maximized(true)
        });
    }
    app.run();
}
