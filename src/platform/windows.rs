use crate::annotation::ImageData;
use crate::canvas::{Canvas, FontRenderer};
use crate::color::Color;
use crate::config::{AppConfig, HotkeyBinding, ImageFormatKind, ThemePreset};
use crate::editor::{CaptureSession, CursorKind, EditorCommand, KeyModifiers, VirtualKey, WindowCandidate};
use crate::export::{
    build_clipboard_dib, canvas_to_image_data, decode_image_bytes, load_image_from_file,
    parse_clipboard_dib, quick_save_to_dir, render_cropped_output, save_canvas_to_file,
};
use crate::geometry::{Point, Rect};
use crate::platform::pin_window::spawn_pin_window;
use crate::platform::settings_ui::open_settings_window;
use crate::platform::LaunchMode;
use std::cell::RefCell;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{copy_nonoverlapping, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT,
    POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EndPaint,
    GdiFlush, GetDC, InvalidateRect, ReleaseDC, SelectObject, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
    CAPTUREBLT, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};
use windows_sys::Win32::System::Threading::{CreateMutexW, Sleep};
use windows_sys::Win32::UI::Controls::Dialogs::{
    ChooseColorW, GetOpenFileNameW, GetSaveFileNameW, CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT,
    CHOOSECOLORW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, RegisterHotKey, ReleaseCapture, SendInput, SetCapture,
    UnregisterHotKey, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_BACK,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT,
    VK_RWIN, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::Shell::{
    DragQueryFileW, ShellExecuteW, Shell_NotifyIconW, HDROP, NIF_ICON, NIF_INFO, NIF_MESSAGE,
    NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreateIconIndirect, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, EnumWindows,
    FindWindowExW, FindWindowW, GetCursorInfo, GetCursorPos, GetForegroundWindow, GetIconInfo,
    GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, IsIconic, IsWindowVisible, KillTimer, LoadCursorW, LoadIconW, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetCursor, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, SetWindowsHookExW, ShowWindow, TrackPopupMenu, TranslateMessage,
    UnhookWindowsHookEx, CURSORINFO, CURSOR_SHOWING, DI_NORMAL, GWLP_USERDATA, HHOOK, HICON,
    HWND_MESSAGE, ICONINFO, IDC_ARROW, IDC_CROSS, IDC_IBEAM, IDC_SIZEALL, IDC_SIZENESW, IDC_SIZENS,
    IDC_SIZENWSE, IDC_SIZEWE, IDI_APPLICATION, KBDLLHOOKSTRUCT, MF_CHECKED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SW_HIDE, SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    WH_KEYBOARD_LL, WM_APP, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const DAEMON_CLASS: &str = "SnapLiteDaemonV2Class";
const LEGACY_DAEMON_CLASS: &str = "SnapLiteDaemonClass";
const OVERLAY_CLASS: &str = "SnapLiteOverlayClass";
const MUTEX_NAME: &str = "Local\\SnapLite_SingleInstance_v2";

const WM_TRAY_ICON: u32 = WM_APP + 1;
pub const WM_APP_TRIGGER_CAPTURE: u32 = WM_APP + 10;
pub const WM_APP_OPEN_SETTINGS: u32 = WM_APP + 11;
pub const WM_APP_CONFIG_UPDATED: u32 = WM_APP + 12;
pub const WM_APP_TRIGGER_FULLSCREEN: u32 = WM_APP + 13;
pub const WM_APP_TRIGGER_WINDOW: u32 = WM_APP + 14;
pub const WM_APP_PIN_CLIPBOARD: u32 = WM_APP + 15;
pub const WM_APP_NOTIFY_HIDDEN_TO_TRAY: u32 = WM_APP + 16;
pub const WM_APP_QUIT_DAEMON: u32 = WM_APP + 17;

const HOTKEY_REGION: i32 = 1001;
const HOTKEY_REGION_ALT: i32 = 1002;
const HOTKEY_FULLSCREEN: i32 = 1003;
const HOTKEY_WINDOW: i32 = 1004;
const HOTKEY_PIN_CLIPBOARD: i32 = 1005;

const CF_DIB_FMT: u32 = 8;
const CF_UNICODETEXT_FMT: u32 = 13;
const CF_HDROP_FMT: u32 = 15;

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Top-down 32bpp DIBSection paired with a compatible memory DC for zero-flicker `BitBlt`.
pub struct DibBackbuffer {
    pub mem_dc: HDC,
    pub bitmap: HBITMAP,
    pub old_obj: HGDIOBJ,
    pub bits: *mut u8,
    pub width: i32,
    pub height: i32,
}

impl DibBackbuffer {
    pub fn new(width: i32, height: i32) -> Result<Self, String> {
        unsafe {
            let screen_dc = GetDC(null_mut());
            let mem_dc = CreateCompatibleDC(screen_dc);
            ReleaseDC(null_mut(), screen_dc);
            if mem_dc.is_null() {
                return Err("CreateCompatibleDC failed".to_string());
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [std::mem::zeroed()],
            };

            let mut bits_ptr: *mut core::ffi::c_void = null_mut();
            let bitmap = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, null_mut(), 0);
            if bitmap.is_null() || bits_ptr.is_null() {
                DeleteDC(mem_dc);
                return Err("CreateDIBSection failed".to_string());
            }
            let old_obj = SelectObject(mem_dc, bitmap);
            Ok(Self {
                mem_dc,
                bitmap,
                old_obj,
                bits: bits_ptr as *mut u8,
                width,
                height,
            })
        }
    }

    pub fn copy_from_canvas(&mut self, canvas: &Canvas) {
        let len = (self.width as usize) * (self.height as usize) * 4;
        let copy_len = len.min(canvas.pixels.len());
        unsafe {
            copy_nonoverlapping(canvas.pixels.as_ptr(), self.bits, copy_len);
        }
    }

    fn canvas(&mut self) -> Canvas<&mut [u8]> {
        let len = (self.width as usize) * (self.height as usize) * 4;
        // Finish queued blits before borrowing the bitmap for direct CPU drawing.
        let pixels = unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, len)
        };
        Canvas::with_pixels(self.width as u32, self.height as u32, pixels)
    }
}

