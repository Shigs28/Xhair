//! The crosshair window: transparent, click-through, always on top, never takes focus.
//! It only redraws when settings change or a hotkey is pressed. No timers, no render loop.

use crate::{config::Config, render};
use std::{cell::RefCell, mem::{size_of, zeroed}, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

pub const WM_RELOAD: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
const CLASS: &str = "XhairOverlay";
// Hotkey ids, also used as tray menu ids.
const TOGGLE: usize = 1;
const NEXT: usize = 2;
const PREV: usize = 3;
const MENU_SETTINGS: usize = 10;
const MENU_EXIT: usize = 11;

thread_local! {
    static CFG: RefCell<Config> = RefCell::new(Config::default());
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn find() -> Option<HWND> {
    let h = unsafe { FindWindowW(wide(CLASS).as_ptr(), null()) };
    (!h.is_null()).then_some(h)
}

/// Tell the running overlay that config.json changed.
pub fn notify_reload() {
    if let Some(h) = find() {
        unsafe { PostMessageW(h, WM_RELOAD, 0, 0) };
    }
}

pub fn close() {
    if let Some(h) = find() {
        unsafe { PostMessageW(h, WM_CLOSE, 0, 0) };
    }
}

/// Focus the settings window if it is open, otherwise start it.
pub fn open_settings() {
    let h = unsafe { FindWindowW(null(), wide(crate::settings::TITLE).as_ptr()) };
    if !h.is_null() {
        unsafe {
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
        }
    } else if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--settings").spawn();
    }
}

pub fn run() {
    unsafe {
        // Real pixels, otherwise Windows scales the crosshair and blurs it.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(null());
        let class = wide(CLASS);
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = inst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            null(),
            WS_POPUP,
            0, 0, 1, 1,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        if h.is_null() {
            return;
        }
        tray(h, NIM_ADD);
        reload(h);
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_RELOAD => reload(h),
        WM_DISPLAYCHANGE => draw(h), // resolution changed: re-center
        WM_HOTKEY => act(h, wp),
        WM_TRAY => match lp as u32 {
            WM_LBUTTONUP => open_settings(),
            WM_RBUTTONUP => tray_menu(h),
            _ => {}
        },
        WM_DESTROY => {
            tray(h, NIM_DELETE);
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    0
}

unsafe fn reload(h: HWND) {
    CFG.set(Config::load());
    CFG.with_borrow(|c| {
        for (id, key) in [(TOGGLE, &c.key_toggle), (NEXT, &c.key_next), (PREV, &c.key_prev)] {
            UnregisterHotKey(h, id as i32);
            if let Some(k) = key {
                let mut m = MOD_NOREPEAT;
                if k.ctrl { m |= MOD_CONTROL }
                if k.alt { m |= MOD_ALT }
                if k.shift { m |= MOD_SHIFT }
                // shortcut: if another app already owns this key it silently does nothing; surface it in the UI if that bites.
                RegisterHotKey(h, id as i32, m, k.vk);
            }
        }
    });
    draw(h);
}

unsafe fn act(h: HWND, id: usize) {
    CFG.with_borrow_mut(|c| {
        let n = c.presets.len();
        match id {
            TOGGLE => c.visible = !c.visible,
            NEXT => c.active = (c.active + 1) % n,
            PREV => c.active = (c.active + n - 1) % n,
            _ => return,
        }
        let _ = c.save(); // the settings window picks this up from the file
    });
    draw(h);
}

unsafe fn draw(h: HWND) {
    let (visible, ch) = CFG.with_borrow(|c| (c.visible, c.current().clone()));
    if !visible {
        ShowWindow(h, SW_HIDE);
        return;
    }
    let img = render::render(&ch);
    let s = img.size;
    let pos = POINT {
        x: GetSystemMetrics(SM_CXSCREEN) / 2 - s / 2 + ch.offset_x,
        y: GetSystemMetrics(SM_CYSCREEN) / 2 - s / 2 + ch.offset_y,
    };
    let size = SIZE { cx: s, cy: s };
    let screen = GetDC(null_mut());
    let mem = CreateCompatibleDC(screen);
    let mut bi: BITMAPINFO = zeroed();
    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = s;
    bi.bmiHeader.biHeight = -s; // top-down rows
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    let mut bits = null_mut();
    let bmp = CreateDIBSection(mem, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if !bmp.is_null() {
        std::ptr::copy_nonoverlapping(img.px.as_ptr(), bits as *mut u32, img.px.len());
        let old = SelectObject(mem, bmp);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let zero = POINT { x: 0, y: 0 };
        UpdateLayeredWindow(h, screen, &pos, &size, mem, &zero, 0, &blend, ULW_ALPHA);
        SelectObject(mem, old);
        DeleteObject(bmp);
    }
    DeleteDC(mem);
    ReleaseDC(null_mut(), screen);
    ShowWindow(h, SW_SHOWNOACTIVATE);
    SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}

unsafe fn tray(h: HWND, op: NOTIFY_ICON_MESSAGE) {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = h;
    n.uID = 1;
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = WM_TRAY;
    // Icon resource 1 (see xhair.rc), at the small-icon size the tray wants.
    let s = GetSystemMetrics(SM_CXSMICON);
    n.hIcon = LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, s, s, LR_DEFAULTCOLOR) as HICON;
    if n.hIcon.is_null() {
        n.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
    }
    for (d, s) in n.szTip.iter_mut().zip("Xhair".encode_utf16()) {
        *d = s;
    }
    Shell_NotifyIconW(op, &n);
}

unsafe fn tray_menu(h: HWND) {
    let m = CreatePopupMenu();
    for (id, text) in [(MENU_SETTINGS, "Settings"), (TOGGLE, "Show / hide crosshair"), (MENU_EXIT, "Exit")] {
        AppendMenuW(m, MF_STRING, id, wide(text).as_ptr());
    }
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    SetForegroundWindow(h); // without this the menu doesn't close when you click elsewhere
    let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, h, null()) as usize;
    DestroyMenu(m);
    match cmd {
        MENU_SETTINGS => open_settings(),
        MENU_EXIT => {
            DestroyWindow(h);
        }
        id => act(h, id),
    }
}
