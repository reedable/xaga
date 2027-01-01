use tauri::{Manager, State};

use crate::error_console::ErrorConsole;

#[tauri::command]
pub(crate) fn open_error_console(
    app: tauri::AppHandle,
    history: State<'_, ErrorConsole>,
    group_id: Option<String>,
) -> Result<(), String> {
    history.select(group_id);
    if let Some(window) = app.get_webview_window("error-console") {
        crate::error_console::changed(&app);
        window.unminimize().map_err(|e| e.to_string())?;
        window.show().map_err(|e| e.to_string())?;
        return window.set_focus().map_err(|e| e.to_string());
    }
    let proxy = crate::ui_network::start(&app, "error-console").map_err(|e| e.to_string())?;
    let state = app.state::<crate::AppState>();
    let theme = state.theme.read().unwrap().clone();
    let xaga_colors = *state.xaga_colors.read().unwrap();
    let builder = tauri::WebviewWindowBuilder::new(
        &app,
        "error-console",
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title("Error Console")
    .inner_size(800.0, 600.0)
    .visible(false)
    .initialization_script(crate::theme::theme_bootstrap_script(&theme, xaga_colors));
    let window = crate::ui_network::configure_window(builder, proxy.port)
        .map_err(|e| e.to_string())?
        .build()
        .map_err(|e| e.to_string())?;
    crate::ui_network::retain_for_window(&window, proxy);
    window
        .set_background_color(Some(crate::theme::theme_background_color(&theme, &window)))
        .map_err(|e| e.to_string())?;
    window.show().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())
}
