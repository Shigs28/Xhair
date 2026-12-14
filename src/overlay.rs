//! The crosshair window: transparent, click-through, always on top, never takes focus.
//! It only redraws when settings change or a hotkey is pressed. No timers, no render loop.

use crate::{config::Config, render};
use std::{cell::RefCell, mem::{size_of, zeroed}, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{LibraryLoader::GetModuleHandleW, Threading::*},
    UI::{Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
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
        // Windows calls us when the active window changes; no polling.
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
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

unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    if let Some(h) = find() {
        draw(h);
    }
}

/// File name of the program that owns the active window, e.g. "RustClient.exe".
/// Uses the "query limited information" right only: name lookup, no access to the game's memory.
unsafe fn exe_of(h: HWND) -> Option<String> {
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if p.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let mut n = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n);
    CloseHandle(p);
    let path = String::from_utf16_lossy(&buf[..n as usize]);
    (ok != 0).then(|| path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string())
}

pub fn own_exe() -> String {
    std::env::current_exe().ok().and_then(|p| p.file_name()?.to_str().map(String::from)).unwrap_or_default()
}

/// Programs that have a normal window open right now: (exe name, window title), one per exe, sorted.
pub fn running_programs() -> Vec<(String, String)> {
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        let list = &mut *(lp as *mut Vec<(String, String)>);
        let mut cloaked = 0u32; // hidden store/UWP windows still report as visible
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as _, 4);
        let normal = IsWindowVisible(h) != 0
            && cloaked == 0
            && GetWindow(h, GW_OWNER).is_null()
            && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0;
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
        if normal && n > 0 {
            if let Some(exe) = exe_of(h) {
                if !list.iter().any(|(e, _)| e.eq_ignore_ascii_case(&exe)) {
                    list.push((exe, String::from_utf16_lossy(&buf[..n as usize])));
                }
            }
        }
        1
    }
    let mut list: Vec<(String, String)> = Vec::new();
    unsafe { EnumWindows(Some(each), &mut list as *mut _ as LPARAM) };
    let own = own_exe();
    list.retain(|(e, _)| !e.eq_ignore_ascii_case(&own));
    list.sort_by_key(|(e, _)| e.to_lowercase());
    list
}

/// Should the crosshair show with program `name` active? Xhair's own settings window counts too,
/// so you can see your edits live.
fn focus_ok(name: &str, games: &[String], own: &str) -> bool {
    games.iter().any(|g| name.eq_ignore_ascii_case(g.trim())) || name.eq_ignore_ascii_case(own)
}

unsafe fn draw(h: HWND) {
    let (mut visible, only, games, ch) =
        CFG.with_borrow(|c| (c.visible, c.only_in_game, c.games.clone(), c.current().clone()));
    if visible && only {
        visible = exe_of(GetForegroundWindow()).is_some_and(|fg| focus_ok(&fg, &games, &own_exe()));
    }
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

#[cfg(test)]
mod tests {
    use super::{focus_ok, running_programs};

    #[test]
    fn matches_chosen_games_or_xhair_only() {
        let games = vec!["RustClient.exe".to_string(), " cs2.EXE ".to_string()];
        assert!(focus_ok("RustClient.exe", &games, "xhair.exe"));
        assert!(focus_ok("rustclient.exe", &games, "xhair.exe"));
        assert!(focus_ok("cs2.exe", &games, "xhair.exe"));
        assert!(focus_ok("xhair.exe", &games, "xhair.exe"));
        assert!(!focus_ok("chrome.exe", &games, "xhair.exe"));
        assert!(!focus_ok("explorer.exe", &[], "xhair.exe"));
    }

    #[test]
    fn lists_open_programs() {
        let list = running_programs();
        eprintln!("{list:#?}");
        assert!(list.iter().all(|(exe, title)| exe.to_lowercase().ends_with(".exe") && !title.is_empty()));
    }
}
