use bevy::prelude::*;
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

fn launch(mut window: Single<&mut Window, With<PrimaryWindow>>) {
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