impl Drop for DibBackbuffer {
    fn drop(&mut self) {
        unsafe {
            if !self.mem_dc.is_null() {
                if !self.old_obj.is_null() {
                    SelectObject(self.mem_dc, self.old_obj);
                }
                DeleteDC(self.mem_dc);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}

struct VirtualScreenCapture {
    virt_x: i32,
    virt_y: i32,
    width: u32,
    height: u32,
    bgra: Vec<u8>,
    windows: Vec<WindowCandidate>,
}

struct DaemonState {
    config: AppConfig,
    config_path: PathBuf,
    portable: bool,
    hwnd: HWND,
    tray_icon: HICON,
    overlay_hwnd: HWND,
    shot_counter: u32,
    taskbar_created_msg: u32,
    notified_hidden: bool,
}

struct OverlayState {
    daemon: *mut DaemonState,
    virt_x: i32,
    virt_y: i32,
    session: CaptureSession,
    backbuffer: DibBackbuffer,
    needs_redraw: bool,
    font: FontRenderer,
    current_cursor: CursorKind,
}

thread_local! {
    static OVERLAY_ACTIVE: RefCell<bool> = const { RefCell::new(false) };
}

pub fn run(
    mode: LaunchMode,
    custom_config: Option<PathBuf>,
    portable: bool,
) -> Result<(), String> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let config_path = AppConfig::resolve_config_path(custom_config.as_deref(), portable);
    let config = AppConfig::load_from_path(&config_path).unwrap_or_default();

    // Instant CLI modes don't need to compete for tray mutex if fullscreen/window
    if mode == LaunchMode::CaptureFullscreen {
        unsafe {
            let cap = capture_virtual_screen(config.workflow.capture_cursor, false)?;
            let canvas = Canvas::from_bgra(cap.width, cap.height, cap.bgra);
            let _ = copy_image_to_clipboard(&canvas);
            let _ = quick_save_to_dir(&canvas, &config, portable, 1);
        }
        return Ok(());
    }
    if mode == LaunchMode::CaptureWindow {
        unsafe {
            let fg = GetForegroundWindow();
            let cap = capture_virtual_screen(config.workflow.capture_cursor, false)?;
            let font = FontRenderer::load(config.workflow.font_path.as_deref());
            let rect = if !fg.is_null() {
                get_window_rect_rel(fg, cap.virt_x, cap.virt_y)
                    .unwrap_or(Rect::new(0, 0, cap.width as i32, cap.height as i32))
            } else {
                Rect::new(0, 0, cap.width as i32, cap.height as i32)
            };
            let cropped = render_cropped_output(&cap.bgra, cap.width, cap.height, rect, &[], &font);
            let _ = copy_image_to_clipboard(&cropped);
            let _ = quick_save_to_dir(&cropped, &config, portable, 1);
        }
        return Ok(());
    }

    // Single-instance check for daemon/interactive modes
    unsafe {
        // Clean up any leftover invisible v1 message-only daemon from earlier builds.
        let legacy_w = to_wide(LEGACY_DAEMON_CLASS);
        let legacy_hwnd = FindWindowExW(HWND_MESSAGE, null_mut(), legacy_w.as_ptr(), null_mut());
        if !legacy_hwnd.is_null() {
            PostMessageW(legacy_hwnd, WM_DESTROY, 0, 0);
            Sleep(80);
        }

        let mutex_w = to_wide(MUTEX_NAME);
        let mutex: HANDLE = CreateMutexW(null_mut(), 0, mutex_w.as_ptr());
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let class_w = to_wide(DAEMON_CLASS);
            let existing = FindWindowW(class_w.as_ptr(), null_mut());
            if !existing.is_null() {
                let msg = match mode {
                    LaunchMode::CaptureRegion => WM_APP_TRIGGER_CAPTURE,
                    _ => WM_APP_OPEN_SETTINGS,
                };
                PostMessageW(existing, msg, 0, 0);
            }
            CloseHandle(mutex);
            return Ok(());
        }

        register_window_classes()?;
        let class_w = to_wide(DAEMON_CLASS);
        let title_w = to_wide("SnapLite");
        let hinst = GetModuleHandleW(null_mut());
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class_w.as_ptr(),
            title_w.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        if hwnd.is_null() {
            return Err("failed to create SnapLite daemon window".to_string());
        }

        let taskbar_created_msg = RegisterWindowMessageW(to_wide("TaskbarCreated").as_ptr());
        let tray_icon = build_tray_icon(config.theme.accent_color);
        let daemon = Box::new(DaemonState {
            config,
            config_path,
            portable,
            hwnd,
            tray_icon,
            overlay_hwnd: null_mut(),
            shot_counter: 1,
            taskbar_created_msg,
            notified_hidden: false,
        });
        let daemon_ptr = Box::into_raw(daemon);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, daemon_ptr as isize);

        add_tray_icon(&*daemon_ptr);
        let fallback_note = register_all_hotkeys(&*daemon_ptr);
        if let Some(note) = fallback_note {
            if (*daemon_ptr).config.workflow.show_notifications {
                show_tray_balloon(&*daemon_ptr, "SnapLite Ready", &note);
            }
        } else if mode == LaunchMode::TrayDaemon && (*daemon_ptr).config.workflow.show_notifications
        {
            let tip = format!(
                "Press {} or {} to capture. Right-click tray icon for Themes & Settings.",
                (*daemon_ptr).config.hotkeys.capture_region,
                (*daemon_ptr).config.hotkeys.capture_region_alt
            );
            show_tray_balloon(&*daemon_ptr, "SnapLite Running", &tip);
        }

        match mode {
            LaunchMode::CaptureRegion => {
                PostMessageW(hwnd, WM_APP_TRIGGER_CAPTURE, 0, 0);
            }
            LaunchMode::InteractiveHub | LaunchMode::OpenSettings => {
                PostMessageW(hwnd, WM_APP_OPEN_SETTINGS, 0, 0);
            }
            _ => {}
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        remove_tray_icon(&*daemon_ptr);
        unregister_all_hotkeys(hwnd);
        if !(*daemon_ptr).tray_icon.is_null() {
            DestroyIcon((*daemon_ptr).tray_icon);
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(daemon_ptr));
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
    }

    Ok(())
}

unsafe fn register_window_classes() -> Result<(), String> {
    let hinst = GetModuleHandleW(null_mut());

    let daemon_class = to_wide(DAEMON_CLASS);
    let wc_daemon = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(daemon_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: null_mut(),
        lpszMenuName: null_mut(),
        lpszClassName: daemon_class.as_ptr(),
        hIconSm: null_mut(),
    };
    RegisterClassExW(&wc_daemon);

    let overlay_class = to_wide(OVERLAY_CLASS);
    let wc_overlay = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(overlay_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_CROSS),
        hbrBackground: null_mut(),
        lpszMenuName: null_mut(),
        lpszClassName: overlay_class.as_ptr(),
        hIconSm: null_mut(),
    };
    RegisterClassExW(&wc_overlay);
    Ok(())
}

