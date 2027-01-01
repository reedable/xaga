use super::{collection_filter_menu, error_console_window, favorites_menu, history_navigation};
use crate::*;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, MenuItemKind, PredefinedMenuItem, Submenu};

// ── Menu helpers ───────────────────────────────────────────────────────────────

/// Move the checkmark to `selected` ("summary" | "reader").
pub(crate) fn update_view_checkmarks<R: Runtime>(app: &tauri::AppHandle<R>, selected: &str) {
    let Some(menu) = app.menu() else { return };
    let view = menu
        .items()
        .unwrap_or_default()
        .into_iter()
        .find_map(|item| match item {
            MenuItemKind::Submenu(sub) if sub.id().as_ref() == "view_menu" => Some(sub),
            _ => None,
        });

    let Some(view) = view else { return };

    for (entity_id, value) in [
        ("html_reader_view:summary", "summary"),
        ("html_reader_view:reader", "reader"),
    ] {
        if let Some(MenuItemKind::Check(item)) = view.get(entity_id) {
            item.set_checked(value == selected).ok();
        }
    }
}

pub(crate) fn update_show_sidebar_checkmark<R: Runtime>(app: &tauri::AppHandle<R>, show: bool) {
    let Some(menu) = app.menu() else { return };
    let view = menu
        .items()
        .unwrap_or_default()
        .into_iter()
        .find_map(|item| match item {
            MenuItemKind::Submenu(sub) if sub.id().as_ref() == "view_menu" => Some(sub),
            _ => None,
        });
    let Some(view) = view else { return };
    if let Some(MenuItemKind::Check(item)) = view.get("show_sidebar") {
        item.set_checked(show).ok();
    }
}

/// Move the checkmark to `selected` ("auto" | "light" | "dark").
pub(crate) fn update_theme_checkmarks<R: Runtime>(app: &tauri::AppHandle<R>, selected: &str) {
    let Some(menu) = app.menu() else { return };
    // The theme items live inside the "view_menu" submenu, one level down.
    let view = menu
        .items()
        .unwrap_or_default()
        .into_iter()
        .find_map(|item| match item {
            MenuItemKind::Submenu(sub) if sub.id().as_ref() == "view_menu" => Some(sub),
            _ => None,
        });

    let Some(view) = view else { return };

    for (entity_id, value) in [
        ("theme_auto", "auto"),
        ("theme_light", "light"),
        ("theme_dark", "dark"),
    ] {
        if let Some(MenuItemKind::Check(item)) = view.get(entity_id) {
            item.set_checked(value == selected).ok();
        }
    }
}

// ── Commands ───────────────────────────────────────────────────────────────────

#[tauri::command]
pub(crate) fn set_find_enabled(app: tauri::AppHandle, enabled: bool) {
    if let Some(MenuItemKind::MenuItem(item)) = app.menu().and_then(|m| m.get("find")) {
        item.set_enabled(enabled).ok();
    }
}

