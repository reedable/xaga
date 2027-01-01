/// The development launcher supplies the status that asks it to restart Tauri.
pub(crate) fn dev_restart_exit_code() -> Option<i32> {
    if !tauri::is_dev() {
        return None;
    }
    std::env::var("XAGA_DEV_RESTART_CODE")
        .ok()?
        .parse::<std::num::NonZeroU8>()
        .ok()
        .map(|code| i32::from(code.get()))
}

/// Starts another process of this app.
pub(crate) fn spawn_successor() -> std::io::Result<()> {
    std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).spawn())
        .map(|_| ())
}

/// Reopens the saved library after the old library has shut down.
pub(crate) fn restart_process() {
    if let Some(code) = dev_restart_exit_code() {
        // Let Tauri finish cleaning up the old Vite process before relaunching.
        std::process::exit(code);
    }
    let _ = spawn_successor();
    std::process::exit(0);
}
