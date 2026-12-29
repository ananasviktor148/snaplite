use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchMode {
    InteractiveHub,
    TrayDaemon,
    CaptureRegion,
    CaptureFullscreen,
    CaptureWindow,
    OpenSettings,
}

#[cfg(windows)]
mod pin_window;
#[cfg(windows)]
mod settings_ui;
#[cfg(windows)]
mod windows;

pub fn run_app(
    mode: LaunchMode,
    config_path: Option<PathBuf>,
    portable: bool,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows::run(mode, config_path, portable)
    }
    #[cfg(not(windows))]
    {
        let _ = (mode, config_path, portable);
        Err("SnapLite GUI capture requires Windows (use --write-default-config on Linux)".to_string())
    }
}
