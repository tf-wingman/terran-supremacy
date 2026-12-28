use bevy::prelude::*;
#[cfg(target_os = "linux")]
use bevy::render::{renderer::RenderAdapterInfo, settings::Backends};
#[cfg(target_os = "linux")]
use bevy::window::PresentMode;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};

const FULLSCREEN: WindowMode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);

pub fn install(app: &mut App) {
    // Wait until the native window exists so winit can identify its monitor
    // and retain the previous window size when F11 restores it.
    app.add_systems(Startup, launch).add_systems(Update, toggle);
}

fn enabled(name: &str) -> bool {
    std::env::var(name)
        .is_ok_and(|s| matches!(s.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

#[cfg(target_os = "linux")]
fn present_mode(wayland: bool, backend: Backends) -> PresentMode {
    // VK_KHR_wayland_surface requires Mailbox. Replacing a queued frame keeps
    // presentation tear-free without waiting for the compositor to drain FIFO.
    // This can drop intermediate frames, so retain FIFO on other displays.
    if wayland && backend == Backends::VULKAN {
        PresentMode::Mailbox
    } else {
        PresentMode::default()
    }
}

fn launch(
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    #[cfg(target_os = "linux")] adapter: Option<Res<RenderAdapterInfo>>,
) {
    #[cfg(target_os = "linux")]
    if let Some(adapter) = adapter {
        // Match winit's Linux backend selection, including inherited sockets.
        let wayland = ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
            .iter()
            .any(|name| std::env::var(name).is_ok_and(|s| !s.is_empty()));
        window.present_mode = present_mode(wayland, adapter.backend.into());
    }
    if enabled("TERRAN_MAXIMIZED") {
        window.set_maximized(true);
    } else if !enabled("TERRAN_WINDOWED") {
        window.mode = FULLSCREEN;
    }
}

fn toggle(keys: Res<ButtonInput<KeyCode>>, mut window: Single<&mut Window, With<PrimaryWindow>>) {
    if keys.just_pressed(KeyCode::F11) {
        window.mode = match window.mode {
            WindowMode::Windowed => FULLSCREEN,
            _ => WindowMode::Windowed,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn only_wayland_vulkan_uses_mailbox() {
        assert_eq!(present_mode(true, Backends::VULKAN), PresentMode::Mailbox);
        assert_eq!(present_mode(false, Backends::VULKAN), PresentMode::Fifo);
        assert_eq!(present_mode(true, Backends::GL), PresentMode::Fifo);
    }

    #[test]
    fn f11_toggles_once_per_press_and_only_for_the_primary_window() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, toggle);
        let primary = app
            .world_mut()
            .spawn((
                PrimaryWindow,
                Window {
                    mode: FULLSCREEN,
                    ..default()
                },
            ))
            .id();
        let secondary = app.world_mut().spawn(Window::default()).id();
        let mode = |app: &App, entity| app.world().get::<Window>(entity).unwrap().mode;

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F11);
        app.update();
        assert_eq!(mode(&app, primary), WindowMode::Windowed);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.update();
        assert_eq!(mode(&app, primary), WindowMode::Windowed);

        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::F11);
        keys.press(KeyCode::F11);
        app.update();
        assert_eq!(mode(&app, primary), FULLSCREEN);
        assert_eq!(mode(&app, secondary), WindowMode::Windowed);
    }
}
