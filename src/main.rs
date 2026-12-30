//! 4폴더 탐색기 — 한 창에서 폴더를 넷까지 나란히 여는 파일 관리자.
//!
//! 파일 목록은 윈도우 탐색기의 부품을 그대로 넣어 쓰고(`view`), 그 둘레의 탭·주소·즐겨찾기를 이 프로그램이 그린다(`paint`).
#![windows_subsystem = "windows"]

mod about;
mod app;
mod ask;
#[cfg(test)]
mod checks;
mod draw;
mod paint;
mod recent;
mod settings;
mod update;
mod view;

use app::*;
use draw::{inside, wide};
use std::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const KIT: update::App = update::App { text: include_str!("../release/app.txt"), key: include_str!("../release/key.pub"), version: env!("CARGO_PKG_VERSION") };
/// 하루 한 번 하는 새 버전 확인이 끝났다.
const WM_NEWS: u32 = WM_APP + 2;
const CLASS: windows_sys::core::PCWSTR = w!("FourFolderMain");
/// 「⋯」 메뉴를 글쇠나 검사 도구로 열 때의 번호.
const MORE: usize = 107;
const WM_BACK: u32 = WM_APP + 40;

// ---- 메뉴 ----
struct Menu(HMENU);
impl Menu {
    fn new() -> Menu { Menu(unsafe { CreatePopupMenu() }) }
    fn add(&self, id: usize, s: &str) -> &Menu { unsafe { AppendMenuW(self.0, MF_STRING, id, wide(&s.replace('&', "&&")).as_ptr()); } self }
    fn off(&self, s: &str) -> &Menu { unsafe { AppendMenuW(self.0, MF_STRING | MF_GRAYED, 0, wide(&s.replace('&', "&&")).as_ptr()); } self }
    fn line(&self) -> &Menu { unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, null()); } self }
    fn sub(&self, s: &str, m: Menu) -> &Menu { unsafe { AppendMenuW(self.0, MF_POPUP, m.0 as usize, wide(&s.replace('&', "&&")).as_ptr()); } std::mem::forget(m); self }
    /// `under` 가 있으면 그 단추 아래에, 없으면 마우스 있는 곳에.
    fn ask(&self, under: Option<RECT>) -> usize {
        unsafe {
            let mut p = POINT { x: 0, y: 0 };
            match under { Some(r) => { p = POINT { x: r.left, y: r.bottom }; ClientToScreen(a().main, &mut p); } None => { GetCursorPos(&mut p); } }
            let n = TrackPopupMenu(self.0, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, a().main, null());
            a().hover = None;
            n as usize
        }
    }
}
impl Drop for Menu { fn drop(&mut self) { unsafe { DestroyMenu(self.0); } } }

fn menu_favorite(i: usize) {
    let Some(f) = a().favorites.get(i) else { return };
    let (path, name) = (f.path.clone(), f.name.clone());
    let m = Menu::new();
    m.add(1, "열기").add(2, "새 탭으로 열기");
    if a().split > 1 {
        for p in 0..a().split { if p != a().active { m.add(10 + p, &format!("{} 창에서 열기", place_name(p))); } }
    }
    m.line().add(3, "이름 바꾸기…").add(4, "즐겨찾기에서 빼기");
    match m.ask(None) {
        1 => open_or_say(a().active, &path),
        2 => new_tab(a().active, &path, true),
        3 => if let Some(n) = ask::name(a().main, "즐겨찾기", "막대에 보일 이름입니다. 폴더 이름은 바뀌지 않습니다.", &name, a().f.body) {
            if let Some(f) = a().favorites.get_mut(i) { f.name = n }
            a().touch();
            a().redraw();
        },
        4 => a().drop_favorite(i),
        n @ 10..=13 => { activate(n - 10); open_or_say(n - 10, &path) }
        _ => {}
    }
}
fn place_name(p: usize) -> &'static str {
    match (a().split, p) { (2, 0) => "왼쪽", (2, _) => "오른쪽", (_, 0) => "왼쪽 위", (_, 1) => "오른쪽 위", (_, 2) => "왼쪽 아래", _ => "오른쪽 아래" }
}
fn open_or_say(p: usize, path: &str) {
    if !path.starts_with("::") && !view::is_dir(path) { return say(&format!("이 폴더를 찾을 수 없습니다.\n\n{path}\n\n옮겼거나 지웠으면 오른쪽 클릭으로 즐겨찾기에서 뺄 수 있습니다.")) }
    open(p, path, None);
}

fn menu_groups(under: Option<RECT>) {
    let m = Menu::new();
    if a().groups.is_empty() { m.off("저장한 묶음이 없습니다"); }
    for (i, (n, s)) in a().groups.iter().enumerate() {
        let count: usize = s.panes.iter().map(|p| p.1.len()).sum();
        m.add(100 + i, &format!("{n}\t폴더 {count}개"));
    }
    m.line();
    if a().before.is_some() { m.add(1, "묶음을 열기 전 화면으로"); }
    m.add(2, "지금 화면을 묶음으로 저장…");
    if !a().groups.is_empty() {
        let edit = Menu::new();
        for (i, (n, _)) in a().groups.iter().enumerate() {
            let one = Menu::new();
            one.add(1000 + i, "지금 화면으로 바꿔 저장").add(2000 + i, "이름 바꾸기…").add(3000 + i, "묶음 지우기(폴더는 그대로)");
            edit.sub(n, one);
        }
        m.sub("묶음 고치기", edit);
    }
    match m.ask(under) {
        0 => {}
        1 => if let Some(s) = a().before.take() { set_screen(&s) },
        2 => save_group(),
        n @ 100..=999 => open_group(n - 100),
        n @ 1000..=1999 => { let mut s = a().screen(); s.panes.truncate(s.split); a().groups[n - 1000].1 = s; a().save() }
        n @ 2000..=2999 => {
            let now = a().groups[n - 2000].0.clone();
            if let Some(t) = ask::name(a().main, "폴더 묶음", "묶음의 새 이름입니다.", &now, a().f.body) { a().groups[n - 2000].0 = t; a().save() }
        }
        n => { a().groups.remove(n - 3000); a().save() }
    }
}

