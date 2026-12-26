mod audio;
mod avatar;
mod controller;
mod desk;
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
        .add_plugins(controller::ControllerPlugin)
        .add_systems(Update, capture)
        .insert_non_send_resource(desk::Desk::default())
        .add_systems(bevy_egui::EguiPrimaryContextPass, desk::frame)
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Camera2d);
            #[cfg(not(target_arch = "wasm32"))]
            if std::env::var_os("TERRAN_MAXIMIZED").is_some() {
                commands.queue(|world: &mut World| {
                    for mut w in world.query::<&mut Window>().iter_mut(world) {
                        w.set_maximized(true)
                    }
                });
            }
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

fn capture(mut commands: Commands, mut count: Local<u32>) {
    *count += 1;
    if *count == 15
        && let Ok(path) = std::env::var("TERRAN_CAPTURE")
    {
        use bevy::render::view::screenshot::{Screenshot, save_to_disk};
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
}
