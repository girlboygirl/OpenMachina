mod ableton_service;
mod commands;
mod config;
mod hardware;
mod state;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let state = state::AppState::new(app.handle())
                .unwrap_or_else(|error| panic!("failed to initialise OpenMachina: {error:#}"));
            app.manage(state);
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
            commands::refresh_hardware,
            commands::list_midi_ports,
            commands::run_led_test,
            commands::run_display_test,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run OpenMachina");
}
