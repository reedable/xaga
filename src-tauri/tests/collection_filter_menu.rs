//! Native filter menu construction, checkmarks, and Cocoa action dispatch.
#[path = "../src/collection_filter.rs"]
#[allow(dead_code, unused_imports)]
mod collection_filter;
#[path = "../src/desktop/collection_filter_menu.rs"]
#[allow(dead_code, unused_imports)]
mod collection_filter_menu;

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use collection_filter::CollectionFilter;
    use objc2::{MainThreadMarker, msg_send, runtime::AnyObject};
    use objc2_app_kit::NSApplication;
    use std::sync::{Arc, Mutex};
    use tauri::{
        RunEvent,
        menu::{CheckMenuItem, Menu, MenuItemKind, Submenu},
    };
    let received = Arc::new(Mutex::new(Vec::new()));
    let captured = received.clone();
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default()
        .on_menu_event(move |app, event| {
            if let Some(value) = collection_filter_menu::selection(event.id().as_ref()) {
                collection_filter_menu::update(app, value);
                let MenuItemKind::Submenu(view) = app.menu().unwrap().get("view_menu").unwrap()
                else {
                    panic!("View menu missing");
                };
                for id in [
                    "collection_filter_unread",
                    "collection_filter_saved",
                    "collection_filter_all",
                ] {
                    let MenuItemKind::Check(item) = view.get(id).unwrap() else {
                        panic!("check item missing");
                    };
                    assert_eq!(
                        item.is_checked().unwrap(),
                        collection_filter_menu::selection(id) == Some(value)
                    );
                    assert!(item.is_enabled().unwrap());
                }
                let mut values = captured.lock().unwrap();
                values.push(value);
                if values.len() == 3 {
                    app.exit(0);
                }
            }
        })
        .setup(|app| {
            let [all, unread, saved] = collection_filter_menu::build(app.handle())?;
            assert!(!unread.is_checked()?);
            assert!(!saved.is_checked()?);
            assert!(all.is_checked()?);
            let show = CheckMenuItem::with_id(
                app,
                "show_sidebar",
                "Show Sidebar",
                true,
                true,
                None::<&str>,
            )?;
            let view = Submenu::with_id_and_items(
                app,
                "view_menu",
                "View",
                true,
                &[&show, &all, &unread, &saved],
            )?;
            app.set_menu(Menu::with_items(app, &[&view])?)?;
            // The operation behind the command the UI calls when its filter changes.
            collection_filter_menu::update(app.handle(), CollectionFilter::Saved);
            assert!(!unread.is_checked()?);
            assert!(saved.is_checked()?);
            assert!(!all.is_checked()?);
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                handle.exit(1);
            });
            Ok(())
        })
        .build(context)
        .unwrap();
    app.run(move |_, event| {
        if matches!(event, RunEvent::Ready) {
            let mtm = MainThreadMarker::new().unwrap();
            let native = NSApplication::sharedApplication(mtm);
            // SAFETY: live Cocoa menu objects, accessed on the main thread.
            unsafe {
                let menu: *mut AnyObject = msg_send![&*native, mainMenu];
                let item: *mut AnyObject = msg_send![menu, itemAtIndex: 0isize];
                let view: *mut AnyObject = msg_send![item, submenu];
                let _: () = msg_send![view, performActionForItemAtIndex: 1isize];
                let _: () = msg_send![view, performActionForItemAtIndex: 2isize];
                let _: () = msg_send![view, performActionForItemAtIndex: 3isize];
            }
        }
        if matches!(event, RunEvent::Exit) {
            assert_eq!(
                *received.lock().unwrap(),
                [
                    CollectionFilter::All,
                    CollectionFilter::Unread,
                    CollectionFilter::Saved
                ]
            );
            println!("PASS: native collection filter menu synchronization and dispatch");
        }
    });
}