fn menu_side(under: Option<RECT>) {
    let m = Menu::new();
    m.off("작업 폴더 — 누르면 뺍니다");
    for (i, r) in a().roots.iter().enumerate() { m.add(100 + i, r); }
    let here = a().here();
    let real = std::path::Path::new(&here).is_absolute();
    if real && !a().roots.iter().any(|r| same(r, &here)) { m.add(1, &format!("더하기: {here}")); }
    m.line().off("읽지 않는 폴더 — 누르면 뺍니다");
    for (i, r) in a().skips.iter().enumerate() { m.add(500 + i, r); }
    if real && !a().skips.iter().any(|r| same(r, &here)) { m.add(2, &format!("이 폴더는 읽지 않기: {here}")); }
    match m.ask(under) {
        0 => return,
        1 => a().roots.push(here),
        2 => a().skips.push(here),
        n @ 100..=499 => { a().roots.remove(n - 100); }
        n => { a().skips.remove(n - 500); }
    }
    a().save();
    start_recent();
}

fn menu_row(i: usize) {
    let Some(recent::Row::File(f, _)) = a().rows.get(i) else { return click_row(i, false) };
    let f = f.clone();
    let (file, dir) = (f.to_string_lossy().into_owned(), f.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default());
    let m = Menu::new();
    m.add(1, "폴더 열기").add(2, "폴더를 새 탭으로 열기").add(3, "파일 열기").add(4, "경로 복사").line().add(5, "이 폴더는 앞으로 보지 않기");
    match m.ask(None) {
        1 => open_file(&f, false),
        2 => new_tab(a().active, &dir, true),
        3 => unsafe { ShellExecuteW(a().main, null(), wide(&file).as_ptr(), null(), wide(&dir).as_ptr(), SW_SHOWNORMAL); },
        4 => copy_text(&file),
        5 => { a().skips.push(dir); a().save(); start_recent() }
        _ => {}
    }
}
fn copy_text(s: &str) {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    unsafe {
        let t = wide(s);
        if OpenClipboard(a().main) == 0 { return }
        EmptyClipboard();
        let g = GlobalAlloc(GMEM_MOVEABLE, t.len() * 2);
        std::ptr::copy_nonoverlapping(t.as_ptr(), GlobalLock(g) as *mut u16, t.len());
        GlobalUnlock(g);
        if SetClipboardData(13, g).is_null() { GlobalFree(g); }
        CloseClipboard();
    }
}

fn menu_tab(p: usize, i: usize) {
    let path = a().panes[p].tabs[i].path.clone();
    let m = Menu::new();
    m.add(1, "탭 닫기\tCtrl+W").add(2, "다른 탭 모두 닫기").add(3, "같은 폴더를 새 탭으로");
    if !a().closed.is_empty() { m.add(4, "닫은 탭 다시 열기\tCtrl+Shift+T"); }
    m.line();
    if a().starred(&path).is_none() { m.add(5, "즐겨찾기에 더하기"); }
    m.add(6, "경로 복사");
    match m.ask(None) {
        1 => close_tab(p, i),
        2 => for k in (0..a().panes[p].tabs.len()).rev() { if k != i { close_tab(p, k) } },
        3 => { pick_tab(p, i); new_tab(p, &path, true) }
        4 => reopen(),
        5 => a().add_favorite(&path, None),
        6 => copy_text(&path),
        _ => {}
    }
}

/// 파일을 크게 볼지, 작게 볼지, 목록으로 볼지와 정렬.
fn menu_look(p: usize, under: Option<RECT>) {
    let Some((_, now)) = a().tab(p).view.as_ref().and_then(|v| v.look()) else { return };
    let m = Menu::new();
    let tick = |id: u32| unsafe { CheckMenuItem(m.0, id, MF_CHECKED); };
    m.off("보기");
    for (i, (n, mode, size)) in view::VIEWS.iter().enumerate() {
        m.add(1 + i, &format!("{n}\tCtrl+Shift+{}", i + 1));
        if now.mode == *mode && (now.size == *size || *mode != view::VIEWS[0].1) { tick(1 + i as u32) }
    }
    m.line().off("정렬");
    for (i, (n, pid, _)) in view::SORTS.iter().enumerate() {
        m.add(20 + i, n);
        if now.sorted_by(*pid) { tick(20 + i as u32) }
    }
    m.line().add(30, "오름차순 — 가나다순, 오래된 것부터").add(31, "내림차순 — 새것부터, 큰 것부터");
    tick(30 + now.down as u32);
    match m.ask(under) {
        0 => {}
        n @ 1..=8 => { let (_, mode, size) = view::VIEWS[n - 1]; set_view(p, |l| view::Look { mode, size, ..l }) }
        n @ 20..=24 => { let (_, pid, down) = view::SORTS[n - 20]; set_view(p, |l| if l.sorted_by(pid) { l } else { l.sort(pid, down) }) }
        n => set_view(p, |l| view::Look { down: n == 31, ..l }),
    }
}

