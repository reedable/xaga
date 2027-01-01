//! Runs production close/Quit coordination in child processes with isolated libraries.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");
use xaga_core::library::LibraryLocation;
#[path = "support/app_state.rs"]
mod app_state;

fn main() {
    if let Ok(directory) = std::env::var("XAGA_SHUTDOWN_FIXTURE") {
        let directory = PathBuf::from(directory);
        if directory.join("predecessor").exists() {
            let lock = xaga_core::library::acquire_lock(&LibraryLocation::local(&directory))
                .expect("successor write mode");
            assert!(
                std::fs::read_to_string(xaga_core::library::entry_path(&directory, "abcdef123456"))
                    .unwrap()
                    .contains("pending edit"),
                "successor did not see the pending edit"
            );
            drop(lock);
            // The predecessor deleted its log before starting this process.
            let logs = PathBuf::from(std::env::var("XAGA_SHUTDOWN_LOGS").unwrap());
            assert!(
                run_directories(&logs).is_empty(),
                "successor found the predecessor's log"
            );
            // The parent takes this file to mean that every check above passed.
            std::fs::write(directory.join("successor"), "passed").unwrap();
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
        let mut child = command
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let processes = ProcessTree::watch(child.stderr.take().unwrap());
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
        if !processes.finished_by(deadline) {
            // The process that is still running may use these folders.
            let _ = (directory.keep(), logs.keep());
            panic!("{mode}: the restarted process did not finish");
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
            if mode == "restart" {
                assert!(
                    directory.path().join("successor").exists(),
                    "{mode}: the restarted process failed a check, which it reports above"
                );
            }
            assert!(
                xaga_core::library::acquire_lock(&LibraryLocation::local(directory.path()))
                    .is_some(),
                "{mode}: the library lock is still held"
            );
        }
        if dev_restart {
            assert!(!directory.path().join("successor").exists());
        }
        println!("PASS: {mode}");
    }
}

/// A child process and the process that it starts when it restarts.
///
/// The parent cannot wait for the restarted process, which is not its child. Both write
/// to the same stderr pipe, which closes when the last of them has ended.
struct ProcessTree(std::sync::mpsc::Receiver<()>);

impl ProcessTree {
    /// Copies the output of the processes to this process until they have all ended.
    fn watch(mut stderr: std::process::ChildStderr) -> Self {
        let (ended, all_ended) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            std::io::copy(&mut stderr, &mut std::io::stderr()).unwrap();
            ended.send(()).ok();
        });
        Self(all_ended)
    }

    fn finished_by(&self, deadline: std::time::Instant) -> bool {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        self.0.recv_timeout(remaining).is_ok()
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
                LibraryLocation::local(directory.clone()),
                xaga_core::library::acquire_lock(&LibraryLocation::local(&directory)).unwrap(),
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
                    assert!(
                        xaga_core::library::acquire_lock(&LibraryLocation::local(&directory))
                            .is_none()
                    );
                    release.send(()).unwrap();
                }
            });
            Ok(())
        })
        .build(app_context())
        .unwrap()
        .run(desktop::handle_run_event);
    // Keep a command handle alive even after startup finishes and shutdown drains the writer.
    drop(retained_command_handle);
}
