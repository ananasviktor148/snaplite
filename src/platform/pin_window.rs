use crate::canvas::Canvas;
use crate::color::Color;
use crate::config::AppConfig;
use crate::export::save_canvas_to_file;
use crate::geometry::Rect;
use crate::platform::windows::{
    copy_image_to_clipboard, prompt_save_file_dialog, to_wide, DibBackbuffer,
};
use std::cell::RefCell;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, BitBlt, EndPaint, InvalidateRect, PAINTSTRUCT, SRCCOPY};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GetClientRect, GetCursorPos, GetWindowLongPtrW, LoadCursorW, PostMessageW, RegisterClassExW,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenu,
    CS_DBLCLKS, GWLP_USERDATA, HWND_TOPMOST, IDC_SIZEALL, LWA_ALPHA, MF_SEPARATOR, MF_STRING,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOWNOACTIVATE, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const PIN_CLASS: &str = "SnapLitePinWindowClass";

struct PinWindowState {
    image: Canvas,
    backbuffer: DibBackbuffer,
    alpha: u8,
    dragging: bool,
    drag_start_screen: POINT,
    win_start_x: i32,
    win_start_y: i32,
    config: AppConfig,
}

pub fn spawn_pin_window(image: Canvas, screen_x: i32, screen_y: i32, config: &AppConfig) {
    unsafe {
        register_pin_class();
        let w = (image.width as i32).max(16) + 2;
        let h = (image.height as i32).max(16) + 2;
        let mut backbuffer = DibBackbuffer::new(w, h).expect("pin DIBSection allocation");

        // Render 1px accent frame + image
        let mut framed = Canvas::new(w as u32, h as u32);
        framed.clear(config.theme.accent_color);
        let dst_stride = (w as usize) * 4;
        let src_stride = (image.width as usize) * 4;
        for row in 0..(image.height as usize) {
            let s_off = row * src_stride;
            let d_off = (row + 1) * dst_stride + 4;
            framed.pixels[d_off..d_off + src_stride]
                .copy_from_slice(&image.pixels[s_off..s_off + src_stride]);
        }
        backbuffer.copy_from_canvas(&framed);

        let state = Box::new(PinWindowState {
            image,
            backbuffer,
            alpha: 255,
            dragging: false,
            drag_start_screen: POINT { x: 0, y: 0 },
            win_start_x: screen_x,
            win_start_y: screen_y,
            config: config.clone(),
        });

        let class_w = to_wide(PIN_CLASS);
        let title_w = to_wide("SnapLite Pin");
        let hinst = GetModuleHandleW(null_mut());
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            class_w.as_ptr(),
            title_w.as_ptr(),
            WS_POPUP,
            screen_x,
            screen_y,
            w,
            h,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        if !hwnd.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                screen_x,
                screen_y,
                w,
                h,
                SWP_NOACTIVATE,
            );
            InvalidateRect(hwnd, null_mut(), 0);
        }
    }
}

thread_local! {
    static PIN_CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
}

unsafe fn register_pin_class() {
    PIN_CLASS_REGISTERED.with(|reg| {
        if *reg.borrow() {
            return;
        }
        let class_w = to_wide(PIN_CLASS);
        let hinst = GetModuleHandleW(null_mut());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(pin_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_SIZEALL),
            hbrBackground: null_mut(),
            lpszMenuName: null_mut(),
            lpszClassName: class_w.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
        *reg.borrow_mut() = true;
    });
}

unsafe extern "system" fn pin_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PinWindowState;

    match msg {
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            windows_sys::Win32::UI::WindowsAndMessaging::SetCursor(LoadCursorW(
                null_mut(),
                IDC_SIZEALL,
            ));
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !ptr.is_null() {
                let st = &*ptr;
                BitBlt(
                    hdc,
                    0,
                    0,
                    st.backbuffer.width,
                    st.backbuffer.height,
                    st.backbuffer.mem_dc,
                    0,
                    0,
                    SRCCOPY,
                );
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_LBUTTONDOWN => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                let mut wr = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wr);
                st.dragging = true;
                st.drag_start_screen = pt;
                st.win_start_x = wr.left;
                st.win_start_y = wr.top;
                SetCapture(hwnd);
            }
            0
        }
        WM_MOUSEMOVE => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                if st.dragging {
                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    let nx = st.win_start_x + (pt.x - st.drag_start_screen.x);
                    let ny = st.win_start_y + (pt.y - st.drag_start_screen.y);
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        nx,
                        ny,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if !ptr.is_null() {
                (*ptr).dragging = false;
                ReleaseCapture();
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
            0
        }
        WM_MOUSEWHEEL => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                let delta = ((wparam >> 16) & 0xFFFF) as i16;
                let step = if delta > 0 { 18i32 } else { -18i32 };
                st.alpha = (st.alpha as i32 + step).clamp(55, 255) as u8;
                SetLayeredWindowAttributes(hwnd, 0, st.alpha, LWA_ALPHA);
            }
            0
        }
        WM_KEYDOWN => {
            if wparam as u16 == VK_ESCAPE {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            0
        }
        WM_RBUTTONUP => {
            if !ptr.is_null() {
                let st = &mut *ptr;
                show_pin_context_menu(hwnd, st);
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => 0,
        WM_NCDESTROY => {
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_pin_context_menu(hwnd: HWND, st: &mut PinWindowState) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let items: &[(usize, &str)] = &[
        (1, "Copy to Clipboard"),
        (2, "Save Image As..."),
        (0, ""),
        (3, "Opacity 100%"),
        (4, "Opacity 75%"),
        (5, "Opacity 50%"),
        (0, ""),
        (6, "Close Pin (Double-Click / Esc)"),
    ];
    for &(id, label) in items {
        if id == 0 {
            AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
        } else {
            let w = to_wide(label);
            AppendMenuW(menu, MF_STRING, id, w.as_ptr());
        }
    }

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    GetClientRect(hwnd, &mut rc);
    let _ = Color::BLACK;
    let _ = Rect::default();

    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        hwnd,
        null_mut(),
    );
    DestroyMenu(menu);

    match cmd {
        1 => {
            let _ = copy_image_to_clipboard(&st.image);
        }
        2 => {
            if let Some(path) = prompt_save_file_dialog(hwnd, &st.config) {
                let _ = save_canvas_to_file(
                    &st.image,
                    &path,
                    st.config.output.default_format,
                    st.config.output.jpeg_quality,
                );
            }
        }
        3 => {
            st.alpha = 255;
            SetLayeredWindowAttributes(hwnd, 0, st.alpha, LWA_ALPHA);
        }
        4 => {
            st.alpha = 191;
            SetLayeredWindowAttributes(hwnd, 0, st.alpha, LWA_ALPHA);
        }
        5 => {
            st.alpha = 128;
            SetLayeredWindowAttributes(hwnd, 0, st.alpha, LWA_ALPHA);
        }
        6 => {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        _ => {}
    }
}