pub(crate) fn build(app: &tauri::AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    // Defaults corrected by setup() once settings are loaded.
    let initial_theme = "auto";
    let initial_html_reader_view = crate::settings::DEFAULT_HTML_READER_VIEW;

    let app_menu = Submenu::with_items(
        app,
        "Xaga",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "open_settings", "Settings…", true, Some("cmd+,"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", "Quit Xaga", true, Some("cmd+q"))?,
        ],
    )?;
    let file_menu = Submenu::with_id_and_items(
        app,
        "file_menu",
        "File",
        true,
        &[
            &MenuItem::with_id(app, "open_library", "Open Library", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            // Native `performClose:` on the focused window raises the same
            // CloseRequested as the title-bar button, so each window's close
            // handling (shutdown, Settings save, loader capture) applies.
            &PredefinedMenuItem::close_window(app, Some("Close Window"))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(
                app,
                "import_feeds",
                "Import Feeds From OPML\u{2026}",
                false,
                None::<&str>,
            )?,
            &MenuItem::with_id(
                app,
                "export_feeds",
                "Export Feeds as OPML\u{2026}",
                true,
                None::<&str>,
            )?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(
                app,
                "import_bookmarks",
                "Import Bookmarks\u{2026}",
                false,
                None::<&str>,
            )?,
            &MenuItem::with_id(
                app,
                "export_saved_articles",
                "Export Saved Articles\u{2026}",
                true,
                None::<&str>,
            )?,
        ],
    )?;
    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "find", "Find\u{2026}", false, Some("cmd+f"))?,
        ],
    )?;
    let filter_items = collection_filter_menu::build(app)?;
    let view_menu = Submenu::with_id_and_items(
        app,
        "view_menu",
        "View",
        true,
        &[
            &CheckMenuItem::with_id(
                app,
                "theme_auto",
                "Auto (System)",
                true,
                initial_theme == "auto",
                None::<&str>,
            )?,
            &CheckMenuItem::with_id(
                app,
                "theme_light",
                "Light",
                true,
                initial_theme == "light",
                None::<&str>,
            )?,
            &CheckMenuItem::with_id(
                app,
                "theme_dark",
                "Dark",
                true,
                initial_theme == "dark",
                None::<&str>,
            )?,
            &PredefinedMenuItem::separator(app)?,
            &CheckMenuItem::with_id(
                app,
                "show_sidebar",
                "Show Sidebar",
                true,
                true,
                None::<&str>,
            )?,
            &filter_items[0],
            &filter_items[1],
            &filter_items[2],
            &PredefinedMenuItem::separator(app)?,
            &CheckMenuItem::with_id(
                app,
                "html_reader_view:summary",
                "Summary",
                true,
                initial_html_reader_view == "summary",
                None::<&str>,
            )?,
            &CheckMenuItem::with_id(
                app,
                "html_reader_view:reader",
                "Reader",
                true,
                initial_html_reader_view == "reader",
                None::<&str>,
            )?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(
                app,
                "open_error_console",
                "Error Console",
                true,
                None::<&str>,
            )?,
            &PredefinedMenuItem::fullscreen(app, Some("Enter Full Screen"))?,
        ],
    )?;
    // Both commands start unavailable; `history_navigation` enables them for
    // the focused window.
    let history_menu = Submenu::with_id_and_items(
        app,
        history_navigation::MENU_ID,
        "History",
        true,
        &[
            &MenuItem::with_id(
                app,
                history_navigation::BACK_ID,
                "Back",
                false,
                Some("cmd+["),
            )?,
            &MenuItem::with_id(
                app,
                history_navigation::FORWARD_ID,
                "Forward",
                false,
                Some("cmd+]"),
            )?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(
                app,
                "clear_history",
                "Clear Website Data…",
                true,
                None::<&str>,
            )?,
        ],
    )?;
    let window_menu = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
        ],
    )?;
    let favorites_menu = favorites_menu::build(app, &[])?;
    Menu::with_items(
        app,
        &[
            &app_menu,
            &file_menu,
            &edit_menu,
            &view_menu,
            &history_menu,
            &favorites_menu,
            &window_menu,
        ],
    )
}

