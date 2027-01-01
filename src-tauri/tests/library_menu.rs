//! Production File menu enablement in writable and read-only libraries.
#![allow(dead_code, unused_imports)]
#[cfg(target_os = "macos")]
include!("../src/lib.rs");

#[cfg(not(target_os = "macos"))]
fn main() {}
#[cfg(target_os = "macos")]
fn main() {
    use tauri::menu::MenuItemKind;
    let mut context = app_context();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default()
        .menu(desktop::menus::build)
        .setup(|app| {
            let ids = [
                "import_feeds",
                "import_bookmarks",
                "export_feeds",
                "export_saved_articles",
                "open_library",
            ];
            let Some(MenuItemKind::Submenu(file_menu)) =
                app.menu().and_then(|menu| menu.get("file_menu"))
            else {
                panic!("File submenu missing");
            };
            assert!(
                file_menu.items()?.iter().any(|item| matches!(
                    item,
                    MenuItemKind::Predefined(p) if p.text().ok().as_deref() == Some("Close Window")
                )),
                "File menu lacks Close Window"
            );
            let Some(MenuItemKind::Submenu(history_menu)) =
                app.menu().and_then(|menu| menu.get("history_menu"))
            else {
                panic!("History submenu missing");
            };
            let history_ids: Vec<_> = history_menu
                .items()?
                .iter()
                .map(|item| item.id().as_ref().to_string())
                .collect();
            assert_eq!(
                history_ids[..2],
                ["history_back", "history_forward"],
                "History menu starts with Back and Forward"
            );
            for (id, text) in [("history_back", "Back"), ("history_forward", "Forward")] {
                let Some(MenuItemKind::MenuItem(item)) = history_menu.get(id) else {
                    panic!("History menu item missing: {id}");
                };
                assert_eq!(item.text()?, text);
                assert!(!item.is_enabled()?, "{id} starts unavailable");
            }
            for writable in [false, true, false] {
                desktop::library_menu::update_imports(app.handle(), writable)?;
                for (index, id) in ids.iter().enumerate() {
                    let Some(MenuItemKind::MenuItem(control)) = file_menu.get(*id) else {
                        panic!("File menu item missing: {id}");
                    };
                    assert_eq!(control.is_enabled()?, index >= 2 || writable, "{id}");
                }
            }
            desktop::library_menu::disable_when_library_cannot_open(app.handle())?;
            assert!(file_menu.is_enabled()?, "File menu stays available");
            for id in ids {
                let Some(MenuItemKind::MenuItem(control)) = file_menu.get(id) else {
                    panic!("File menu item missing: {id}");
                };
                assert_eq!(control.is_enabled()?, id == "open_library", "{id}");
            }
            println!(
                "PASS: native imports follow library mode; export and switching remain enabled"
            );
            app.handle().exit(0);
            Ok(())
        })
        .build(context)
        .unwrap();
    app.run(|_, _| {});
}
