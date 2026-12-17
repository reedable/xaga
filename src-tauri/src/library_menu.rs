use tauri::{Runtime, menu::MenuItemKind};

/// Imports are library writes; exports and library switching are not.
pub(super) fn update_imports<R: Runtime>(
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

pub(super) fn disable_when_library_cannot_open<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> tauri::Result<()> {
    if let Some(MenuItemKind::Submenu(file_menu)) =
        app.menu().and_then(|menu| menu.get("file_menu"))
    {
        file_menu.set_enabled(false)?;
    }
    Ok(())
}
