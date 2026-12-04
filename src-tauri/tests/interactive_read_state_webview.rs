//! Manual smoke test of the committed unread event in the native webview.
//! Requires the installed embedding model and the Vite server on port 1422.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");
#[path = "support/app_state.rs"]
mod app_state;

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use std::time::Duration;
    use xaga_core::embeddings::{Job, Tier};
    use xaga_core::library_writer::{LibraryWriter, Tier as WriteTier};

    if std::env::var_os("XAGA_TEST_INTERACTIVE_READ_STATE_WEBVIEW").is_none() {
        return;
    }

    let library = tempfile::tempdir().unwrap();
    let path = library.path().to_path_buf();
    let state = app_state::test_state(path.clone());
    let writer = LibraryWriter::start(
        path.clone(),
        xaga_core::library::acquire_lock(&path).unwrap(),
    );
    state.library.write().unwrap().writer = Some(writer.clone());

    let mut context = app_context();
    context.config_mut().app.windows.clear();
    context.config_mut().build.dev_url = Some("http://127.0.0.1:1422".parse().unwrap());

    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![commands::entries::mark_entry_read])
        .setup(move |app| {
            let handle = app.handle().clone();
            let watchdog = handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(90)).await;
                eprintln!("FAIL: timed out waiting for the committed read-state event");
                watchdog.exit(1);
            });
            tauri::async_runtime::spawn(async move {
                let id = "interactive-read-state";
                let mut article = writer
                    .save_article(
                        WriteTier::Interactive,
                        id.into(),
                        "https://example.org/interactive-read-state".into(),
                        "Synthetic article".into(),
                        None,
                        None,
                        None,
                        None,
                        "Synthetic Markdown body.".into(),
                        Default::default(),
                    )
                    .await
                    .unwrap();
                article.meta = writer
                    .set_entry_unread(WriteTier::Interactive, id.into(), true)
                    .await
                    .unwrap();

                let service = EmbeddingService::start(path, writer.clone()).await.unwrap();
                let db = service.read_handle();
                service.enqueue(
                    Tier::Interactive,
                    Job::UpsertEntry {
                        article,
                        tag_ids: vec![],
                        annotation_tag_ids: Default::default(),
                    },
                );
                loop {
                    let rows = db.list_entries_by_ids(&[id.into()]).await.unwrap();
                    if rows.iter().any(|entry| entry.is_unread) {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }

                let unread = service.subscribe_to_unread_changed();
                *handle.state::<AppState>().embedding_service.lock().unwrap() = Some(service);
                let event_handle = handle.clone();
                tauri::async_runtime::spawn(async move {
                    while let Ok(entry) = unread.recv_async().await {
                        events::emit_domain(
                            &event_handle,
                            xaga_core::events::DomainEvent::UnreadChanged(entry),
                        );
                    }
                });

                let window_handle = handle.clone();
                handle
                    .run_on_main_thread(move || {
                        WebviewWindowBuilder::new(
                            &window_handle,
                            "main",
                            WebviewUrl::App("e2e/native-interactive-read-state.html".into()),
                        )
                        .visible(false)
                        .build()
                        .unwrap();
                    })
                    .unwrap();

                loop {
                    if let Some(window) = handle.get_webview_window("main") {
                        let title = window.title().unwrap();
                        if title == "PASS: committed read state received" {
                            let entry = xaga_core::persistence::entries::read_entry(
                                &handle.state::<AppState>().library_path(),
                                id,
                            )
                            .await
                            .unwrap();
                            assert!(!entry.is_unread);
                            println!("{title}");
                            let service = handle
                                .state::<AppState>()
                                .embedding_service
                                .lock()
                                .unwrap()
                                .take();
                            service.unwrap().shutdown().await;
                            writer.shutdown().await;
                            handle.exit(0);
                            break;
                        }
                        if title.starts_with("FAIL:") {
                            eprintln!("{title}");
                            handle.exit(1);
                            break;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            });
            Ok(())
        })
        .build(context)
        .unwrap()
        .run(|_, _| {});
}