/// 탭이 많아 다 보이지 않을 때 모두 보여 고르게 한다.
fn menu_tabs(p: usize, under: Option<RECT>) {
    let m = Menu::new();
    for (i, t) in a().panes[p].tabs.iter().enumerate() { m.add(1 + i, &format!("{}{}", if i == a().panes[p].on { "✓ " } else { "    " }, t.name)); }
    match m.ask(under) { 0 => {} i => pick_tab(p, i - 1) }
}

fn menu_more(under: Option<RECT>) {
    let m = Menu::new();
    let keys = Menu::new();
    for s in ["새 탭\tCtrl+T", "탭 닫기 / 다시 열기\tCtrl+W / Ctrl+Shift+T", "다음 탭\tCtrl+Tab", "다음 창\tF6", "창 나누기 1·2·4\tCtrl+1 / 2 / 4", "즐겨찾기 열기\tAlt+1~9", "주소 적기\tCtrl+L", "뒤로 / 앞으로 / 위로\tAlt+← / → / ↑", "새 폴더\tCtrl+Shift+N", "되돌리기\tCtrl+Z", "폴더를 새 탭으로\t가운데 단추"] { keys.add(0, s); }
    m.sub("글쇠", keys);
    if a().failed_save { m.off("설정을 저장하지 못했습니다(쓸 수 없는 폴더)"); }
    m.line();
    m.add(9, &match a().update.waiting(&KIT) { Some(v) => format!("정보 — 새 버전 {v} 있음…"), None => "정보…".into() });
    if m.ask(under) == 9 { about_box() }
}
fn about_box() {
    let r = about::show(a().main, about::About {
        app: KIT,
        what: "한 창에서 폴더를 넷까지 나란히 여는 파일 관리자.",
        license: include_str!("../LICENSE"),
        parts: "함께 든 부품\n\nwindows, windows-sys — Microsoft\nMIT 또는 Apache 2.0\n\n파일 목록은 윈도우에 든 탐색기 부품을 씁니다.",
        saved: a().update.clone(),
        found: a().news.clone(),
    });
    (a().update, a().news) = (r.saved, r.found);
    a().title();
    a().save();
    if r.replaced {
        match update::restart(&[]) {
            Ok(()) => unsafe { PostMessageW(a().main, WM_CLOSE, 0, 0); },
            Err(_) => say("새 버전으로 바꿨습니다. 프로그램을 닫았다가 다시 열어 주세요."),
        }
    }
}

// ---- 누르기 ----
fn click(h: Hit) {
    let new = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let under = a().hit_rect(&h);
    match h {
        Hit::Fav(i) => if let Some(f) = a().favorites.get(i) {
            let path = f.path.clone();
            if new { new_tab(a().active, &path, true) } else { open_or_say(a().active, &path) }
        },
        Hit::FavMore => {
            let shown = a().hits.iter().filter(|h| matches!(h.1, Hit::Fav(_))).count();
            let m = Menu::new();
            for (i, f) in a().favorites.iter().enumerate().skip(shown) { m.add(1 + i, &f.name); }
            match m.ask(under) { 0 => {} i => { let path = a().favorites[i - 1].path.clone(); open_or_say(a().active, &path) } }
        }
        Hit::Groups => menu_groups(under),
        Hit::Recent => show_side(!a().side),
        Hit::Split(n) => set_split(n),
        Hit::More => menu_more(under),
        Hit::TabClose(p, i) => close_tab(p, i),
        Hit::Look(p) => { activate(p); menu_look(p, under) }
        Hit::TabMore(p) => { activate(p); menu_tabs(p, under) }
        Hit::TabNew(p) => { activate(p); new_tab(p, view::MY_PC, true) }
        Hit::Back(p) => { activate(p); step(p, -1) }
        Hit::Forward(p) => { activate(p); step(p, 1) }
        Hit::Up(p) => { activate(p); up(p) }
        Hit::Refresh(p) => { activate(p); view::ask_again(); if a().tab(p).note.is_empty() { if let Some(v) = &a().tab(p).view { v.refresh() } } else { a().tab(p).note.clear(); layout() } }
        Hit::Crumb(p, to) => { activate(p); if new { new_tab(p, &to, true) } else { open(p, &to, None) } }
        Hit::Address(p) => edit_address(p),
        Hit::Star(p) => { let path = a().tab(p).path.clone(); match a().starred(&path) { Some(i) => a().drop_favorite(i), None => a().add_favorite(&path, None) } }
        Hit::SideGear => menu_side(under),
        Hit::SideClose => show_side(false),
        Hit::SideAdd => { let here = a().here(); if std::path::Path::new(&here).is_absolute() { a().roots.push(here); a().save(); start_recent() } else { say("먼저 작업 폴더를 열어 주세요.") } }
        Hit::Row(i) => click_row(i, new),
        _ => {}
    }
}
fn middle(h: Hit) {
    match h {
        Hit::Fav(i) => { let path = a().favorites[i].path.clone(); new_tab(a().active, &path, true) }
        Hit::Tab(p, i) | Hit::TabClose(p, i) => close_tab(p, i),
        Hit::Crumb(p, to) => { activate(p); new_tab(p, &to, true) }
        Hit::Row(i) => click_row(i, true),
        _ => {}
    }
}
fn right(h: Hit) {
    match h {
        Hit::Fav(i) => menu_favorite(i),
        Hit::Tab(p, i) | Hit::TabClose(p, i) => menu_tab(p, i),
        Hit::Row(i) => menu_row(i),
        Hit::FavBar => { let here = a().here(); let m = Menu::new(); m.add(1, "지금 폴더를 즐겨찾기에 더하기"); if m.ask(None) == 1 { a().add_favorite(&here, None) } }
        Hit::Address(p) | Hit::Crumb(p, _) => { let path = a().tab(p).path.clone(); let m = Menu::new(); m.add(1, "경로 복사").add(2, "주소 고치기"); match m.ask(None) { 1 => copy_text(&path), 2 => edit_address(p), _ => {} } }
        _ => {}
    }
}

