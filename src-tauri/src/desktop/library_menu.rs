use tauri::{Runtime, menu::MenuItemKind};

/// Imports are library writes; exports and library switching are not.
pub(crate) fn update_imports<R: Runtime>(
    app: &tauri::AppHandle<R>,
    writable: bool,
) -> tauri::Result<()> {
    let Some(MenuItemKind::Submenu(file_menu)) = app.menu().and_then(|menu| menu.get("file_menu"))
    else {
        return Ok(());
    };
    for id in ["import_feeds", "import_bookmarks"] {
        if let Some(MenuItemKind::MenuItem(control)) = file_menu.get(id) {
            control.set_enabled(writable)?;
        }
    }
    Ok(())
}

/// Leaves Open Library available, so that the user can choose another one.
pub(crate) fn disable_when_library_cannot_open<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> tauri::Result<()> {
    update_imports(app, false)?;
    if let Some(MenuItemKind::Submenu(file_menu)) =
        app.menu().and_then(|menu| menu.get("file_menu"))
    {
        for id in ["export_feeds", "export_saved_articles"] {
            if let Some(MenuItemKind::MenuItem(control)) = file_menu.get(id) {
                control.set_enabled(false)?;
            }
        }
    }
    Ok(())
}
