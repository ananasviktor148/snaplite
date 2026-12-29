use crate::canvas::{Canvas, FontRenderer};
use crate::config::{AppConfig, ThemePreset};
use crate::geometry::Point;
use crate::platform::windows::{
    open_path_in_shell, pick_color_dialog, to_wide, DibBackbuffer, WM_APP_CONFIG_UPDATED,
    WM_APP_NOTIFY_HIDDEN_TO_TRAY, WM_APP_PIN_CLIPBOARD, WM_APP_QUIT_DAEMON,
    WM_APP_TRIGGER_CAPTURE, WM_APP_TRIGGER_FULLSCREEN, WM_APP_TRIGGER_WINDOW,
};
use crate::settings_model::{SettingsCommand, SettingsDialogState};
use std::cell::RefCell;
use std::path::PathBuf;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, BitBlt, EndPaint, InvalidateRect, PAINTSTRUCT, SRCCOPY};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::Sleep;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics,
    GetWindowLongPtrW, LoadCursorW, PostMessageW, RegisterClassExW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, HICON, IDC_ARROW, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOZORDER, SW_HIDE, SW_SHOW, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_SETICON, WM_SYSKEYDOWN, WNDCLASSEXW,
    WS_CAPTION, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

const SETTINGS_CLASS: &str = "SnapLiteSettingsClass";

struct SettingsWinState {
    model: SettingsDialogState,
    canvas: Canvas,
    backbuffer: DibBackbuffer,
    font: FontRenderer,
    daemon_hwnd: HWND,
    config_path: PathBuf,
    portable: bool,
    dpi_scale: f32,
}

thread_local! {
    static SETTINGS_HWND: RefCell<HWND> = const { RefCell::new(null_mut()) };
    static SETTINGS_CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
}

pub fn open_settings_window(
    daemon_hwnd: HWND,
    app_icon: HICON,
    config: &AppConfig,
    config_path: PathBuf,
    portable: bool,
) {
    unsafe {
        let existing = SETTINGS_HWND.with(|c| *c.borrow());
        if !existing.is_null() {
            let ptr = GetWindowLongPtrW(existing, GWLP_USERDATA) as *mut SettingsWinState;
            if !ptr.is_null() {
                (*ptr).model.set_config(config.clone());
                redraw_settings(&mut *ptr, existing);
            }
            ShowWindow(existing, SW_SHOW);
            SetForegroundWindow(existing);
            return;
        }

        register_settings_class();
        let class_w = to_wide(SETTINGS_CLASS);
        let title_w = to_wide("SnapLite — Control Hub & Settings");
        let hinst = GetModuleHandleW(null_mut());
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;

        let hwnd = CreateWindowExW(
            0,
            class_w.as_ptr(),
            title_w.as_ptr(),
            style,
            160,
            120,
            SettingsDialogState::LOGICAL_W,
            SettingsDialogState::LOGICAL_H,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }

        if !app_icon.is_null() {
            windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                hwnd,
                WM_SETICON,
                0,
                app_icon as isize,
            );
            windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                hwnd,
                WM_SETICON,
                1,
                app_icon as isize,
            );
        }

        // Modern Windows 11 dark titlebar, caption color matching our header, and rounded corners
        let dark_mode: u32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark_mode as *const u32 as *const core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let corner_pref: u32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner_pref as *const u32 as *const core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let caption_color: u32 = crate::color::Color::rgb(17, 21, 31).to_colorref();
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            &caption_color as *const u32 as *const core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );

        let dpi = GetDpiForWindow(hwnd).max(96);
        let scale = dpi as f32 / 96.0;
        let phys_w = (SettingsDialogState::LOGICAL_W as f32 * scale).round() as i32;
        let phys_h = (SettingsDialogState::LOGICAL_H as f32 * scale).round() as i32;

        let mut wr = windows_sys::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: phys_w,
            bottom: phys_h,
        };
        AdjustWindowRectEx(&mut wr, style, 0, 0);
        let win_w = wr.right - wr.left;
        let win_h = wr.bottom - wr.top;
        let screen_w = GetSystemMetrics(SM_CXSCREEN).max(win_w);
        let screen_h = GetSystemMetrics(SM_CYSCREEN).max(win_h);
        let pos_x = ((screen_w - win_w) / 2).max(0);
        let pos_y = ((screen_h - win_h) / 2).max(0);
        SetWindowPos(
            hwnd,
            null_mut(),
            pos_x,
            pos_y,
            win_w,
            win_h,
            SWP_NOZORDER,
        );

        let model = SettingsDialogState::new(config.clone());
        let canvas = Canvas::new(phys_w.max(1) as u32, phys_h.max(1) as u32);
        let backbuffer = DibBackbuffer::new(phys_w.max(1), phys_h.max(1))
            .expect("settings DIBSection");
        let font = FontRenderer::load(config.workflow.font_path.as_deref());

        let mut st = Box::new(SettingsWinState {
            model,
            canvas,
            backbuffer,
            font,
            daemon_hwnd,
            config_path,
            portable,
            dpi_scale: scale,
        });
        st.model
            .render_scaled(&mut st.canvas, &st.font, st.portable, st.dpi_scale);
        st.backbuffer.copy_from_canvas(&st.canvas);

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);
        SETTINGS_HWND.with(|c| *c.borrow_mut() = hwnd);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        InvalidateRect(hwnd, null_mut(), 0);
    }
}