unsafe extern "system" fn daemon_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DaemonState;

    match msg {
        WM_HOTKEY => {
            if !ptr.is_null() {
                let d = &mut *ptr;
                match wparam as i32 {
                    HOTKEY_REGION | HOTKEY_REGION_ALT => start_region_capture(d),
                    HOTKEY_FULLSCREEN => capture_fullscreen_action(d),
                    HOTKEY_WINDOW => capture_active_window_action(d),
                    HOTKEY_PIN_CLIPBOARD => pin_from_clipboard_action(d),
                    _ => {}
                }
            }
            0
        }
        WM_APP_TRIGGER_CAPTURE => {
            if !ptr.is_null() {
                start_region_capture(&mut *ptr);
            }
            0
        }
        WM_APP_OPEN_SETTINGS => {
            if !ptr.is_null() {
                let d = &*ptr;
                open_settings_window(
                    d.hwnd,
                    d.tray_icon,
                    &d.config,
                    d.config_path.clone(),
                    d.portable,
                );
            }
            0
        }
        WM_APP_CONFIG_UPDATED => {
            if !ptr.is_null() {
                let d = &mut *ptr;
                reload_config_and_apply(d);
            }
            0
        }
        WM_APP_TRIGGER_FULLSCREEN => {
            if !ptr.is_null() {
                capture_fullscreen_action(&mut *ptr);
            }
            0
        }
        WM_APP_TRIGGER_WINDOW => {
            if !ptr.is_null() {
                capture_active_window_action(&mut *ptr);
            }
            0
        }
        WM_APP_PIN_CLIPBOARD => {
            if !ptr.is_null() {
                pin_from_clipboard_action(&*ptr);
            }
            0
        }
        WM_APP_NOTIFY_HIDDEN_TO_TRAY => {
            if !ptr.is_null() {
                let d = &mut *ptr;
                if !d.notified_hidden && d.config.workflow.show_notifications {
                    d.notified_hidden = true;
                    show_tray_balloon(
                        d,
                        "SnapLite is running in the tray",
                        &format!(
                            "Press {} or {} anytime to capture.",
                            d.config.hotkeys.capture_region, d.config.hotkeys.capture_region_alt
                        ),
                    );
                }
            }
            0
        }
        WM_APP_QUIT_DAEMON => {
            DestroyWindow(hwnd);
            0
        }
        WM_TRAY_ICON => {
            let mouse_msg = (lparam & 0xFFFF) as u32;
            if !ptr.is_null() {
                let d = &mut *ptr;
                if mouse_msg == WM_LBUTTONUP || mouse_msg == WM_LBUTTONDBLCLK {
                    start_region_capture(d);
                } else if mouse_msg == WM_RBUTTONUP {
                    show_tray_menu(d);
                }
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => {
            if !ptr.is_null() && (*ptr).taskbar_created_msg != 0 && msg == (*ptr).taskbar_created_msg
            {
                add_tray_icon(&*ptr);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe fn reload_config_and_apply(d: &mut DaemonState) {
    if let Ok(cfg) = AppConfig::load_from_path(&d.config_path) {
        d.config = cfg;
    }
    let _ = apply_autostart_registry(d.config.workflow.start_with_windows);
    unregister_all_hotkeys(d.hwnd);
    let _ = register_all_hotkeys(d);

    let new_icon = build_tray_icon(d.config.theme.accent_color);
    if !new_icon.is_null() {
        let old = d.tray_icon;
        d.tray_icon = new_icon;
        update_tray_icon(d);
        if !old.is_null() {
            DestroyIcon(old);
        }
    }

    if !d.overlay_hwnd.is_null() {
        let ov_ptr = GetWindowLongPtrW(d.overlay_hwnd, GWLP_USERDATA) as *mut OverlayState;
        if !ov_ptr.is_null() {
            let ov = &mut *ov_ptr;
            ov.font = FontRenderer::load(d.config.workflow.font_path.as_deref());
            ov.session.refresh_theme(&d.config);
            redraw_overlay(ov, d.overlay_hwnd);
        }
    }
}

#[derive(Default)]
struct KeyboardHookState {
    daemon_hwnd: HWND,
    hook: HHOOK,
    fallbacks: Vec<(i32, HotkeyBinding)>,
    last_swallowed_vk: Option<u32>,
}

thread_local! {
    static HOOK_STATE: RefCell<KeyboardHookState> = RefCell::new(KeyboardHookState::default());
}

unsafe fn uninstall_keyboard_hook() {
    HOOK_STATE.with(|cell| {
        let mut st = cell.borrow_mut();
        if !st.hook.is_null() {
            UnhookWindowsHookEx(st.hook);
            st.hook = null_mut();
        }
        st.fallbacks.clear();
        st.last_swallowed_vk = None;
        st.daemon_hwnd = null_mut();
    });
}

unsafe extern "system" fn low_level_keyboard_proc(
    ncode: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if ncode < 0 || lparam == 0 {
        return CallNextHookEx(null_mut(), ncode, wparam, lparam);
    }
    let kb = *(lparam as *const KBDLLHOOKSTRUCT);
    // Ignore injected events (including our own dummy key-up).
    if (kb.flags & 0x10) != 0 {
        return CallNextHookEx(null_mut(), ncode, wparam, lparam);
    }

    let msg = wparam as u32;
    if msg == WM_KEYUP || msg == WM_SYSKEYUP {
        HOOK_STATE.with(|cell| {
            let mut st = cell.borrow_mut();
            if st.last_swallowed_vk == Some(kb.vkCode) {
                st.last_swallowed_vk = None;
            }
        });
        return CallNextHookEx(null_mut(), ncode, wparam, lparam);
    }

    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
        let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
        let alt = (GetAsyncKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
        let shift = (GetAsyncKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
        let win = ((GetAsyncKeyState(VK_LWIN as i32) | GetAsyncKeyState(VK_RWIN as i32)) as u16
            & 0x8000)
            != 0;

        let matched = HOOK_STATE.with(|cell| {
            let mut st = cell.borrow_mut();
            let found = st
                .fallbacks
                .iter()
                .find(|(_, b)| {
                    b.vk == kb.vkCode
                        && b.ctrl == ctrl
                        && b.alt == alt
                        && b.shift == shift
                        && b.win == win
                })
                .copied();
            if let Some((id, b)) = found {
                let is_repeat = st.last_swallowed_vk == Some(kb.vkCode);
                if !is_repeat {
                    st.last_swallowed_vk = Some(kb.vkCode);
                    let app_msg = match id {
                        HOTKEY_REGION | HOTKEY_REGION_ALT => Some(WM_APP_TRIGGER_CAPTURE),
                        HOTKEY_FULLSCREEN => Some(WM_APP_TRIGGER_FULLSCREEN),
                        HOTKEY_WINDOW => Some(WM_APP_TRIGGER_WINDOW),
                        HOTKEY_PIN_CLIPBOARD => Some(WM_APP_PIN_CLIPBOARD),
                        _ => None,
                    };
                    if let Some(m) = app_msg {
                        if !st.daemon_hwnd.is_null() {
                            PostMessageW(st.daemon_hwnd, m, 0, 0);
                        }
                    }
                }
                Some(b.win)
            } else {
                None
            }
        });

        if let Some(uses_win) = matched {
            if uses_win {
                // Mask bare Win key-up so Windows Start Menu doesn't open.
                let dummy = INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: 0xFF,
                            wScan: 0,
                            dwFlags: KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                };
                SendInput(1, &dummy, std::mem::size_of::<INPUT>() as i32);
            }
            return 1;
        }
    }

    CallNextHookEx(null_mut(), ncode, wparam, lparam)
}

unsafe fn register_all_hotkeys(d: &DaemonState) -> Option<String> {
    uninstall_keyboard_hook();
    let mut fallbacks = Vec::new();
    let specs = [
        (HOTKEY_REGION, &d.config.hotkeys.capture_region),
        (HOTKEY_REGION_ALT, &d.config.hotkeys.capture_region_alt),
        (HOTKEY_FULLSCREEN, &d.config.hotkeys.capture_fullscreen),
        (HOTKEY_WINDOW, &d.config.hotkeys.capture_window),
        (HOTKEY_PIN_CLIPBOARD, &d.config.hotkeys.pin_clipboard),
    ];

    for (id, spec) in specs {
        if let Ok(b) = HotkeyBinding::parse(spec) {
            if RegisterHotKey(d.hwnd, id, b.win32_modifiers(true), b.vk) == 0 {
                fallbacks.push((id, b));
            }
        }
    }

    if !fallbacks.is_empty() {
        let hinst = GetModuleHandleW(null_mut());
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), hinst, 0);
        if hook.is_null() {
            return Some(format!(
                "{} is claimed by Windows and keyboard hook failed — use {} instead.",
                d.config.hotkeys.capture_region, d.config.hotkeys.capture_region_alt
            ));
        }
        HOOK_STATE.with(|cell| {
            let mut st = cell.borrow_mut();
            st.daemon_hwnd = d.hwnd;
            st.hook = hook;
            st.fallbacks = fallbacks;
            st.last_swallowed_vk = None;
        });
    }
    None
}

unsafe fn unregister_all_hotkeys(hwnd: HWND) {
    uninstall_keyboard_hook();
    for id in [
        HOTKEY_REGION,
        HOTKEY_REGION_ALT,
        HOTKEY_FULLSCREEN,
        HOTKEY_WINDOW,
        HOTKEY_PIN_CLIPBOARD,
    ] {
        UnregisterHotKey(hwnd, id);
    }
}

unsafe fn show_tray_menu(d: &mut DaemonState) {
    let menu = CreatePopupMenu();
    let themes_sub = CreatePopupMenu();
    if menu.is_null() || themes_sub.is_null() {
        return;
    }

    for (i, preset) in ThemePreset::PRESETS.iter().enumerate() {
        let mut flags = MF_STRING;
        if d.config.theme_preset == *preset {
            flags |= MF_CHECKED;
        }
        let w = to_wide(preset.name());
        AppendMenuW(themes_sub, flags, 100 + i, w.as_ptr());
    }

    let add = |id: usize, text: &str, flags: u32| {
        let w = to_wide(text);
        AppendMenuW(menu, flags, id, w.as_ptr());
    };

    add(1, &format!("Capture Region ({})", d.config.hotkeys.capture_region_alt), MF_STRING);
    add(2, &format!("Capture Fullscreen ({})", d.config.hotkeys.capture_fullscreen), MF_STRING);
    add(3, &format!("Capture Active Window ({})", d.config.hotkeys.capture_window), MF_STRING);
    add(4, &format!("Pin from Clipboard ({})", d.config.hotkeys.pin_clipboard), MF_STRING);
    AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
    let themes_label = to_wide("Theme Preset");
    AppendMenuW(menu, MF_POPUP, themes_sub as usize, themes_label.as_ptr());
    add(5, "Settings & Customization...", MF_STRING);
    add(6, "Open Screenshots Folder", MF_STRING);
    add(7, "Reload config.json", MF_STRING);
    add(
        8,
        "Start with Windows",
        MF_STRING | if d.config.workflow.start_with_windows { MF_CHECKED } else { 0 },
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
    add(9, "Exit SnapLite", MF_STRING);

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(d.hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_LEFTALIGN | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        d.hwnd,
        null_mut(),
    );
    DestroyMenu(menu);

    match cmd {
        1 => start_region_capture(d),
        2 => capture_fullscreen_action(d),
        3 => capture_active_window_action(d),
        4 => pin_from_clipboard_action(d),
        5 => open_settings_window(
            d.hwnd,
            d.tray_icon,
            &d.config,
            d.config_path.clone(),
            d.portable,
        ),
        6 => {
            let dir = d.config.resolve_save_dir(d.portable);
            let _ = std::fs::create_dir_all(&dir);
            open_path_in_shell(&dir);
        }
        7 => {
            reload_config_and_apply(d);
            if d.config.workflow.show_notifications {
                show_tray_balloon(d, "SnapLite", "Reloaded config.json");
            }
        }
        8 => {
            d.config.workflow.start_with_windows = !d.config.workflow.start_with_windows;
            let _ = apply_autostart_registry(d.config.workflow.start_with_windows);
            let _ = d.config.save_to_path(&d.config_path);
        }
        9 => {
            DestroyWindow(d.hwnd);
        }
        100..=104 => {
            let idx = (cmd - 100) as usize;
            if let Some(&preset) = ThemePreset::PRESETS.get(idx) {
                d.config.apply_preset(preset);
                let _ = d.config.save_to_path(&d.config_path);
                reload_config_and_apply(d);
            }
        }
        _ => {}
    }
}

unsafe fn start_region_capture(d: &mut DaemonState) {
    if OVERLAY_ACTIVE.with(|b| *b.borrow()) {
        return;
    }
    let Ok(cap) = capture_virtual_screen(d.config.workflow.capture_cursor, true) else {
        return;
    };

    let font = FontRenderer::load(d.config.workflow.font_path.as_deref());
    let mut session = CaptureSession::new(
        cap.width,
        cap.height,
        cap.bgra,
        cap.windows,
        &d.config,
        None,
    );
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    let local_p = Point::new(pt.x - cap.virt_x, pt.y - cap.virt_y);
    session.cursor_pos = local_p;
    session.update_hover_window(local_p, &d.config);

    let Ok(backbuffer) = DibBackbuffer::new(cap.width as i32, cap.height as i32) else {
        return;
    };

    let class_w = to_wide(OVERLAY_CLASS);
    let title_w = to_wide("SnapLite Capture");
    let hinst = GetModuleHandleW(null_mut());
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        class_w.as_ptr(),
        title_w.as_ptr(),
        WS_POPUP,
        cap.virt_x,
        cap.virt_y,
        cap.width as i32,
        cap.height as i32,
        null_mut(),
        null_mut(),
        hinst,
        null_mut(),
    );
    if hwnd.is_null() {
        return;
    }

    let ov = Box::new(OverlayState {
        daemon: d as *mut DaemonState,
        virt_x: cap.virt_x,
        virt_y: cap.virt_y,
        session,
        backbuffer,
        needs_redraw: true,
        font,
        current_cursor: CursorKind::Crosshair,
    });
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(ov) as isize);
    OVERLAY_ACTIVE.with(|b| *b.borrow_mut() = true);
    d.overlay_hwnd = hwnd;

    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    SetTimer(hwnd, 1, 50, None);
    InvalidateRect(hwnd, null_mut(), 0);
}

unsafe fn capture_fullscreen_action(d: &mut DaemonState) {
    if let Ok(cap) = capture_virtual_screen(d.config.workflow.capture_cursor, false) {
        let canvas = Canvas::from_bgra(cap.width, cap.height, cap.bgra);
        let _ = copy_image_to_clipboard(&canvas);
        if let Ok(path) = quick_save_to_dir(&canvas, &d.config, d.portable, d.shot_counter) {
            d.shot_counter += 1;
            if d.config.workflow.show_notifications {
                show_tray_balloon(d, "Fullscreen Captured", &format!("Copied & saved to {}", path.display()));
            }
        }
    }
}

unsafe fn capture_active_window_action(d: &mut DaemonState) {
    let fg = GetForegroundWindow();
    if let Ok(cap) = capture_virtual_screen(d.config.workflow.capture_cursor, false) {
        let font = FontRenderer::load(d.config.workflow.font_path.as_deref());
        let rect = if !fg.is_null() {
            get_window_rect_rel(fg, cap.virt_x, cap.virt_y)
                .unwrap_or(Rect::new(0, 0, cap.width as i32, cap.height as i32))
        } else {
            Rect::new(0, 0, cap.width as i32, cap.height as i32)
        };
        let cropped = render_cropped_output(&cap.bgra, cap.width, cap.height, rect, &[], &font);
        let _ = copy_image_to_clipboard(&cropped);
        if let Ok(path) = quick_save_to_dir(&cropped, &d.config, d.portable, d.shot_counter) {
            d.shot_counter += 1;
            if d.config.workflow.show_notifications {
                show_tray_balloon(d, "Window Captured", &format!("Copied & saved to {}", path.display()));
            }
        }
    }
}

unsafe fn pin_from_clipboard_action(d: &DaemonState) {
    match read_image_from_clipboard() {
        Ok(img) => {
            let mut pt = POINT { x: 100, y: 100 };
            GetCursorPos(&mut pt);
            spawn_pin_window(img, pt.x, pt.y, &d.config);
        }
        Err(e) => {
            if d.config.workflow.show_notifications {
                show_tray_balloon(d, "Pin Clipboard", &format!("No image on clipboard ({e})"));
            }
        }
    }
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;

    match msg {
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            if !ptr.is_null() {
                apply_win32_cursor((*ptr).current_cursor);
            }
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !ptr.is_null() {
                let ov = &mut *ptr;
                let area = ps.rcPaint;
                if area.left < area.right && area.top < area.bottom {
                    if ov.needs_redraw {
                        ov.needs_redraw = false;
                        ov.session.render_frame(
                            &mut ov.backbuffer.canvas(),
                            &ov.font,
                            &(*ov.daemon).config,
                        );
                    }
                    BitBlt(
                        hdc,
                        area.left,
                        area.top,
                        area.right - area.left,
                        area.bottom - area.top,
                        ov.backbuffer.mem_dc,
                        area.left,
                        area.top,
                        SRCCOPY,
                    );
                }
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_TIMER => {
            if !ptr.is_null() {
                let ov = &mut *ptr;
                if ov.session.tick_toast() {
                    redraw_overlay(ov, hwnd);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            if !ptr.is_null() {
                let ov = &mut *ptr;
                let p = signed_client_pt(lparam);
                let mods = current_modifiers();
                let d = &*ov.daemon;
                let cmd = ov.session.on_mouse_move(p, mods, &d.config);
                let next_cur = ov.session.cursor_for_idle(p, mods);
                if next_cur != ov.current_cursor {
                    ov.current_cursor = next_cur;
                    apply_win32_cursor(next_cur);
                }
                process_editor_cmd(cmd, ov, hwnd);
            }
            0
        }
        WM_LBUTTONDOWN => {
            if !ptr.is_null() {
                let ov = &mut *ptr;
                SetCapture(hwnd);
                let p = signed_client_pt(lparam);
                let mods = current_modifiers();
                let d = &*ov.daemon;
                let cmd = ov.session.on_mouse_down(p, mods, &d.config, &ov.font);
                process_editor_cmd(cmd, ov, hwnd);
            }
            0
        }
        WM_LBUTTONUP => {
            if !ptr.is_null() {
                ReleaseCapture();
                let ov = &mut *ptr;
                let p = signed_client_pt(lparam);
                let mods = current_modifiers();
                let d = &*ov.daemon;
                let cmd = ov.session.on_mouse_up(p, mods, &d.config);
                process_editor_cmd(cmd, ov, hwnd);
            }
            0
        }
        WM_RBUTTONUP => {
            if !ptr.is_null() {
                let ov = &mut *ptr;
                let d = &*ov.daemon;
                let cmd = ov.session.on_key_down(VirtualKey::Escape, current_modifiers(), &d.config);
                process_editor_cmd(cmd, ov, hwnd);
            }
            0
        }
        WM_MOUSEWHEEL => {
            if !ptr.is_null() {
                let ov = &mut *ptr;
                let delta = (((wparam >> 16) & 0xFFFF) as i16) as i32;
                let cmd = ov.session.on_mouse_wheel(delta);
                process_editor_cmd(cmd, ov, hwnd);
            }
            0
        }
        WM_KEYDOWN => {
            if !ptr.is_null() {
                let ov = &mut *ptr;
                let mods = current_modifiers();
                let d = &*ov.daemon;
                let vk = wparam as u16;
                let key = match vk {
                    x if x == VK_ESCAPE => Some(VirtualKey::Escape),
                    x if x == VK_RETURN => Some(VirtualKey::Enter),
                    x if x == VK_BACK => Some(VirtualKey::Backspace),
                    x if x == VK_DELETE => Some(VirtualKey::Delete),
                    x if x == VK_LEFT => Some(VirtualKey::Left),
                    x if x == VK_RIGHT => Some(VirtualKey::Right),
                    x if x == VK_UP => Some(VirtualKey::Up),
                    x if x == VK_DOWN => Some(VirtualKey::Down),
                    0x41..=0x5A | 0x30..=0x39 if mods.ctrl || ov.session.active_text.is_none() => {
                        Some(VirtualKey::Char((vk as u8) as char))
                    }
                    _ => None,
                };
                if let Some(k) = key {
                    let cmd = ov.session.on_key_down(k, mods, &d.config);
                    process_editor_cmd(cmd, ov, hwnd);
                }
            }
            0
        }
        WM_CHAR => {
            if !ptr.is_null() {
                let ov = &mut *ptr;
                if ov.session.active_text.is_some() {
                    if let Some(ch) = char::from_u32(wparam as u32) {
                        if !ch.is_control() {
                            let d = &*ov.daemon;
                            let cmd = ov.session.on_key_down(
                                VirtualKey::Char(ch),
                                current_modifiers(),
                                &d.config,
                            );
                            process_editor_cmd(cmd, ov, hwnd);
                        }
                    }
                }
            }
            0
        }
        WM_CLOSE => {
            KillTimer(hwnd, 1);
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            OVERLAY_ACTIVE.with(|b| *b.borrow_mut() = false);
            if !ptr.is_null() {
                let ov = Box::from_raw(ptr);
                if !ov.daemon.is_null() {
                    (*ov.daemon).overlay_hwnd = null_mut();
                }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(ov);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn redraw_overlay(ov: &mut OverlayState, hwnd: HWND) {
    // Let Windows coalesce input bursts into one paint of the latest editor state.
    if !ov.needs_redraw {
        ov.needs_redraw = true;
        InvalidateRect(hwnd, null_mut(), 0);
    }
}

unsafe fn process_editor_cmd(cmd: EditorCommand, ov: &mut OverlayState, hwnd: HWND) {
    match cmd {
        EditorCommand::None => {}
        EditorCommand::Redraw => redraw_overlay(ov, hwnd),
        EditorCommand::SetCursor(c) => {
            ov.current_cursor = c;
            apply_win32_cursor(c);
        }
        EditorCommand::CopyTextToClipboard(txt) => {
            let _ = copy_text_to_clipboard(&txt);
            redraw_overlay(ov, hwnd);
        }
        EditorCommand::PickCustomColor => {
            ReleaseCapture();
            if let Some(c) = pick_color_dialog(hwnd, ov.session.active_color) {
                ov.session.active_color = c;
                if let Some(t) = &mut ov.session.active_text {
                    t.color = c;
                }
                ov.session.set_toast(format!("Color {}", c.to_hex_rgb()));
            }
            SetForegroundWindow(hwnd);
            redraw_overlay(ov, hwnd);
        }
        EditorCommand::InsertImageFromFile => {
            ReleaseCapture();
            let d = &*ov.daemon;
            if let Some(path) = prompt_open_image_dialog(hwnd, &d.config) {
                match load_image_from_file(&path) {
                    Ok(img) => ov.session.insert_image(img, &d.config),
                    Err(e) => ov.session.set_toast(format!("Could not load image: {e}")),
                }
            }
            SetForegroundWindow(hwnd);
            redraw_overlay(ov, hwnd);
        }
        EditorCommand::PasteImageFromClipboard => {
            let d = &*ov.daemon;
            match read_image_data_from_clipboard() {
                Ok(img) => ov.session.insert_image(img, &d.config),
                Err(_) => ov.session.set_toast("No image found on clipboard"),
            }
            redraw_overlay(ov, hwnd);
        }
        EditorCommand::OpenSettings => {
            let d = &*ov.daemon;
            open_settings_window(
                d.hwnd,
                d.tray_icon,
                &d.config,
                d.config_path.clone(),
                d.portable,
            );
        }
        EditorCommand::Cancel => {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        EditorCommand::CopySelectionAndClose { also_quick_save } => {
            if let Some(sel) = ov.session.selection {
                let cropped = render_cropped_output(
                    &ov.session.raw_bgra,
                    ov.session.width,
                    ov.session.height,
                    sel,
                    &ov.session.history.items,
                    &ov.font,
                );
                let _ = copy_image_to_clipboard(&cropped);
                let d = &mut *ov.daemon;
                let mut info = format!("Copied {}x{} image to clipboard.", cropped.width, cropped.height);
                if also_quick_save {
                    if let Ok(path) = quick_save_to_dir(&cropped, &d.config, d.portable, d.shot_counter) {
                        d.shot_counter += 1;
                        info = format!("Copied & saved to {}", path.display());
                    }
                }
                ShowWindow(hwnd, SW_HIDE);
                if d.config.workflow.show_notifications {
                    show_tray_balloon(d, "SnapLite", &info);
                }
            }
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        EditorCommand::QuickSaveAndClose => {
            if let Some(sel) = ov.session.selection {
                let cropped = render_cropped_output(
                    &ov.session.raw_bgra,
                    ov.session.width,
                    ov.session.height,
                    sel,
                    &ov.session.history.items,
                    &ov.font,
                );
                let d = &mut *ov.daemon;
                ShowWindow(hwnd, SW_HIDE);
                if let Ok(path) = quick_save_to_dir(&cropped, &d.config, d.portable, d.shot_counter) {
                    d.shot_counter += 1;
                    if d.config.workflow.show_notifications {
                        show_tray_balloon(d, "Screenshot Saved", &format!("Saved to {}", path.display()));
                    }
                }
            }
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        EditorCommand::SaveAsDialog => {
            if let Some(sel) = ov.session.selection {
                let cropped = render_cropped_output(
                    &ov.session.raw_bgra,
                    ov.session.width,
                    ov.session.height,
                    sel,
                    &ov.session.history.items,
                    &ov.font,
                );
                let d = &*ov.daemon;
                ReleaseCapture();
                if let Some(path) = prompt_save_file_dialog(hwnd, &d.config) {
                    ShowWindow(hwnd, SW_HIDE);
                    if save_canvas_to_file(
                        &cropped,
                        &path,
                        d.config.output.default_format,
                        d.config.output.jpeg_quality,
                    )
                    .is_ok()
                        && d.config.workflow.show_notifications
                    {
                        show_tray_balloon(d, "Screenshot Saved", &format!("Saved to {}", path.display()));
                    }
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
            }
        }
        EditorCommand::PinSelection => {
            if let Some(sel) = ov.session.selection {
                let cropped = render_cropped_output(
                    &ov.session.raw_bgra,
                    ov.session.width,
                    ov.session.height,
                    sel,
                    &ov.session.history.items,
                    &ov.font,
                );
                let d = &*ov.daemon;
                let sx = ov.virt_x + sel.x;
                let sy = ov.virt_y + sel.y;
                ShowWindow(hwnd, SW_HIDE);
                spawn_pin_window(cropped, sx, sy, &d.config);
            }
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }
}

unsafe fn signed_client_pt(lparam: LPARAM) -> Point {
    let x = (lparam as i32 as i16) as i32;
    let y = ((lparam as u32 >> 16) as i16) as i32;
    Point::new(x, y)
}

unsafe fn current_modifiers() -> KeyModifiers {
    let is_down = |vk: u16| (GetKeyState(vk as i32) as u16 & 0x8000) != 0;
    KeyModifiers {
        shift: is_down(VK_SHIFT),
        ctrl: is_down(VK_CONTROL),
        alt: is_down(VK_MENU),
        space: is_down(VK_SPACE),
    }
}

unsafe fn apply_win32_cursor(kind: CursorKind) {
    let id = match kind {
        CursorKind::Crosshair => IDC_CROSS,
        CursorKind::Arrow => IDC_ARROW,
        CursorKind::Move => IDC_SIZEALL,
        CursorKind::SizeNs => IDC_SIZENS,
        CursorKind::SizeWe => IDC_SIZEWE,
        CursorKind::SizeNwSe => IDC_SIZENWSE,
        CursorKind::SizeNeSw => IDC_SIZENESW,
        CursorKind::Text => IDC_IBEAM,
    };
    SetCursor(LoadCursorW(null_mut(), id));
}

unsafe fn capture_virtual_screen(
    capture_cursor: bool,
    window_snap: bool,
) -> Result<VirtualScreenCapture, String> {
    let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
    let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
    let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
    if vw <= 0 || vh <= 0 {
        return Err("invalid virtual screen dimensions".to_string());
    }

    let dib = DibBackbuffer::new(vw, vh)?;
    let screen_dc = GetDC(null_mut());
    if screen_dc.is_null() {
        return Err("GetDC(NULL) failed".to_string());
    }
    let ok = BitBlt(dib.mem_dc, 0, 0, vw, vh, screen_dc, vx, vy, SRCCOPY | CAPTUREBLT);
    ReleaseDC(null_mut(), screen_dc);
    if ok == 0 {
        return Err("BitBlt screen capture failed".to_string());
    }

    if capture_cursor {
        let mut ci = CURSORINFO {
            cbSize: std::mem::size_of::<CURSORINFO>() as u32,
            flags: 0,
            hCursor: null_mut(),
            ptScreenPos: POINT { x: 0, y: 0 },
        };
        if GetCursorInfo(&mut ci) != 0 && (ci.flags & CURSOR_SHOWING) != 0 && !ci.hCursor.is_null() {
            let mut ii: ICONINFO = std::mem::zeroed();
            if GetIconInfo(ci.hCursor, &mut ii) != 0 {
                let draw_x = ci.ptScreenPos.x - vx - (ii.xHotspot as i32);
                let draw_y = ci.ptScreenPos.y - vy - (ii.yHotspot as i32);
                windows_sys::Win32::UI::WindowsAndMessaging::DrawIconEx(
                    dib.mem_dc,
                    draw_x,
                    draw_y,
                    ci.hCursor,
                    0,
                    0,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
                if !ii.hbmMask.is_null() {
                    DeleteObject(ii.hbmMask);
                }
                if !ii.hbmColor.is_null() {
                    DeleteObject(ii.hbmColor);
                }
            }
        }
    }

    GdiFlush();
    let len = (vw as usize) * (vh as usize) * 4;
    let bgra = std::slice::from_raw_parts(dib.bits, len).to_vec();
    let windows = if window_snap {
        enumerate_windows(vx, vy)
    } else {
        Vec::new()
    };

    Ok(VirtualScreenCapture {
        virt_x: vx,
        virt_y: vy,
        width: vw as u32,
        height: vh as u32,
        bgra,
        windows,
    })
}

unsafe fn get_window_rect_rel(hwnd: HWND, vx: i32, vy: i32) -> Option<Rect> {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let hr = DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS as u32,
        &mut r as *mut RECT as *mut core::ffi::c_void,
        std::mem::size_of::<RECT>() as u32,
    );
    if hr != 0 && GetWindowRect(hwnd, &mut r) == 0 {
        return None;
    }
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    if w < 12 || h < 12 {
        return None;
    }
    Some(Rect::new(r.left - vx, r.top - vy, w, h))
}

struct EnumCtx {
    vx: i32,
    vy: i32,
    list: Vec<WindowCandidate>,
}

unsafe fn enumerate_windows(vx: i32, vy: i32) -> Vec<WindowCandidate> {
    let mut ctx = EnumCtx {
        vx,
        vy,
        list: Vec::new(),
    };
    EnumWindows(Some(enum_win_cb), &mut ctx as *mut EnumCtx as LPARAM);
    ctx.list
}

unsafe extern "system" fn enum_win_cb(hwnd: HWND, lparam: LPARAM) -> i32 {
    let ctx = &mut *(lparam as *mut EnumCtx);
    if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return 1;
    }
    let Some(rect) = get_window_rect_rel(hwnd, ctx.vx, ctx.vy) else {
        return 1;
    };
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return 1;
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    let got = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    let title = String::from_utf16_lossy(&buf[..got as usize]);
    if title == "Program Manager" || title == "SnapLite Capture" {
        return 1;
    }
    ctx.list.push(WindowCandidate { rect, title });
    1
}

pub unsafe fn copy_image_to_clipboard(canvas: &Canvas) -> Result<(), String> {
    let dib = build_clipboard_dib(canvas);
    copy_global_to_clipboard(CF_DIB_FMT, &dib)
}

unsafe fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let wide = to_wide(text);
    let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
    copy_global_to_clipboard(CF_UNICODETEXT_FMT, bytes)
}

unsafe fn copy_global_to_clipboard(format: u32, payload: &[u8]) -> Result<(), String> {
    if OpenClipboard(null_mut()) == 0 {
        return Err("OpenClipboard failed".to_string());
    }
    EmptyClipboard();
    let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, payload.len());
    if hmem.is_null() {
        CloseClipboard();
        return Err("GlobalAlloc failed".to_string());
    }
    let ptr = GlobalLock(hmem) as *mut u8;
    if ptr.is_null() {
        CloseClipboard();
        return Err("GlobalLock failed".to_string());
    }
    copy_nonoverlapping(payload.as_ptr(), ptr, payload.len());
    GlobalUnlock(hmem);
    if SetClipboardData(format, hmem).is_null() {
        CloseClipboard();
        return Err("SetClipboardData failed".to_string());
    }
    CloseClipboard();
    Ok(())
}

unsafe fn read_image_data_from_clipboard() -> Result<ImageData, String> {
    let png_fmt = RegisterClipboardFormatW(to_wide("PNG").as_ptr());

    enum ClipPayload {
        PngBytes(Vec<u8>),
        Files(Vec<PathBuf>),
        DibBytes(Vec<u8>),
    }

    if OpenClipboard(null_mut()) == 0 {
        return Err("OpenClipboard failed".to_string());
    }

    let payload = if png_fmt != 0 {
        let handle = GetClipboardData(png_fmt);
        if !handle.is_null() {
            let size = GlobalSize(handle);
            let ptr = GlobalLock(handle) as *const u8;
            let bytes = if !ptr.is_null() && size > 0 {
                let v = std::slice::from_raw_parts(ptr, size).to_vec();
                GlobalUnlock(handle);
                Some(v)
            } else {
                if !ptr.is_null() {
                    GlobalUnlock(handle);
                }
                None
            };
            bytes.map(ClipPayload::PngBytes)
        } else {
            None
        }
    } else {
        None
    };

    let payload = payload.or_else(|| {
        let handle = GetClipboardData(CF_HDROP_FMT);
        if handle.is_null() {
            return None;
        }
        let hdrop = handle as HDROP;
        let count = DragQueryFileW(hdrop, u32::MAX, null_mut(), 0).min(8);
        let mut paths = Vec::new();
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, null_mut(), 0);
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u16; (len as usize) + 1];
            let got = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32);
            if got > 0 {
                paths.push(PathBuf::from(String::from_utf16_lossy(&buf[..got as usize])));
            }
        }
        if paths.is_empty() {
            None
        } else {
            Some(ClipPayload::Files(paths))
        }
    });

    let payload = payload.or_else(|| {
        let handle = GetClipboardData(CF_DIB_FMT);
        if handle.is_null() {
            return None;
        }
        let size = GlobalSize(handle);
        let ptr = GlobalLock(handle) as *const u8;
        let res = if !ptr.is_null() && size >= 40 {
            Some(ClipPayload::DibBytes(
                std::slice::from_raw_parts(ptr, size).to_vec(),
            ))
        } else {
            None
        };
        if !ptr.is_null() {
            GlobalUnlock(handle);
        }
        res
    });

    // Always close clipboard before decoding or disk I/O
    CloseClipboard();

    match payload {
        Some(ClipPayload::PngBytes(bytes)) => decode_image_bytes(&bytes),
        Some(ClipPayload::Files(paths)) => {
            for p in paths {
                if let Ok(img) = load_image_from_file(&p) {
                    return Ok(img);
                }
            }
            Err("no supported image file in clipboard".to_string())
        }
        Some(ClipPayload::DibBytes(bytes)) => parse_clipboard_dib(&bytes).map(canvas_to_image_data),
        None => Err("no image on clipboard".to_string()),
    }
}

unsafe fn read_image_from_clipboard() -> Result<Canvas, String> {
    read_image_data_from_clipboard().map(|img| Canvas::from_bgra(img.width, img.height, img.bgra))
}

pub unsafe fn prompt_open_image_dialog(owner: HWND, config: &AppConfig) -> Option<PathBuf> {
    let dir = config.resolve_save_dir(false);
    let dir_w = dir.exists().then(|| to_wide(&dir.to_string_lossy()));
    let title_w = to_wide("Insert Image onto Screenshot");
    let filter: Vec<u16> = "Image Files (*.png;*.jpg;*.jpeg;*.bmp;*.ico)\0*.png;*.jpg;*.jpeg;*.bmp;*.ico\0PNG Image (*.png)\0*.png\0JPEG Image (*.jpg;*.jpeg)\0*.jpg;*.jpeg\0BMP Image (*.bmp)\0*.bmp\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let mut file_buf = vec![0u16; 1024];

    let mut ofn: OPENFILENAMEW = std::mem::zeroed();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    if let Some(ref dw) = dir_w {
        ofn.lpstrInitialDir = dw.as_ptr();
    }
    ofn.lpstrTitle = title_w.as_ptr();
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

    if GetOpenFileNameW(&mut ofn) != 0 {
        let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
        Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..end])))
    } else {
        None
    }
}

pub unsafe fn prompt_save_file_dialog(owner: HWND, config: &AppConfig) -> Option<PathBuf> {
    let dir = config.resolve_save_dir(false);
    let _ = std::fs::create_dir_all(&dir);
    let stem = crate::config::expand_filename_pattern(
        &config.output.filename_pattern,
        crate::config::LocalTimestamp::now(),
        0,
        0,
        1,
    );
    let initial_name = format!("{stem}.{}", config.output.default_format.ext());
    let mut file_buf = vec![0u16; 1024];
    for (i, ch) in initial_name.encode_utf16().enumerate() {
        if i + 1 < file_buf.len() {
            file_buf[i] = ch;
        }
    }

    let filter: Vec<u16> = "PNG Image (*.png)\0*.png\0JPEG Image (*.jpg)\0*.jpg\0BMP Image (*.bmp)\0*.bmp\0Icon (*.ico)\0*.ico\0\0"
        .encode_utf16()
        .collect();
    let dir_w = to_wide(&dir.to_string_lossy());
    let def_ext = to_wide(config.output.default_format.ext());

    let mut ofn: OPENFILENAMEW = std::mem::zeroed();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = match config.output.default_format {
        ImageFormatKind::Png => 1,
        ImageFormatKind::Jpeg => 2,
        ImageFormatKind::Bmp => 3,
    };
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.lpstrInitialDir = dir_w.as_ptr();
    ofn.lpstrDefExt = def_ext.as_ptr();
    ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST;

    if GetSaveFileNameW(&mut ofn) != 0 {
        let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
        Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..end])))
    } else {
        None
    }
}

