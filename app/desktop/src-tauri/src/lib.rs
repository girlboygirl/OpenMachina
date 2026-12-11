mod ableton_service;
mod audio_service;
mod commands;
mod config;
mod hardware;
mod live_service;
mod midi_service;
mod state;

use tauri::Manager;

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .setup(|app| {
            let state = state::AppState::new(app.handle())
                .unwrap_or_else(|error| panic!("failed to initialise OpenMachina: {error:#}"));
            let start_minimized = state
                .settings
                .lock()
                .map(|settings| settings.start_minimized)
                .unwrap_or(false);
            app.manage(state);
            if start_minimized && let Some(window) = app.get_webview_window("main") {
                // The window is shown after setup; minimize once the runtime has
                // made it visible so the initial show does not override this.
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    let _ = window.minimize();
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::save_settings,
            commands::save_live_config,
            commands::save_profile,
            commands::ableton_command,
            commands::refresh_ableton,
            commands::get_ableton_status,
            commands::get_audio_status,
            commands::get_live_status,
            commands::get_midi_status,
            commands::get_surface_status,
            commands::set_surface_mode,
            commands::start_live,
            commands::start_midi,
            commands::stop_live,
            commands::stop_midi,
            commands::refresh_hardware,
            commands::reconnect_hardware,
            commands::list_midi_ports,
            commands::run_led_test,
            commands::run_display_test,
            commands::display_preview,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build OpenMachina");

    app.run(|app_handle, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            app_handle.state::<state::AppState>().shutdown();
        }
    });
}
