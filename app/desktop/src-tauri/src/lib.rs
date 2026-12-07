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
            commands::list_midi_ports,
            commands::run_led_test,
            commands::run_display_test,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build OpenMachina");

    app.run(|app_handle, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            app_handle.state::<state::AppState>().shutdown();
        }
    });
}