pub unsafe fn pick_color_dialog(owner: HWND, current: Color) -> Option<Color> {
    let mut cust = [0x00FFFFFFu32; 16];
    let mut cc: CHOOSECOLORW = std::mem::zeroed();
    cc.lStructSize = std::mem::size_of::<CHOOSECOLORW>() as u32;
    cc.hwndOwner = owner;
    cc.rgbResult = current.to_colorref();
    cc.lpCustColors = cust.as_mut_ptr();
    cc.Flags = CC_FULLOPEN | CC_RGBINIT | CC_ANYCOLOR;
    if ChooseColorW(&mut cc) != 0 {
        Some(Color::from_colorref(cc.rgbResult))
    } else {
        None
    }
}

pub unsafe fn open_path_in_shell(path: &Path) {
    let op = to_wide("open");
    let target = to_wide(&path.to_string_lossy());
    ShellExecuteW(null_mut(), op.as_ptr(), target.as_ptr(), null_mut(), null_mut(), SW_SHOW);
}

unsafe fn build_tray_icon(accent: Color) -> HICON {
    let size = 32i32;
    let mut canvas = Canvas::new(size as u32, size as u32);
    canvas.clear(Color::TRANSPARENT);
    canvas.fill_rounded_rect(Rect::new(2, 2, 28, 28), 7.0, accent);
    canvas.stroke_rounded_rect(Rect::new(6, 7, 20, 18), 3.0, 2.0, Color::WHITE);
    canvas.draw_circle(Point::new(16, 16), 4.0, true, 1.0, Color::WHITE);

    let Ok(mut dib) = DibBackbuffer::new(size, size) else {
        return LoadIconW(null_mut(), IDI_APPLICATION);
    };
    dib.copy_from_canvas(&canvas);

    let mask_bytes = vec![0u8; (size as usize * size as usize) / 8];
    let hbm_mask = windows_sys::Win32::Graphics::Gdi::CreateBitmap(
        size,
        size,
        1,
        1,
        mask_bytes.as_ptr() as *const core::ffi::c_void,
    );
    let ii = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: dib.bitmap,
    };
    let icon = CreateIconIndirect(&ii);
    if !hbm_mask.is_null() {
        DeleteObject(hbm_mask);
    }
    if icon.is_null() {
        LoadIconW(null_mut(), IDI_APPLICATION)
    } else {
        icon
    }
}

