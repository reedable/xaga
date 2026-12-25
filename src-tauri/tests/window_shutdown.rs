//! Runs production close/Quit coordination in child processes with isolated libraries.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");
#[path = "support/app_state.rs"]
mod app_state;

fn main() {
    if let Ok(directory) = std::env::var("XAGA_SHUTDOWN_FIXTURE") {
        let directory = PathBuf::from(directory);
        if directory.join("predecessor").exists() {
            let lock = xaga_core::library::acquire_lock(&directory).expect("successor write mode");
            assert!(
                std::fs::read_to_string(xaga_core::library::entry_path(&directory, "abcdef123456"))
                    .unwrap()
                    .contains("pending edit")
            );
            std::fs::write(directory.join("successor"), "write mode").unwrap();
            drop(lock);
            // The predecessor deleted its log before starting this process.
            let logs = PathBuf::from(std::env::var("XAGA_SHUTDOWN_LOGS").unwrap());
            assert!(run_directories(&logs).is_empty());
            return;
        }
        fixture(directory);
        return;
    }
    let mut modes = vec!["close", "quit", "restart", "readonly"];
    if tauri::is_dev() {
        modes.extend(["dev-restart", "dev-readonly-restart"]);
    }
    for mode in modes {
        let directory = tempfile::tempdir().unwrap();
        let logs = tempfile::tempdir().unwrap();
        let dev_restart = mode.starts_with("dev-");
        let read_only = mode.contains("readonly");
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .env("XAGA_SHUTDOWN_FIXTURE", directory.path())
            .env("XAGA_SHUTDOWN_MODE", mode)
            .env("XAGA_SHUTDOWN_LOGS", logs.path())
            .env_remove("XAGA_DEV_RESTART_CODE");
        if dev_restart {
            command.env("XAGA_DEV_RESTART_CODE", "75");
        }
        let mut child = command.spawn().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(40);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert_eq!(
                    status.code(),
                    Some(if dev_restart { 75 } else { 0 }),
                    "{mode}"
                );
                break;
            }
            if std::time::Instant::now() > deadline {
                child.kill().ok();
                panic!("{mode}: timed out");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(
            run_directories(logs.path()).is_empty(),
            "{mode}: a normal shutdown must delete its log"
        );
        if read_only {
            assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
        } else {
            assert!(
                std::fs::read_to_string(xaga_core::library::entry_path(
                    directory.path(),
                    "abcdef123456"
                ))
                .unwrap()
                .contains("pending edit")
            );
            while mode == "restart" && !directory.path().join("successor").exists() {
                assert!(std::time::Instant::now() < deadline, "successor failed");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert!(xaga_core::library::acquire_lock(directory.path()).is_some());
        }
        if dev_restart {
            assert!(!directory.path().join("successor").exists());
        }
        println!("PASS: {mode}");
    }
}

fn run_directories(logs: &std::path::Path) -> Vec<PathBuf> {
    std::fs::read_dir(logs)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect()
}

fn fixture(directory: PathBuf) {
    let mode = std::env::var("XAGA_SHUTDOWN_MODE").unwrap();
    let state = app_state::test_state(directory.clone());
    let read_only = mode.contains("readonly");
    let retained_command_handle = if read_only {
        None
    } else {
        state.library.write().unwrap().writer =
            Some(xaga_core::library_writer::LibraryWriter::start(
                directory.clone(),
                xaga_core::library::acquire_lock(&directory).unwrap(),
            ));
        Some(commands::require_writer(&state).unwrap())
    };
    tauri::Builder::default()
        .manage(state)
        .setup(move |app| {
            let logs = PathBuf::from(std::env::var("XAGA_SHUTDOWN_LOGS")?);
            let run = run_log::RunLog::start(&logs)?;
            std::fs::write(run.directory().join("Xaga.log"), "line")?;
            run_log::manage(app, run);
            let window = WebviewWindowBuilder::new(
                app,
                "main",
                WebviewUrl::External("about:blank".parse()?),
            )
            .build()?;
            let state = app.state::<AppState>();
            let (release, pending) = tokio::sync::oneshot::channel();
            if !read_only {
                let writer = commands::require_writer(&state).unwrap();
                *state.embedding_initialization.lock().unwrap() =
                    Some(tauri::async_runtime::spawn(async move {
                        pending.await.unwrap();
                        writer
                            .save_article(
                                xaga_core::library_writer::Tier::Interactive,
                                "abcdef123456".into(),
                                "https://example.org/test".into(),
                                "Fixture".into(),
                                None,
                                None,
                                None,
                                None,
                                "pending edit".into(),
                                Default::default(),
                            )
                            .await
                            .unwrap();
                    }));
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                if mode == "restart" {
                    std::fs::write(directory.join("predecessor"), "restarting").unwrap();
                }
                if mode.ends_with("restart") {
                    begin_shutdown(&handle, true, false);
                } else if mode == "quit" {
                    handle.exit(0);
                } else {
                    window.close().unwrap();
                }
                if !read_only {
                    // Repeat native close and Quit while initialization holds the lock.
                    while !handle
                        .state::<AppState>()
                        .shutdown_started
                        .load(std::sync::atomic::Ordering::SeqCst)
                    {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    window.close().unwrap();
                    handle.exit(0);
                    assert!(xaga_core::library::acquire_lock(&directory).is_none());
                    release.send(()).unwrap();
                }
            });
            Ok(())
        })
        .build(app_context())
        .unwrap()
        .run(handle_run_event);
    // Keep a command handle alive even after startup finishes and shutdown drains the writer.
    drop(retained_command_handle);
}
