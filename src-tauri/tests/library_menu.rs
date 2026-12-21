//! Production File menu enablement in writable and read-only libraries.
#![allow(dead_code, unused_imports)]
#[cfg(target_os = "macos")]
include!("../src/lib.rs");

#[cfg(not(target_os = "macos"))]
fn main() {}
#[cfg(target_os = "macos")]
fn main() {
    let mut context = app_context();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default()
        .menu(menus::build)
        .setup(|app| {
            let ids = [
                "import_feeds",
                "import_bookmarks",
                "export_feeds",
                "export_bookmarks",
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
            for writable in [false, true, false] {
                library_menu::update_imports(app.handle(), writable)?;
                for (index, id) in ids.iter().enumerate() {
                    let Some(MenuItemKind::MenuItem(control)) = file_menu.get(*id) else {
                        panic!("File menu item missing: {id}");
                    };
                    assert_eq!(control.is_enabled()?, index >= 2 || writable, "{id}");
                }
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
