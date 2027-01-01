//! Desktop-only code: menus, windows, and relaunching. Only this folder uses AppKit.

mod collection_filter_menu;
pub(crate) mod error_console_window;
pub(crate) mod favorites_menu;
#[cfg(target_os = "macos")]
pub(crate) mod full_screen;
pub(crate) mod history_navigation;
pub(crate) mod library_menu;
pub(crate) mod menus;
pub(crate) mod relaunch;
mod system_accent;
pub(crate) mod window_address;

pub(crate) use collection_filter_menu::update as update_collection_filter;
pub(crate) use system_accent::system_accent;

use crate::*;
use tauri_plugin_window_state::StateFlags;

/// Adds the desktop plugins, menus, and handlers, then runs the app.
pub(crate) fn run(builder: tauri::Builder<tauri::Wry>) {
    let app = builder
        .plugin(
            // Transient article-loader webviews (label "loader-{id}", see
            // article_loader.rs) are created and closed constantly; persisting
            // their geometry bloats .window-state.json without ever being
            // reused. Skip them; "main"/"settings" are still tracked.
            // (Returns true to save, false to skip.)
            // VISIBLE is dropped so the plugin does not show() the window on
            // restore — `setup()` reveals the main window itself, only after
            // painting it the theme color, to avoid the white startup flash
            // (A3). Geometry (size/position/maximized) is still restored.
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::all().difference(StateFlags::VISIBLE))
                .with_filter(|label| !label.starts_with("loader-"))
                .build(),
        )
        .plugin(window_address::plugin())
        .menu(menus::build)
        .on_menu_event(menus::on_event)
        .build(app_context())
        .expect("error while building tauri application");

    install_signal_handler(app.handle().clone());

    app.run(handle_run_event);
}

pub(crate) fn handle_run_event(app: &tauri::AppHandle, event: tauri::RunEvent) {
    if let tauri::RunEvent::WindowEvent {
        label,
        event: tauri::WindowEvent::Focused(true),
        ..
    } = &event
    {
        // The History menu follows whichever window the person is using.
        history_navigation::refresh_for(app, Some(label));
    }
    #[cfg(target_os = "macos")]
    if let tauri::RunEvent::WindowEvent {
        label,
        event: tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Focused(true),
        ..
    } = &event
        && label == "main"
    {
        full_screen::watch(app);
    }
    match event {
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } if label == "main" => {
            api.prevent_close();
            if let Some(w) = app.get_webview_window("main") {
                w.hide().ok();
            }
            begin_shutdown(app, false, false);
        }
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Focused(true),
            ..
        } if label == "main" => crate::write_ownership::on_focus(app),
        tauri::RunEvent::ExitRequested { api, .. } => {
            api.prevent_exit();
            begin_shutdown(app, false, true);
        }
        _ => {}
    }
}

/// Installs a SIGINT/SIGTERM handler that drains the embedding service before exit.
fn install_signal_handler(app_handle: tauri::AppHandle) {
    ctrlc::set_handler(move || {
        let state = app_handle.state::<AppState>();
        if !shutdown::claim_shutdown(&state.shutdown_started) {
            return;
        }
        events::emit_domain(
            &app_handle,
            xaga_core::events::DomainEvent::EmbeddingShutdown,
        );
        // Signals always exit, irrespective of the service's restart outcome.
        tauri::async_runtime::block_on(shutdown::shutdown_library(&state, false));
        crate::run_log::finish(&app_handle);
        std::process::exit(0);
    })
    .expect("failed to install signal handler");
}
