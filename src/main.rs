#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod annotation;
mod canvas;
mod color;
mod config;
mod editor;
mod export;
mod geometry;
mod platform;
mod settings_model;

use config::AppConfig;
use platform::{run_app, LaunchMode};
use std::path::PathBuf;

fn main() {
    if let Err(err) = try_main() {
        eprintln!("SnapLite error: {err}");
        #[cfg(windows)]
        show_error_box(&err);
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn show_error_box(msg: &str) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
    let title: Vec<u16> = OsStr::new("SnapLite Error")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let body: Vec<u16> = OsStr::new(msg)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            body.as_ptr(),
            title.as_ptr(),
            MB_ICONERROR,
        );
    }
}

fn try_main() -> Result<(), String> {
    let mut mode = LaunchMode::InteractiveHub;
    let mut custom_config: Option<PathBuf> = None;
    let mut portable = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--tray" | "--background" => mode = LaunchMode::TrayDaemon,
            "-c" | "--capture" => mode = LaunchMode::CaptureRegion,
            "-f" | "--fullscreen" => mode = LaunchMode::CaptureFullscreen,
            "-w" | "--window" => mode = LaunchMode::CaptureWindow,
            "-s" | "--settings" => mode = LaunchMode::OpenSettings,
            "--portable" => portable = true,
            "--config" => {
                let path = args
                    .next()
                    .ok_or_else(|| "--config requires a file path".to_string())?;
                custom_config = Some(PathBuf::from(path));
            }
            "--write-default-config" => {
                let path = args
                    .next()
                    .ok_or_else(|| "--write-default-config requires a file path".to_string())?;
                let cfg = AppConfig::default();
                cfg.save_to_path(std::path::Path::new(&path))?;
                println!("Wrote default config to {path}");
                return Ok(());
            }
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            other => {
                return Err(format!("unknown argument '{other}' (use --help)"));
            }
        }
    }

    run_app(mode, custom_config, portable)
}

fn print_help() {
    println!(
        "SnapLite v0.1.0 — Lightweight & Customizable Screenshot Utility for Windows

USAGE:
    snaplite.exe [OPTIONS]

OPTIONS:
    (no args)                        Open SnapLite Control Hub & start tray daemon
        --tray, --background         Start quietly in the system tray
    -c, --capture                    Start region capture immediately
    -f, --fullscreen                 Capture full virtual desktop (copy + quick save)
    -w, --window                     Capture active foreground window (copy + quick save)
    -s, --settings                   Open Settings & Customization window
        --portable                   Store config.json & Captures/ next to snaplite.exe
        --config <PATH>              Use a specific config.json path
        --write-default-config <PATH> Write default config.json and exit
    -h, --help                       Print help information"
    );
}