/// 누를 수 있는 것의 설명. 그림만 있는 단추와 줄여 보인 이름에 쓴다.
fn hint(h: &Hit) -> String {
    match h {
        Hit::Split(1) => "나누지 않기 (Ctrl+1)".into(), Hit::Split(2) => "둘로 나누기 (Ctrl+2)".into(), Hit::Split(_) => "넷으로 나누기 (Ctrl+4)".into(),
        Hit::More => "더 보기".into(), Hit::TabNew(_) => "새 탭 (Ctrl+T)".into(), Hit::TabMore(_) => "탭 모두 보기".into(), Hit::Look(_) => "보기와 정렬 — 큰 아이콘·목록·자세히, 이름순·날짜순".into(), Hit::TabClose(..) => "탭 닫기 (Ctrl+W)".into(),
        Hit::Back(_) => "뒤로 (Alt+←)".into(), Hit::Forward(_) => "앞으로 (Alt+→)".into(), Hit::Up(_) => "위로 (Alt+↑)".into(), Hit::Refresh(_) => "새로 고침 (F5)".into(),
        Hit::Star(p) => { let t = a().tab(*p).path.clone(); if a().starred(&t).is_some() { "즐겨찾기에서 빼기".into() } else { "즐겨찾기에 더하기".into() } }
        Hit::Recent => "방금 바뀐 파일".into(), Hit::Groups => "폴더 묶음 열기·저장".into(), Hit::SideGear => "작업 폴더 정하기".into(), Hit::SideClose => "닫기".into(),
        Hit::Fav(i) => a().favorites.get(*i).map(|f| if *i < 9 { format!("{} (Alt+{})", f.path, i + 1) } else { f.path.clone() }).unwrap_or_default(),
        Hit::Tab(p, i) => a().panes[*p].tabs.get(*i).map(|t| if t.path.starts_with("::") { t.name.clone() } else { t.path.clone() }).unwrap_or_default(),
        Hit::Row(i) => match a().rows.get(*i) { Some(recent::Row::File(f, _)) => f.to_string_lossy().into_owned(), _ => String::new() },
        _ => String::new(),
    }
}
fn set_hover(h: Option<Hit>) {
    if a().hover == h { return }
    unsafe {
        for h in [&a().hover, &h].into_iter().flatten() {
            // 탭의 닫기 단추는 탭과 함께 그려진다.
            let h = match h { Hit::TabClose(p, i) => &Hit::Tab(*p, *i), h => h };
            if let Some(r) = a().hit_rect(h) { InvalidateRect(a().main, &r, 0); }
        }
        let mut t: TTTOOLINFOW = std::mem::zeroed();
        t.cbSize = size_of::<TTTOOLINFOW>() as u32;
        t.hwnd = a().main;
        t.uFlags = TTF_SUBCLASS;
        SendMessageW(a().tip, TTM_DELTOOLW, 0, &t as *const _ as isize);
        if let Some((s, r)) = h.as_ref().and_then(|h| Some((hint(h), a().hit_rect(h)?))).filter(|s| !s.0.is_empty()) {
            let mut s = wide(&s);
            (t.rect, t.lpszText) = (r, s.as_mut_ptr());
            SendMessageW(a().tip, TTM_ADDTOOLW, 0, &t as *const _ as isize);
        }
    }
    a().hover = h;
}

fn moved(x: i32, y: i32) {
    a().mouse = (x, y);
    let Some((h, px, py)) = a().press.clone() else { return set_hover(a().hit(x, y)) };
    match h {
        Hit::SplitX | Hit::SplitY | Hit::SplitBoth => {
            let f = a().field();
            let at = |v: i32, l: i32, r: i32| ((v - l) as f64 / (r - l).max(1) as f64).clamp(0.15, 0.85);
            if h != Hit::SplitY { a().ratio.0 = at(x, f.left, f.right) }
            if h != Hit::SplitX { a().ratio.1 = at(y, f.top, f.bottom) }
            layout();
            unsafe { UpdateWindow(a().main); }
        }
        Hit::Tab(..) | Hit::Fav(_) => {
            if (x - px).abs().max((y - py).abs()) > a().s(8) { a().dragging = true }
            if a().dragging { a().redraw() }
        }
        _ => {}
    }
}
fn released(x: i32, y: i32) {
    let (Some((h, ..)), dragging) = (a().press.take(), std::mem::take(&mut a().dragging)) else { unsafe { if GetCapture() == a().main { ReleaseCapture(); } } return };
    unsafe { ReleaseCapture(); }
    a().redraw();
    if dragging {
        let slot = paint::drop_slot(&h, x, y, &a().hits).map(|s| s.1);
        match (h, slot) {
            (Hit::Tab(p, i), Some((q, at))) => if p != q { move_tab((p, i), q, at) } else { let at = if at > i { at - 1 } else { at }; if at != i { move_tab((p, i), q, at) } },
            (Hit::Fav(i), Some((_, at))) if i < a().favorites.len() => {
                let f = a().favorites.remove(i);
                let at = if at > i { at - 1 } else { at }.min(a().favorites.len());
                a().favorites.insert(at, f);
                a().touch();
            }
            _ => {}
        }
        return;
    }
    match h {
        Hit::SplitX | Hit::SplitY | Hit::SplitBoth => a().touch(),
        Hit::Tab(..) => {}
        h => if a().hit(x, y).as_ref() == Some(&h) { click(h) },
    }
}

