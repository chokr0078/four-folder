//! 이름 하나를 묻는 작은 창.

use crate::draw::{bgr, wide, BACK, FIELD, TEXT};
use std::cell::Cell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

thread_local! { static BRUSH: [HBRUSH; 2] = unsafe { [CreateSolidBrush(bgr(BACK)), CreateSolidBrush(bgr(FIELD))] }; }

pub unsafe fn color(msg: u32, dc: HDC) -> Option<LRESULT> {
    let c = match msg { WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => 0, WM_CTLCOLOREDIT => 1, _ => return None };
    SetTextColor(dc, bgr(TEXT));
    SetBkColor(dc, bgr([BACK, FIELD][c]));
    Some(BRUSH.with(|b| b[c]) as LRESULT)
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let pressed = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Cell<i32>;
    if let Some(r) = color(msg, wp as HDC) { return r }
    match msg {
        WM_ERASEBKGND => { let mut r = std::mem::zeroed(); GetClientRect(h, &mut r); FillRect(wp as HDC, &r, BRUSH.with(|b| b[0])); return 1 }
        WM_COMMAND if !pressed.is_null() && (wp >> 16) == 0 => (*pressed).set((wp & 0xFFFF) as i32),
        WM_CLOSE if !pressed.is_null() => (*pressed).set(IDCANCEL),
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    0
}

/// 취소하거나 빈 이름이면 `None`.
pub fn name(owner: HWND, title: &str, say: &str, now: &str, font: HFONT) -> Option<String> {
    unsafe {
        let inst = GetModuleHandleW(null());
        let class = wide("FourFolderAsk");
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, hCursor: LoadCursorW(null_mut(), IDC_ARROW), hIcon: LoadIconW(inst, 1 as _), lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&c);
        let dpi = GetDpiForWindow(owner).max(96) as i32;
        let s = |n: i32| n * dpi / 96;
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut r = RECT { left: 0, top: 0, right: s(400), bottom: s(140) };
        AdjustWindowRectExForDpi(&mut r, style, 0, WS_EX_DLGMODALFRAME, dpi as u32);
        let (w, k) = (r.right - r.left, r.bottom - r.top);
        let mut o = std::mem::zeroed();
        GetWindowRect(owner, &mut o);
        let h = CreateWindowExW(WS_EX_DLGMODALFRAME, class.as_ptr(), wide(title).as_ptr(), style, (o.left + o.right - w) / 2, (o.top + o.bottom - k) / 2, w, k, owner, null_mut(), inst, null());
        DwmSetWindowAttribute(h, 20, &1i32 as *const _ as _, 4);
        let pressed = Box::new(Cell::new(0));
        SetWindowLongPtrW(h, GWLP_USERDATA, &*pressed as *const Cell<i32> as isize);
        let child = |class: &str, text: &str, style: u32, id: i32, r: [i32; 4]| {
            let c = CreateWindowExW(0, wide(class).as_ptr(), wide(text).as_ptr(), WS_CHILD | WS_VISIBLE | style, s(r[0]), s(r[1]), s(r[2]), s(r[3]), h, id as isize as HMENU, inst, null());
            SendMessageW(c, WM_SETFONT, font as usize, 1);
            c
        };
        child("STATIC", say, 0x80, -1, [20, 16, 360, 22]);
        let edit = child("EDIT", now, WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32, 700, [20, 42, 360, 26]);
        SetWindowTheme(edit, wide("DarkMode_CFD").as_ptr(), null());
        SendMessageW(edit, EM_SETLIMITTEXT, 60, 0);
        SendMessageW(edit, EM_SETSEL, 0, -1);
        for (t, id, x, main) in [("확인", IDOK, 196, true), ("취소", IDCANCEL, 292, false)] {
            let b = child("BUTTON", t, WS_TABSTOP | if main { BS_DEFPUSHBUTTON as u32 } else { 0 }, id, [x, 90, 88, 32]);
            SetWindowTheme(b, wide("DarkMode_Explorer").as_ptr(), null());
        }
        EnableWindow(owner, 0);
        ShowWindow(h, SW_SHOW);
        SetFocus(edit);
        let mut m: MSG = std::mem::zeroed();
        while pressed.get() == 0 {
            if GetMessageW(&mut m, null_mut(), 0, 0) <= 0 { PostQuitMessage(m.wParam as i32); pressed.set(IDCANCEL) }
            else if IsDialogMessageW(h, &m) == 0 { TranslateMessage(&m); DispatchMessageW(&m); }
        }
        let mut b = [0u16; 64];
        let n = GetWindowTextW(edit, b.as_mut_ptr(), 64) as usize;
        EnableWindow(owner, 1);
        SetWindowLongPtrW(h, GWLP_USERDATA, 0);
        DestroyWindow(h);
        let t = String::from_utf16_lossy(&b[..n]).trim().to_string();
        (pressed.get() == IDOK && !t.is_empty()).then_some(t)
    }
}
