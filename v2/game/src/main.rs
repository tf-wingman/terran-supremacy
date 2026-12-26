mod audio;
mod avatar;
mod controller;
mod desk;
mod transfer;
mod voice;
use bevy::prelude::*;
use bevy::winit::{UpdateMode, WinitSettings};
use bevy_egui::{EguiContextSettings, EguiPlugin};
use editor::net;
use std::time::Duration;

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
        .add_systems(Update, desk::drops)
        .insert_resource(WinitSettings {
            focused_mode: UpdateMode::reactive(Duration::from_millis(16)),
            unfocused_mode: UpdateMode::reactive_low_power(Duration::from_millis(120)),
        })
        .add_systems(
            PreUpdate,
            adapt_scale.before(bevy_egui::EguiPreUpdateSet::ProcessInput),
        )
        .add_systems(Update, capture.run_if(run_once_capture()))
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

fn scaled(width: f32, height: f32) -> f32 {
    ((width / 1600.).min(height / 920.) * 4.)
        .round()
        .clamp(4., 10.)
        / 4.
}

fn adapt_scale(window: Single<&Window>, mut contexts: Query<&mut EguiContextSettings>) {
    let scale = scaled(window.width(), window.height());
    #[cfg(not(target_arch = "wasm32"))]
    let scale = std::env::var("TERRAN_UI_SCALE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(scale)
        .clamp(0.75, 2.5);
    for mut ctx in &mut contexts {
        if ctx.scale_factor != scale {
            ctx.scale_factor = scale
        }
    }
}

fn run_once_capture() -> impl Fn() -> bool + Clone {
    let enabled = std::env::var_os("TERRAN_CAPTURE").is_some();
    move || enabled
}

fn capture(mut commands: Commands, mut count: Local<u32>) {
    if *count >= 15 {
        return;
    }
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

#[cfg(test)]
mod tests {
    #[test]
    fn scale_is_based_on_logical_points_not_physical_pixels() {
        assert_eq!(super::scaled(3840., 2128.), 2.25);
        assert_eq!(super::scaled(1440., 900.), 1.);
        assert_eq!(super::scaled(1280., 720.), 1.);
    }
}