pub(crate) fn on_event(app: &tauri::AppHandle, event: tauri::menu::MenuEvent) {
    match event.id().as_ref() {
        "open_error_console" => {
            if let Err(error) =
                error_console_window::open_error_console(app.clone(), app.state(), None)
            {
                log::error!("error console: {error}");
            }
        }
        "open_library" => {
            events::emit_app(app, events::AppEvent::MenuOpenLibrary);
        }
        // File-path operations are orchestrated entirely on the native side:
        // the dialog opens in Rust and the work runs without a webview-facing
        // command, so no path is ever taken from the renderer
        // (docs/architecture/security/command_surface.md). Completion is reported back via
        // the `feeds:*` / `bookmarks:*` events.
        "import_feeds" => native::import_feeds_dialog(app),
        "export_feeds" => native::export_feeds_dialog(app),
        "import_bookmarks" => native::import_bookmarks_dialog(app),
        "export_saved_articles" => native::export_saved_articles_dialog(app),
        "open_settings" => {
            if let Some(win) = app.get_webview_window("settings") {
                win.show().ok();
                win.set_focus().ok();
            } else {
                let proxy = match ui_network::start(app, "settings") {
                    Ok(proxy) => proxy,
                    Err(error) => {
                        log::error!("settings network policy: {error}");
                        return;
                    }
                };
                let builder = WebviewWindowBuilder::new(
                    app,
                    "settings",
                    WebviewUrl::App("index.html".into()),
                )
                .title("Settings")
                .inner_size(680.0, 520.0)
                .visible(false);
                // The page draws the title bar and its tabs (Settings.tsx).
                #[cfg(target_os = "macos")]
                let builder = builder
                    .title_bar_style(tauri::TitleBarStyle::Overlay)
                    .hidden_title(true);
                let builder = match ui_network::configure_window(builder, proxy.port) {
                    Ok(builder) => builder,
                    Err(error) => {
                        log::error!("settings WebView policy: {error}");
                        return;
                    }
                };
                if let Ok(win) = builder.build() {
                    ui_network::retain_for_window(&win, proxy);
                    // Build hidden, paint the theme color, then reveal — same
                    // anti-flash treatment as the main window (A3).
                    let theme = app.state::<AppState>().theme.read().unwrap().clone();
                    let color = theme_background_color(&theme, &win);
                    let _ = win.set_background_color(Some(color));
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
        }
        id @ ("theme_auto" | "theme_light" | "theme_dark") => {
            let theme = match id {
                "theme_auto" => "auto",
                "theme_light" => "light",
                _ => "dark",
            };
            update_theme_checkmarks(app, theme);
            events::emit_app(app, events::AppEvent::MenuSetTheme(theme.to_string()));
        }
        "show_sidebar" => {
            let checked = app
                .menu()
                .and_then(|menu| {
                    menu.items().ok()?.into_iter().find_map(|item| match item {
                        MenuItemKind::Submenu(sub) if sub.id().as_ref() == "view_menu" => Some(sub),
                        _ => None,
                    })
                })
                .and_then(|view| view.get("show_sidebar"))
                .and_then(|item| match item {
                    MenuItemKind::Check(c) => c.is_checked().ok(),
                    _ => None,
                })
                .unwrap_or(true);
            events::emit_app(app, events::AppEvent::MenuShowSidebar(checked));
        }
        id @ ("html_reader_view:summary" | "html_reader_view:reader") => {
            let view = id.split(':').nth(1).unwrap_or("");
            update_view_checkmarks(app, view);
            events::emit_app(app, events::AppEvent::MenuHtmlReaderView(view.to_string()));
        }
        "clear_history" => {
            events::emit_app(app, events::AppEvent::MenuClearHistory);
        }
        id if history_navigation::Direction::from_menu_id(id).is_some() => {
            if let Some(direction) = history_navigation::Direction::from_menu_id(id) {
                history_navigation::navigate(app, direction);
            }
        }
        "find" => {
            events::emit_app(app, events::AppEvent::MenuFind);
        }
        "quit" => {
            app.exit(0);
        }
        id => {
            if let Some(filter) = collection_filter_menu::selection(id) {
                // A native check item toggles itself before this handler runs.
                collection_filter_menu::update(app, filter);
                events::emit_app(app, events::AppEvent::MenuCollectionFilter(filter));
            } else if let Some(key) = favorites_menu::selection(id)
                && app.state::<AppState>().document_indexing()
            {
                // Native menus belong to the app; favorite navigation belongs
                // to its main window, including when Settings owns focus.
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                    events::emit_app(&window, events::AppEvent::MenuFavorite(key.to_string()));
                }
            }
        }
    }
}
