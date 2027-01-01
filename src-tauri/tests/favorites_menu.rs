//! Real macOS menu construction, replacement, window gating, and native action dispatch.
//! Run in a desktop session; this does not open a user's library.
#[path = "../src/error.rs"]
#[allow(dead_code, unused_imports)]
mod error;
#[path = "../src/desktop/favorites_menu.rs"]
mod favorites_menu;

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use objc2::{MainThreadMarker, msg_send, runtime::AnyObject};
    use objc2_app_kit::NSApplication;
    use std::sync::{Arc, Mutex};
    use tauri::{
        RunEvent, WebviewUrl, WebviewWindowBuilder,
        menu::{Menu, MenuItemKind, Submenu},
    };

    let received = Arc::new(Mutex::new(Vec::<String>::new()));
    let captured = received.clone();
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default()
        .on_menu_event(move |app, event| {
            if let Some(key) = favorites_menu::selection(event.id().as_ref()) {
                let mut received = captured.lock().unwrap();
                received.push(key.to_string());
                if received.len() == 2 {
                    assert_eq!(*received, ["all", "latest"]);
                    app.exit(0);
                }
            }
        })
        .setup(|app| {
            let history = Submenu::with_id(app, "history", "History", true)?;
            let favorites = favorites_menu::build(app.handle(), &[])?;
            let window_menu = Submenu::with_id(app, "window", "Window", true)?;
            let menu = Menu::with_items(app, &[&history, &favorites, &window_menu])?;
            app.set_menu(menu)?;
            favorites_menu::set_visible(app.handle(), false)?;
            assert!(app.menu().unwrap().get("favorites_menu").is_none());
            favorites_menu::set_visible(app.handle(), true)?;
            assert!(app.menu().unwrap().get("favorites_menu").is_some());
            let main = WebviewWindowBuilder::new(
                app,
                "main",
                WebviewUrl::External("about:blank".parse()?),
            )
            .visible(false)
            .build()?;
            let settings = WebviewWindowBuilder::new(
                app,
                "settings",
                WebviewUrl::External("about:blank".parse()?),
            )
            .visible(false)
            .build()?;
            let items = || {
                serde_json::from_value(serde_json::json!([
                    {"key": "latest", "title": "Renamed target", "enabled": true},
                    {"key": "missing", "title": "Favorite Unavailable", "enabled": true},
                    {"key": "loading", "title": "Loading Favorite…", "enabled": false}
                ]))
                .unwrap()
            };
            assert!(matches!(
                favorites_menu::set_favorites_menu(app.handle().clone(), settings, items()),
                Err(error::AppError::Unauthorized)
            ));
            assert_eq!(favorites.items()?.len(), 1);
            favorites_menu::set_favorites_menu(app.handle().clone(), main.clone(), items())?;
            let menu = app.menu().unwrap();
            assert_eq!(
                menu.items()?
                    .iter()
                    .map(|item| item.id().as_ref())
                    .collect::<Vec<_>>(),
                ["history", "favorites_menu", "window"]
            );
            let MenuItemKind::Submenu(projected) = menu.items()?.remove(1) else {
                panic!("submenu")
            };
            let rows = projected.items()?;
            assert_eq!(rows.len(), 5);
            let MenuItemKind::MenuItem(target) = &rows[2] else {
                panic!("target")
            };
            assert_eq!(target.text()?, "Renamed target");
            let MenuItemKind::MenuItem(loading) = &rows[4] else {
                panic!("loading")
            };
            assert!(!loading.is_enabled()?);
            // Empty projection removes the separator and targets, preserving All Items.
            favorites_menu::set_favorites_menu(app.handle().clone(), main.clone(), Vec::new())?;
            let MenuItemKind::Submenu(empty) = app.menu().unwrap().items()?.remove(1) else {
                panic!("empty")
            };
            assert_eq!(empty.items()?.len(), 1);
            let nested = serde_json::from_value(serde_json::json!([
                {"key": "group", "title": "Research", "enabled": true, "children": [
                    {"key": "inner", "title": "Background", "enabled": true, "children": [
                        {"key": "latest", "title": "Nested target", "enabled": true}
                    ]},
                    {"key": "empty", "title": "Empty group", "enabled": true, "children": []}
                ]}
            ]))
            .unwrap();
            favorites_menu::set_favorites_menu(app.handle().clone(), main, nested)?;
            let MenuItemKind::Submenu(root) = app.menu().unwrap().items()?.remove(1) else {
                panic!("root")
            };
            let MenuItemKind::Submenu(group) = root.items()?.remove(2) else {
                panic!("group")
            };
            let MenuItemKind::Submenu(empty_group) = group.items()?.remove(1) else {
                panic!("empty group")
            };
            let MenuItemKind::MenuItem(empty_item) = empty_group.items()?.remove(0) else {
                panic!("empty item")
            };
            assert!(!empty_item.text()?.trim().is_empty());
            assert!(!empty_item.is_enabled()?);
            Ok(())
        })
        .build(context)
        .expect("native menu test app");
    let timeout = app.handle().clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(15));
        eprintln!("native favorite action dispatch timed out");
        timeout.exit(1);
    });
    app.run(move |_, event| {
        if matches!(event, RunEvent::Ready) {
            let mtm = MainThreadMarker::new().unwrap();
            let native_app = NSApplication::sharedApplication(mtm);
            // SAFETY: live NSApplication menu objects, accessed on the main thread.
            // Trigger actual Cocoa menu actions rather than calling our handler.
            unsafe {
                let menu: *mut AnyObject = msg_send![&*native_app, mainMenu];
                let item: *mut AnyObject = msg_send![menu, itemAtIndex: 1isize];
                let submenu: *mut AnyObject = msg_send![item, submenu];
                let _: () = msg_send![submenu, performActionForItemAtIndex: 0isize];
                let group_item: *mut AnyObject = msg_send![submenu, itemAtIndex: 2isize];
                let group: *mut AnyObject = msg_send![group_item, submenu];
                let inner_item: *mut AnyObject = msg_send![group, itemAtIndex: 0isize];
                let inner: *mut AnyObject = msg_send![inner_item, submenu];
                let _: () = msg_send![inner, performActionForItemAtIndex: 0isize];
            }
        }
        if matches!(event, RunEvent::Exit) {
            assert_eq!(*received.lock().unwrap(), ["all", "latest"]);
            eprintln!("native favorites menu passed");
        }
    });
}