// ---- 끌어다 놓기 ----
struct Drops;
fn client(x: i32, y: i32) -> (i32, i32) { let mut p = POINT { x, y }; unsafe { ScreenToClient(a().main, &mut p); } (p.x, p.y) }
impl view::Target for Drops {
    fn over(&self, folders: &[String], x: i32, y: i32) -> bool {
        let (x, y) = client(x, y);
        let h = a().hit(x, y);
        // 끌고 온 채 탭 위에 잠깐 머물면 그 탭을 앞으로 가져온다. 그대로 목록까지 끌고 가 놓을 수 있다.
        let tab = match h { Some(Hit::Tab(p, i) | Hit::TabClose(p, i)) if a().panes[p].on != i => Some((p, i)), _ => None };
        if a().held != tab { a().held = tab; unsafe { if tab.is_some() { SetTimer(a().main, T_HOLD, 500, None); } else { KillTimer(a().main, T_HOLD); } } }
        let ok = !folders.is_empty() && matches!(h, Some(Hit::FavBar | Hit::Fav(_) | Hit::FavMore));
        if a().drop_on != ok { a().drop_on = ok; a().redraw() }
        ok
    }
    fn put(&self, folders: Vec<String>, x: i32, y: i32) {
        let (x, y) = client(x, y);
        let at = match a().hit(x, y) { Some(Hit::Fav(i)) => Some(i), _ => None };
        for (k, f) in folders.iter().enumerate() { a().add_favorite(f, at.map(|i| i + k)) }
    }
    fn leave(&self) { a().held = None; unsafe { KillTimer(a().main, T_HOLD); } if a().drop_on { a().drop_on = false; a().redraw() } }
}

// ---- 글쇠와 목록 안의 마우스 ----
fn class_of(h: HWND) -> String { let mut b = [0u16; 32]; let n = unsafe { GetClassNameW(h, b.as_mut_ptr(), 32) } as usize; String::from_utf16_lossy(&b[..n]) }
fn pane_of(h: HWND) -> Option<usize> {
    (0..a().split).find(|p| { let q = &a().panes[*p]; q.tabs.get(q.on).and_then(|t| t.view.as_ref()).is_some_and(|v| unsafe { v.hwnd == h || IsChild(v.hwnd, h) != 0 }) })
}