unsafe fn make_nid(d: &DaemonState) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = d.hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY_ICON;
    nid.hIcon = d.tray_icon;
    let tip = "SnapLite — Fast Screenshot & Annotation (Click to Capture)";
    for (i, ch) in tip.encode_utf16().take(127).enumerate() {
        nid.szTip[i] = ch;
    }
    nid
}

unsafe fn add_tray_icon(d: &DaemonState) {
    let nid = make_nid(d);
    Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn update_tray_icon(d: &DaemonState) {
    let nid = make_nid(d);
    Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn remove_tray_icon(d: &DaemonState) {
    let nid = make_nid(d);
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe fn show_tray_balloon(d: &DaemonState, title: &str, msg: &str) {
    let mut nid = make_nid(d);
    nid.uFlags |= NIF_INFO;
    nid.dwInfoFlags = NIIF_INFO;
    for (i, ch) in title.encode_utf16().take(63).enumerate() {
        nid.szInfoTitle[i] = ch;
    }
    for (i, ch) in msg.encode_utf16().take(255).enumerate() {
        nid.szInfo[i] = ch;
    }
    Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn apply_autostart_registry(enable: bool) -> Result<(), String> {
    let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let value_name = to_wide("SnapLite");
    let mut hkey: HKEY = null_mut();
    let st = RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut hkey);
    if st != 0 {
        return Err(format!("RegOpenKeyExW failed: {st}"));
    }
    if enable {
        if let Ok(exe) = std::env::current_exe() {
            let cmd = format!("\"{}\" --tray", exe.display());
            let w = to_wide(&cmd);
            RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                w.as_ptr() as *const u8,
                (w.len() * 2) as u32,
            );
        }
    } else {
        RegDeleteValueW(hkey, value_name.as_ptr());
    }
    RegCloseKey(hkey);
    Ok(())
}