unsafe fn register_settings_class() {
    SETTINGS_CLASS_REGISTERED.with(|reg| {
        if *reg.borrow() {
            return;
        }
        let class_w = to_wide(SETTINGS_CLASS);
        let hinst = GetModuleHandleW(null_mut());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(settings_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null_mut(),
            lpszClassName: class_w.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
        *reg.borrow_mut() = true;
    });
}

use windows_sys::Win32::Graphics::Gdi::StretchBlt;
use windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA;

unsafe fn redraw_settings(st: &mut SettingsWinState, hwnd: HWND) {
    st.model
        .render_scaled(&mut st.canvas, &st.font, st.portable, st.dpi_scale);
    st.backbuffer.copy_from_canvas(&st.canvas);
    InvalidateRect(hwnd, null_mut(), 0);
}

unsafe fn logical_pt(lparam: LPARAM, dpi_scale: f32) -> Point {
    let px = (lparam as i32 as i16) as i32;
    let py = ((lparam as u32 >> 16) as i16) as i32;
    Point::new(
        (px as f32 / dpi_scale).round() as i32,
        (py as f32 / dpi_scale).round() as i32,
    )
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsWinState;

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !ptr.is_null() {
                let st = &*ptr;
                let mut rc = windows_sys::Win32::Foundation::RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
                let cw = (rc.right - rc.left).max(1);
                let ch = (rc.bottom - rc.top).max(1);
                if cw == st.backbuffer.width && ch == st.backbuffer.height {
                    BitBlt(
                        hdc,
                        0,
                        0,
                        cw,
                        ch,
                        st.backbuffer.mem_dc,
                        0,
                        0,
                        SRCCOPY,
                    );
                } else {
                    windows_sys::Win32::Graphics::Gdi::SetStretchBltMode(
                        hdc,
                        windows_sys::Win32::Graphics::Gdi::HALFTONE as i32,
                    );
                    StretchBlt(
                        hdc,
                        0,
                        0,
                        cw,
                        ch,
                        st.backbuffer.mem_dc,
                        0,
                        0,
                        st.backbuffer.width,
                        st.backbuffer.height,
                        SRCCOPY,
                    );
                }
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                let pt = logical_pt(lparam, st.dpi_scale);
                if st.model.on_mouse_move(pt) == SettingsCommand::Redraw {
                    redraw_settings(st, hwnd);
                }
            }
            0
        }
        0x02E0 /* WM_DPICHANGED */ => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                let new_dpi = (wparam & 0xFFFF).max(96) as f32;
                let scale = new_dpi / 96.0;
                st.dpi_scale = scale;
                let phys_w = (SettingsDialogState::LOGICAL_W as f32 * scale).round() as i32;
                let phys_h = (SettingsDialogState::LOGICAL_H as f32 * scale).round() as i32;
                if phys_w > 0 && phys_h > 0 {
                    st.canvas = Canvas::new(phys_w as u32, phys_h as u32);
                    if let Ok(bb) = DibBackbuffer::new(phys_w, phys_h) {
                        st.backbuffer = bb;
                    }
                    let suggested = &*(lparam as *const windows_sys::Win32::Foundation::RECT);
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        suggested.left,
                        suggested.top,
                        suggested.right - suggested.left,
                        suggested.bottom - suggested.top,
                        SWP_NOZORDER,
                    );
                    redraw_settings(st, hwnd);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                let pt = logical_pt(lparam, st.dpi_scale);
                SetCapture(hwnd);
                let cmd = st.model.on_mouse_down(pt);
                handle_settings_cmd(cmd, st, hwnd);
            }
            0
        }
        WM_LBUTTONUP => {
            if !ptr.is_null() {
                ReleaseCapture();
                let st = &mut *ptr;
                if st.model.on_mouse_up() == SettingsCommand::Redraw {
                    redraw_settings(st, hwnd);
                }
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                if st.model.recording_hotkey.is_some() {
                    let ctrl = (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
                    let alt = (GetKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
                    let shift = (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
                    let win = ((GetKeyState(VK_LWIN as i32) | GetKeyState(VK_RWIN as i32)) as u16
                        & 0x8000)
                        != 0;
                    let vk = wparam as u32;
                    let cmd = st.model.on_hotkey_recorded(ctrl, alt, shift, win, vk);
                    handle_settings_cmd(cmd, st, hwnd);
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            if !ptr.is_null() && !(*ptr).daemon_hwnd.is_null() {
                PostMessageW((*ptr).daemon_hwnd, WM_APP_NOTIFY_HIDDEN_TO_TRAY, 0, 0);
            }
            0
        }
        WM_NCDESTROY => {
            SETTINGS_HWND.with(|c| {
                if *c.borrow() == hwnd {
                    *c.borrow_mut() = null_mut();
                }
            });
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn handle_settings_cmd(cmd: SettingsCommand, st: &mut SettingsWinState, hwnd: HWND) {
    match cmd {
        SettingsCommand::None => {}
        SettingsCommand::Redraw => redraw_settings(st, hwnd),
        SettingsCommand::PickAccentColor => {
            if let Some(c) = pick_color_dialog(hwnd, st.model.draft.theme.accent_color) {
                st.model.draft.theme.accent_color = c;
                st.model.draft.theme_preset = ThemePreset::Custom;
                redraw_settings(st, hwnd);
            }
        }
        SettingsCommand::PickPaletteColor(idx) => {
            if let Some(&cur) = st.model.draft.tools.palette.get(idx) {
                if let Some(c) = pick_color_dialog(hwnd, cur) {
                    st.model.draft.tools.palette[idx] = c;
                    redraw_settings(st, hwnd);
                }
            }
        }
        SettingsCommand::OpenScreenshotsDir => {
            let dir = st.model.draft.resolve_save_dir(st.portable);
            let _ = std::fs::create_dir_all(&dir);
            open_path_in_shell(&dir);
        }
        SettingsCommand::OpenConfigFile => {
            if !st.config_path.exists() {
                let _ = st.model.draft.save_to_path(&st.config_path);
            }
            open_path_in_shell(&st.config_path);
        }
        SettingsCommand::ConfigSaved => {
            let clean = st.model.draft.clone().sanitized();
            if let Err(e) = clean.save_to_path(&st.config_path) {
                st.model.status_msg = format!("Save error: {e}");
            } else {
                st.model.draft = clean;
                if !st.daemon_hwnd.is_null() {
                    PostMessageW(st.daemon_hwnd, WM_APP_CONFIG_UPDATED, 0, 0);
                }
            }
            redraw_settings(st, hwnd);
        }
        SettingsCommand::StartRegionCapture => {
            ShowWindow(hwnd, SW_HIDE);
            Sleep(140);
            if !st.daemon_hwnd.is_null() {
                PostMessageW(st.daemon_hwnd, WM_APP_TRIGGER_CAPTURE, 0, 0);
            }
        }
        SettingsCommand::StartFullscreenCapture => {
            ShowWindow(hwnd, SW_HIDE);
            Sleep(140);
            if !st.daemon_hwnd.is_null() {
                PostMessageW(st.daemon_hwnd, WM_APP_TRIGGER_FULLSCREEN, 0, 0);
            }
        }
        SettingsCommand::StartWindowCapture => {
            ShowWindow(hwnd, SW_HIDE);
            Sleep(140);
            if !st.daemon_hwnd.is_null() {
                PostMessageW(st.daemon_hwnd, WM_APP_TRIGGER_WINDOW, 0, 0);
            }
        }
        SettingsCommand::StartPinClipboard => {
            if !st.daemon_hwnd.is_null() {
                PostMessageW(st.daemon_hwnd, WM_APP_PIN_CLIPBOARD, 0, 0);
            }
        }
        SettingsCommand::HideWindowToTray => {
            ShowWindow(hwnd, SW_HIDE);
            if !st.daemon_hwnd.is_null() {
                PostMessageW(st.daemon_hwnd, WM_APP_NOTIFY_HIDDEN_TO_TRAY, 0, 0);
            }
        }
        SettingsCommand::QuitApplication => {
            if !st.daemon_hwnd.is_null() {
                PostMessageW(st.daemon_hwnd, WM_APP_QUIT_DAEMON, 0, 0);
            }
            DestroyWindow(hwnd);
        }
    }
}
