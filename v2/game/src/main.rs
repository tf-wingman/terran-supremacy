use bevy::prelude::*;
use bevy_egui::EguiPlugin;

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb_u8(6, 10, 16)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Terran Supremacy  /  Diagram editor".into(),
                name: Some("terran-supremacy-v2".into()),
                resolution: (1600, 960).into(),
                canvas: Some("#station".into()),
                fit_canvas_to_parent: true,
                prevent_default_event_handling: true,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Camera2d);
            #[cfg(target_arch = "wasm32")]
            if let Some(element) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|doc| doc.get_element_by_id("loading"))
            {
                element.remove();
            }
        })
        .run();
}