/// 창에 보내기 전에 먼저 본다. 처리했으면 참.
fn before(m: &MSG) -> bool {
    let down = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
    // 목록이 새로 만들어지는 사이에 누른 글쇠는 본 창으로 온다. 목록으로 넘긴다.
    if matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) && m.hwnd == a().main && a().editing.is_none() {
        focus(a().active);
        let h = unsafe { GetFocus() };
        if !h.is_null() && h != m.hwnd { unsafe { PostMessageW(h, m.message, m.wParam, m.lParam); } return true }
    }
    // 다 열린 목록이 스스로 글쇠를 가져갔을 수 있다. 파란 표시가 있는 창으로 돌려놓고 그쪽에 준다.
    if matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN) && a().editing.is_none() && pane_of(m.hwnd).is_some_and(|p| p != a().active) {
        focus(a().active);
        let h = unsafe { GetFocus() };
        if pane_of(h) == Some(a().active) { unsafe { PostMessageW(h, m.message, m.wParam, m.lParam); } }
        return true;
    }
    match m.message {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN => {
            if a().editing.is_some() && m.hwnd != a().edit && class_of(m.hwnd) != "Edit" && class_of(unsafe { GetAncestor(m.hwnd, GA_ROOT) }) != "Auto-Suggest Dropdown" { end_edit(false) }
            let Some(p) = pane_of(m.hwnd) else { return false };
            activate(p);
            m.message == WM_MBUTTONDOWN
        }
        WM_MBUTTONUP => {
            let Some(p) = pane_of(m.hwnd) else { return false };
            // 목록에서 가운데 단추 — 그것을 고른 뒤 폴더면 새 탭으로 연다.
            // 이미 고른 것을 다시 누르면 이름 고치기가 열리므로 먼저 푼다.
            if let Some(v) = &a().tab(p).view { v.select_none() }
            unsafe { SendMessageW(m.hwnd, WM_LBUTTONDOWN, 1, m.lParam); SendMessageW(m.hwnd, WM_LBUTTONUP, 0, m.lParam); }
            let got = a().tab(p).view.as_ref().map(|v| v.selected()).unwrap_or_default();
            if let [(path, true)] = got.as_slice() { new_tab(p, path, false) }
            true
        }
        WM_XBUTTONDOWN => true,
        WM_XBUTTONUP => {
            let mut p = m.pt;
            unsafe { ScreenToClient(a().main, &mut p); }
            let p = (0..a().split).find(|i| inside(&a().pane_rect(*i), p.x, p.y)).unwrap_or(a().active);
            activate(p);
            step(p, if m.wParam >> 16 == 1 { -1 } else { 1 });
            true
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let (k, ctrl, shift, alt) = (m.wParam as u16, down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
            if a().editing.is_some() && m.hwnd == a().edit {
                match k { VK_RETURN => { end_edit(true); return true } VK_ESCAPE => { end_edit(false); return true } _ => {} }
            }
            let p = a().active;
            let typing = class_of(m.hwnd) == "Edit";
            let done = match (ctrl, shift, alt, k) {
                (true, false, false, 0x54) => { new_tab(p, view::MY_PC, true); true }
                (true, false, false, 0x57) => { let i = a().panes[p].on; close_tab(p, i); true }
                (true, true, false, 0x54) => { reopen(); true }
                (true, _, false, VK_TAB) => { let n = a().panes[p].tabs.len(); let i = a().panes[p].on; pick_tab(p, if shift { i + n - 1 } else { i + 1 } % n); true }
                (true, false, false, 0x31 | 0x32 | 0x34) => { set_split((k - 0x30) as usize); true }
                (true, false, false, 0x4C) | (false, false, true, 0x44) | (false, false, false, VK_F4) => { edit_address(p); true }
                (false, _, false, VK_F6) => { let n = a().split; let q = if shift { p + n - 1 } else { p + 1 } % n; end_edit(false); activate(q); focus(q); true }
                (false, false, true, 0x31..=0x39) => { let i = (k - 0x31) as usize; if let Some(f) = a().favorites.get(i) { let path = f.path.clone(); open_or_say(p, &path) } true }
                _ if typing => false,
                (false, false, true, VK_LEFT) => { step(p, -1); true }
                (false, false, true, VK_RIGHT) => { step(p, 1); true }
                (false, false, true, VK_UP) => { up(p); true }
                (false, false, false, VK_BACK) => { step(p, -1); true }
                (true, true, false, 0x4E) => { new_folder(p); true }
                (false, false, false, VK_F5) => { click(Hit::Refresh(p)); true }
                _ => false,
            };
            done || pane_of(m.hwnd).is_some_and(|p| a().tab(p).view.as_ref().is_some_and(|v| v.key(m)))
        }
        WM_CHAR | WM_KEYUP | WM_SYSKEYUP | WM_SYSCHAR => pane_of(m.hwnd).is_some_and(|p| a().tab(p).view.as_ref().is_some_and(|v| v.key(m))),
        _ => false,
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if !ready() || a().main.is_null() { return DefWindowProcW(h, msg, wp, lp) }
    let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
    match msg {
        WM_PAINT => {
            let mut p = std::mem::zeroed();
            let dc = BeginPaint(h, &mut p);
            paint::paint(dc, p.rcPaint);
            EndPaint(h, &p);
        }
        WM_ERASEBKGND => return 1,
        view::WM_WENT => went(),
        recent::WM_RECENT => fill_recent(),
        WM_NEWS => if let Some(r) = about::daily_found() { a().update.learn(&r); a().news = r; a().title(); a().touch() },
        WM_SIZE if wp as u32 != SIZE_MINIMIZED => { end_edit(false); layout(); scroll_by(0); a().touch() }
        WM_MOVE => a().touch(),
        WM_GETMINMAXINFO => { let m = &mut *(lp as *mut MINMAXINFO); (m.ptMinTrackSize.x, m.ptMinTrackSize.y) = (a().s(560), a().s(360)); }
        WM_DPICHANGED => {
            let old = a().f;
            a().f = draw::Fonts::new((wp & 0xFFFF) as i32);
            SendMessageW(a().edit, WM_SETFONT, a().f.body as usize, 1);
            old.free();
            let r = &*(lp as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            layout();
        }
        WM_TIMER => match wp {
            T_PICK => try_pick(),
            T_SAVE => a().save(),
            T_CLOCK => a().redraw_side(),
            T_HOLD => { KillTimer(h, T_HOLD); if let Some((p, i)) = a().held.take() { pick_tab(p, i) } }
            _ => return DefWindowProcW(h, msg, wp, lp),
        },
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let Some(t) = a().hit(x, y) else { return 0 };
            SetCapture(h);
            if msg == WM_LBUTTONDBLCLK && matches!(t, Hit::Tabs(_)) { ReleaseCapture(); click(match t { Hit::Tabs(p) => Hit::TabNew(p), t => t }); return 0 }
            if msg == WM_LBUTTONDBLCLK && matches!(t, Hit::SplitX | Hit::SplitY | Hit::SplitBoth) { ReleaseCapture(); a().ratio = (0.5, 0.5); layout(); a().touch(); return 0 }
            // 처음 여는 탭이면 여는 동안 단추를 떼는 일까지 끝날 수 있어 먼저 적어 둔다.
            a().press = Some((t.clone(), x, y));
            if let Hit::Tab(p, i) = t { pick_tab(p, i) }
        }
        WM_MOUSEMOVE => {
            moved(x, y);
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
        }
        WM_MOUSELEAVE => set_hover(None),
        WM_LBUTTONUP => released(x, y),
        WM_CAPTURECHANGED => if lp as HWND != h { a().press = None; if std::mem::take(&mut a().dragging) { a().redraw() } },
        WM_MBUTTONUP => if let Some(t) = a().hit(x, y) { middle(t) },
        WM_RBUTTONUP => if let Some(t) = a().hit(x, y) { right(t) },
        WM_MOUSEWHEEL => {
            let (x, y) = client(x, y);
            if a().side && inside(&a().side_rect(), x, y) { scroll_by(-((wp >> 16) as i16 as i32) * row_h() * 3 / 120); moved(x, y) }
        }
        WM_SETCURSOR if (lp & 0xFFFF) as u32 == HTCLIENT && wp as HWND == h => {
            let c = match a().press.as_ref().map(|p| &p.0).or(a().hover.as_ref()) { Some(Hit::SplitX) => IDC_SIZEWE, Some(Hit::SplitY) => IDC_SIZENS, Some(Hit::SplitBoth) => IDC_SIZEALL, _ => IDC_ARROW };
            SetCursor(LoadCursorW(null_mut(), c));
            return 1;
        }
        WM_CTLCOLOREDIT => { if let Some(r) = ask::color(msg, wp as HDC) { return r } }
        // 누르거나 글쇠로 옮긴 것이면 이미 끝내 두었다. 다 열린 목록이 스스로 가져간 것이면 주소 막대로 돌려준다.
        WM_COMMAND if lp as HWND == a().edit && (wp >> 16) as u32 == EN_KILLFOCUS => if a().editing.is_some() {
            if IsChild(h, GetFocus()) != 0 { PostMessageW(h, WM_BACK, 0, 0); } else { end_edit(false) }
        },
        WM_BACK => if a().editing.is_some() { SetFocus(a().edit); },
        WM_COMMAND if wp & 0xFFFF == MORE => menu_more(a().hit_rect(&Hit::More)),
        WM_SETFOCUS => if a().split > 0 { focus(a().active) },
        WM_COPYDATA => {
            let c = &*(lp as *const COPYDATASTRUCT);
            if c.dwData != 1 || c.lpData.is_null() { return 0 }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(c.lpData as *const u16, c.cbData as usize / 2));
            if IsIconic(h) != 0 { ShowWindow(h, SW_RESTORE); }
            SetForegroundWindow(h);
            // 부탁한 쪽을 오래 붙잡지 않게 답부터 한다.
            ReplyMessage(1);
            if !s.is_empty() { visit(&s) }
            return 1;
        }
        WM_QUERYENDSESSION => { a().save(); return 1 }
        // 폴더를 여는 도중이면 다 연 뒤에 다시 부른다. 지금 없애면 여는 쪽이 없어진 창을 만진다.
        WM_CLOSE if a().opening > 0 => { a().closing = true; ShowWindow(h, SW_HIDE); }
        WM_CLOSE => {
            a().save();
            if a().failed_save { say(&format!("설정을 저장하지 못했습니다. 이번에 바꾼 즐겨찾기와 화면은 남지 않습니다.\n\n{}\n\n디스크가 꽉 찼거나 쓸 수 없는 폴더일 수 있습니다.", settings::file().display())) }
            ShowWindow(h, SW_HIDE);
            a().recent = None;
            RevokeDrop(h);
            for p in std::mem::take(&mut a().panes) { drop(p) }
            // 남은 메시지가 빈 창 목록을 건드리지 않게 상태도 비운다.
            a().split = 0;
            a().round += 1;
            DestroyWindow(h);
        }
        WM_DESTROY => { a().main = null_mut(); PostQuitMessage(0) }
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    0
}
#[allow(non_snake_case)]
unsafe fn RevokeDrop(h: HWND) { windows_sys::Win32::System::Ole::RevokeDragDrop(h); }

/// 이미 켜져 있으면 그 창에 폴더를 넘기고 참. 설정 파일이 같은 것끼리만 하나로 친다.
unsafe fn handed_over(path: &str) -> bool {
    let key = settings::file().to_string_lossy().to_lowercase().encode_utf16().fold(0xcbf29ce484222325u64, |h, c| (h ^ c as u64).wrapping_mul(0x100000001b3));
    let name = wide(&format!("Local\\FourFolder-{key:016x}"));
    CreateMutexW(null(), 0, name.as_ptr()); // 프로그램이 끝날 때까지 들고 있는다
    let already = GetLastError() == ERROR_ALREADY_EXISTS;
    MARK = name.clone(); // 어느 경우에 켜지든 표를 붙여, 다음에 켜는 것이 찾을 수 있게 한다
    if !already { return false }
    let t: Vec<u16> = path.encode_utf16().collect();
    let c = COPYDATASTRUCT { dwData: 1, cbData: t.len() as u32 * 2, lpData: t.as_ptr() as _ };
    // 앞의 것이 막 켜지는 중일 수 있어 잠깐 기다린다.
    for _ in 0..40 {
        let mut h = null_mut();
        loop {
            h = FindWindowExW(null_mut(), h, CLASS, null());
            if h.is_null() { break }
            if !GetPropW(h, name.as_ptr()).is_null() {
                let mut id = 0;
                GetWindowThreadProcessId(h, &mut id);
                AllowSetForegroundWindow(id);
                let mut r = 0;
                if SendMessageTimeoutW(h, WM_COPYDATA, 0, &c as *const _ as isize, SMTO_ABORTIFHUNG, 5000, &mut r) == 0 {
                    // 둘이 함께 켜지면 설정을 서로 덮어쓴다.
                    MessageBoxW(null_mut(), w!("이미 켜져 있는 4폴더 탐색기가 응답하지 않습니다.\n\n잠시 뒤에 다시 켜 보세요. 계속 그러면 작업 관리자에서 FourFolder 를 끝낸 뒤 켜세요."), w!("4폴더 탐색기"), MB_OK);
                }
                return true;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}
static mut MARK: Vec<u16> = Vec::new();

/// 저장된 위치와 크기로. 배율이 다른 모니터로 옮겨지면 그때 온 배율 알림이 크기를 한 번 더 바꾸므로 두 번 놓는다.
unsafe fn put_window(h: HWND, r: RECT) {
    let mut p: WINDOWPLACEMENT = std::mem::zeroed();
    p.length = size_of::<WINDOWPLACEMENT>() as u32;
    (p.rcNormalPosition, p.showCmd) = (r, SW_HIDE as u32);
    SetWindowPlacement(h, &p);
    SetWindowPlacement(h, &p);
}

fn main() {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    update::after(&mut args);
    let first = args.first().map(|s| std::path::absolute(s).unwrap_or(s.into()).to_string_lossy().into_owned()).unwrap_or_default();
    unsafe {
        if handed_over(&first) { return }
        view::start_ole();
        draw::start();
        view::dark_app();
        let busy = view::Busy::new();
        let inst = GetModuleHandleW(null());
        let c = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: inst, hCursor: LoadCursorW(null_mut(), IDC_ARROW), hIcon: LoadIconW(inst, 1 as _), lpszClassName: CLASS, ..std::mem::zeroed() };
        RegisterClassW(&c);
        let i = INITCOMMONCONTROLSEX { dwSize: 8, dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES };
        InitCommonControlsEx(&i);

        let (s, note) = match settings::load() { Ok(s) => s, Err(e) => { MessageBoxW(null_mut(), wide(&e).as_ptr(), w!("4폴더 탐색기"), MB_OK); return } };
        let h = CreateWindowExW(0, CLASS, w!("4폴더 탐색기"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, null_mut(), null_mut(), inst, null());
        DwmSetWindowAttribute(h, 20, &1i32 as *const _ as _, 4);
        DwmSetWindowAttribute(h, 35, &draw::bgr(draw::BACK) as *const _ as _, 4); // 제목 표시줄을 바탕과 같은 색으로(윈도우 11)
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let f = draw::Fonts::new(dpi);
        let edit = CreateWindowExW(0, w!("EDIT"), null(), WS_CHILD | ES_AUTOHSCROLL as u32, 0, 0, 10, 10, h, 500 as _, inst, null());
        SendMessageW(edit, WM_SETFONT, f.body as usize, 1);
        SHAutoComplete(edit, SHACF_FILESYS_DIRS | SHACF_AUTOSUGGEST_FORCE_ON | SHACF_AUTOAPPEND_FORCE_OFF);
        let tip = CreateWindowExW(WS_EX_TOPMOST, w!("tooltips_class32"), null(), WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP, 0, 0, 0, 0, h, null_mut(), inst, null());
        SetWindowTheme(tip, w!("DarkMode_Explorer"), null());
        SendMessageW(tip, TTM_SETMAXTIPWIDTH, 0, 900);
        APP = Box::into_raw(Box::new(App {
            main: h, edit, tip, f, panes: (0..4).map(|_| Pane::default()).collect(), split: s.screen.split, active: s.screen.active, ratio: s.ratio,
            favorites: vec![], groups: s.groups, before: None, side: s.recent, roots: s.roots, skips: s.skips, recent: None, rows: vec![], scanning: false, unfold: vec![], scroll: 0,
            hits: vec![], hover: None, press: None, dragging: false, mouse: (0, 0), editing: None, held: None, drop_on: false, closed: vec![], looks: s.looks, downloads: view::downloads(),
            update: s.update, news: None, next: 0, place: s.place, saved: String::new(), failed_save: false, round: 0, opening: 0, closing: false,
        }));
        a().favorites = s.favorites.into_iter().map(|(name, path)| Favorite { icon: view::icon_of(&path), name, path }).collect();
        if let Some([x, y, w, k, max]) = s.place {
            // 창을 두었던 모니터가 없어졌으면 보이는 곳에 연다.
            let r = RECT { left: x, top: y, right: x + w.max(300), bottom: y + k.max(200) };
            if !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null() {
                put_window(h, r);
                if max != 0 { a().place = s.place }
            }
        } else { SetWindowPos(h, null_mut(), 0, 0, a().s(1200), a().s(780), SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE); }
        #[allow(static_mut_refs)]
        SetPropW(h, MARK.as_ptr(), 1 as _);
        // 앞으로 나오지 않게 켠 것(시험)은 그대로 따른다.
        let mut si = std::mem::zeroed();
        windows_sys::Win32::System::Threading::GetStartupInfoW(&mut si);
        let quiet = si.dwFlags & 1 != 0 && matches!(si.wShowWindow as i32, SW_SHOWNOACTIVATE | SW_SHOWMINNOACTIVE);
        ShowWindow(h, if quiet { si.wShowWindow as i32 } else if s.place.is_some_and(|p| p[4] != 0) { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL });
        UpdateWindow(h);
        view::accept_drops(h, Box::new(Drops));
        set_screen(&s.screen);
        if let Some(n) = note { say(&n) }
        if !first.is_empty() { visit(&first) }
        start_recent();
        KIT.clean();
        if a().update.due(settings::test()) { about::daily(KIT, h, WM_NEWS) }

        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if !before(&m) { TranslateMessage(&m); DispatchMessageW(&m); }
        }
        // 뒤에서 도는 복사·옮기기가 끝날 때까지 창 없이 기다린다.
        while busy.working() {
            MsgWaitForMultipleObjects(0, null(), 0, 200, QS_ALLINPUT);
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { TranslateMessage(&m); DispatchMessageW(&m); }
        }
    }
}
