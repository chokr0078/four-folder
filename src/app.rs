//! 프로그램의 상태와 하는 일 — 탭, 이동, 즐겨찾기, 폴더 묶음, 저장.

use crate::draw::{self, wide, Fonts};
use crate::recent::{self, Recent};
use crate::settings::{self, Screen, Settings};
use crate::view::{self, Event, Look, View, MY_PC};
use crate::{ask, update};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// 이동한 뒤 파일을 고르는 때 / 바뀐 것을 저장하는 때 / 몇 분 전 글자를 고치는 때 / 끌고 온 채 탭 위에 머문 때.
pub const T_PICK: usize = 1;
pub const T_SAVE: usize = 2;
pub const T_CLOCK: usize = 3;
pub const T_HOLD: usize = 4;

/// 마우스로 누를 수 있는 곳.
#[derive(Clone, PartialEq, Debug)]
pub enum Hit {
    Fav(usize), FavMore, FavBar, Groups, Recent, Split(usize), More,
    Tab(usize, usize), TabClose(usize, usize), TabNew(usize), TabMore(usize), Tabs(usize),
    Back(usize), Forward(usize), Up(usize), Refresh(usize), Look(usize), Crumb(usize, String), Address(usize), Star(usize),
    SplitX, SplitY, SplitBoth,
    Side, SideGear, SideClose, SideAdd, Row(usize),
}

pub struct Tab {
    pub id: u64, pub path: String, pub name: String, pub icon: HICON, pub view: Option<View>,
    past: Vec<String>, at: usize,
    /// 뒤로·앞으로 가는 중인 차례.
    going: Option<usize>,
    /// 폴더가 열리면 고를 파일이나 폴더.
    pick: Option<String>, tries: u32,
    /// 고른 뒤 이름을 고친다(새 폴더).
    rename: bool,
    /// 처음 열 때 실패한 이유. 목록 대신 보인다.
    pub note: String,
}
impl Drop for Tab { fn drop(&mut self) { unsafe { DestroyIcon(self.icon); } } }

#[derive(Default)]
pub struct Pane { pub tabs: Vec<Tab>, pub on: usize, /** 탭이 많아 다 보이지 않을 때 맨 앞에 보이는 것. */ pub first: usize }
pub struct Favorite { pub name: String, pub path: String, pub icon: HICON }

pub struct App {
    pub main: HWND, pub edit: HWND, pub tip: HWND, pub f: Fonts,
    pub panes: Vec<Pane>, pub split: usize, pub active: usize, pub ratio: (f64, f64),
    pub favorites: Vec<Favorite>, pub groups: Vec<(String, Screen)>,
    /// 묶음을 열기 바로 앞의 화면.
    pub before: Option<Screen>,
    pub side: bool, pub roots: Vec<String>, pub skips: Vec<String>,
    pub recent: Option<Recent>, pub rows: Vec<recent::Row>, pub scanning: bool, pub unfold: Vec<PathBuf>, pub scroll: i32,
    pub hits: Vec<(RECT, Hit)>, pub hover: Option<Hit>, pub press: Option<(Hit, i32, i32)>, pub dragging: bool, pub mouse: (i32, i32),
    pub editing: Option<usize>, pub held: Option<(usize, usize)>, pub drop_on: bool,
    pub closed: Vec<(usize, String)>, pub looks: Vec<(String, Look)>, pub downloads: String,
    pub update: update::Saved, pub news: Option<update::Release>,
    pub next: u64, pub place: Option<[i32; 5]>, pub saved: String, pub failed_save: bool,
    /// 화면을 다시 맞춘 횟수 / 폴더를 여는 중인 수 / 여는 동안 닫으라는 말을 들었다.
    pub round: u64, pub opening: u32, pub closing: bool,
}

pub static mut APP: *mut App = null_mut();
/// 화면 일은 한 스레드에서만 한다. 윈도우 부품을 부르는 동안에는 이 참조를 들고 있지 않는다.
pub fn a() -> &'static mut App { unsafe { &mut *APP } }
pub fn ready() -> bool { unsafe { !APP.is_null() } }

pub fn same(a: &str, b: &str) -> bool { a.trim_end_matches('\\').to_lowercase() == b.trim_end_matches('\\').to_lowercase() }
fn icon_leaf(p: &str) -> String { p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p).to_string() }

/// 붙여 넣은 경로를 다듬는다 — 따옴표, `file:///`, `/` 로 적은 경로, `%이름%`.
pub fn clean(s: &str) -> String {
    let s = s.trim();
    // 적힌 그대로 있는 폴더면 다듬지 않는다. 이름 끝의 「」」나 `%` 도 이름이다.
    if Path::new(s).is_absolute() && !s.contains('/') && view::kind(s).is_some() { return s.into() }
    let s = s.trim_matches(['"', '\'', '`', '「', '」']).trim();
    let s = s.strip_prefix("file:///").map(unescape).unwrap_or_else(|| s.to_string());
    let b = s.as_bytes();
    let drive = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    let s = if drive || s.starts_with("//") { s.replace('/', "\\") } else { s };
    let s = if !s.contains('%') { s } else {
        unsafe {
            let mut o = vec![0u16; 4096];
            let n = windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW(wide(&s).as_ptr(), o.as_mut_ptr(), 4096) as usize;
            if n == 0 || n > 4096 { s } else { String::from_utf16_lossy(&o[..n - 1]) }
        }
    };
    if drive && s.len() == 2 { s + "\\" } else { s }
}
fn unescape(s: &str) -> String {
    let (b, mut o, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => { o.push(v); i += 3 }
            (v, _) => { o.push(v); i += 1 }
        }
    }
    String::from_utf8_lossy(&o).into_owned()
}

pub fn say(s: &str) { unsafe { MessageBoxW(a().main, wide(s).as_ptr(), w!("4폴더 탐색기"), MB_OK); } }

impl App {
    pub fn s(&self, n: i32) -> i32 { n * self.f.dpi / 96 }
    pub fn client(&self) -> RECT { unsafe { let mut r = std::mem::zeroed(); GetClientRect(self.main, &mut r); r } }
    pub fn bar_h(&self) -> i32 { self.s(42) }
    pub fn tabs_h(&self) -> i32 { self.s(34) }
    pub fn nav_h(&self) -> i32 { self.s(40) }
    pub fn gap(&self) -> i32 { self.s(6) }
    pub fn side_rect(&self) -> RECT {
        let c = self.client();
        draw::rect(if self.side { (c.right - (c.right * 22 / 100).clamp(self.s(240), self.s(330))).max(c.right / 2) } else { c.right }, self.bar_h(), c.right, c.bottom)
    }
    /// 나눈 창들이 들어가는 곳.
    pub fn field(&self) -> RECT {
        let (c, g) = (self.client(), self.gap());
        draw::rect(g, self.bar_h(), (self.side_rect().left - g).max(g + 10), (c.bottom - g).max(self.bar_h() + 10))
    }
    /// 나누는 선의 가운데.
    pub fn cross(&self) -> (i32, i32) {
        let f = self.field();
        // 끝까지 끌어도 탭과 단추가 들어갈 너비는 남긴다.
        let at = |a: i32, b: i32, r: f64, least: i32| { let k = least.min((b - a) / 2); (a + ((b - a) as f64 * r) as i32).clamp(a + k, b - k) };
        (at(f.left, f.right, self.ratio.0, self.s(126)), at(f.top, f.bottom, self.ratio.1, self.s(110)))
    }
    pub fn pane_rect(&self, p: usize) -> RECT {
        let (mut r, (x, y), g) = (self.field(), self.cross(), self.gap() / 2);
        if self.split >= 2 { if p % 2 == 0 { r.right = x - g } else { r.left = x + g } }
        if self.split == 4 { if p < 2 { r.bottom = y - g } else { r.top = y + g } }
        r
    }
    pub fn view_rect(&self, p: usize) -> RECT {
        let mut r = self.pane_rect(p);
        r.top = (r.top + self.tabs_h() + self.nav_h()).min(r.bottom);
        r
    }
    pub fn tab(&mut self, p: usize) -> &mut Tab { let q = &mut self.panes[p]; &mut q.tabs[q.on] }
    pub fn here(&mut self) -> String { let p = self.active; self.tab(p).path.clone() }
    pub fn redraw(&self) { unsafe { InvalidateRect(self.main, null(), 0); } }
    pub fn redraw_side(&self) { unsafe { InvalidateRect(self.main, &self.side_rect(), 0); } }

    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> { self.hits.iter().rev().find(|h| draw::inside(&h.0, x, y)).map(|h| h.1.clone()) }
    pub fn hit_rect(&self, h: &Hit) -> Option<RECT> { self.hits.iter().rev().find(|i| i.1 == *h).map(|i| i.0) }

    pub fn title(&mut self) {
        let p = self.active;
        let name = if self.panes[p].tabs.is_empty() { String::new() } else { self.tab(p).name.clone() };
        let s = match &self.news { Some(r) => format!("{name} — 새 버전 {} 있음(오른쪽 위 ⋯ → 정보)", r.version), None => format!("{name} — 4폴더 탐색기") };
        unsafe { SetWindowTextW(self.main, wide(&s).as_ptr()); }
    }

    // ---- 저장 ----
    pub fn screen(&self) -> Screen {
        Screen { split: self.split, active: self.active, panes: self.panes.iter().map(|p| (p.on, p.tabs.iter().map(|t| t.path.clone()).collect())).collect() }
    }
    pub fn settings(&self) -> Settings {
        Settings {
            place: self.place, ratio: self.ratio, screen: self.screen(), favorites: self.favorites.iter().map(|f| (f.name.clone(), f.path.clone())).collect(),
            groups: self.groups.clone(), recent: self.side, roots: self.roots.clone(), skips: self.skips.clone(), looks: self.looks.clone(), update: self.update.clone(),
        }
    }
    /// 잠시 뒤 저장한다. 갑자기 꺼져도 조금 전 화면이 남는다.
    pub fn touch(&self) { unsafe { SetTimer(self.main, T_SAVE, 700, None); } }
    pub fn keep_place(&mut self) {
        unsafe {
            let mut w: WINDOWPLACEMENT = std::mem::zeroed();
            w.length = size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(self.main, &mut w) == 0 { return }
            let r = w.rcNormalPosition;
            self.place = Some([r.left, r.top, r.right - r.left, r.bottom - r.top, (w.showCmd == SW_SHOWMAXIMIZED as u32 || w.flags & WPF_RESTORETOMAXIMIZED != 0 && w.showCmd == SW_SHOWMINIMIZED as u32) as i32]);
        }
    }
    pub fn save(&mut self) {
        unsafe { KillTimer(self.main, T_SAVE); }
        self.keep_place();
        let now: Vec<_> = self.panes.iter().flat_map(|p| &p.tabs).filter_map(|t| t.view.as_ref().filter(|_| t.note.is_empty())?.look()).collect();
        for (path, look) in now { self.keep_look(path, look) }
        let s = self.settings();
        let t = settings::text(&s);
        if t == self.saved { return }
        if settings::save(&s) { self.saved = t; self.failed_save = false } else { self.failed_save = true }
    }

    /// 탭을 없애기 전에 보기 방식을 적어 둔다.
    fn keep_tab(&mut self, t: &Tab) {
        if let Some((path, look)) = t.view.as_ref().filter(|_| t.note.is_empty()).and_then(|v| v.look()) { self.keep_look(path, look) }
    }
    /// 보통 보기(자세히·이름순)와 다를 때만 적는다. 오래된 것부터 버린다.
    pub fn keep_look(&mut self, path: String, look: Look) {
        let old = self.looks.iter().position(|l| same(&l.0, &path));
        if old.is_some_and(|i| self.looks[i].1 == look) { return }
        if let Some(i) = old { self.looks.remove(i); }
        if look != Look::default() { self.looks.push((path, look)) }
        if self.looks.len() > 500 { self.looks.remove(0); }
    }

    pub fn add_favorite(&mut self, path: &str, at: Option<usize>) {
        if self.favorites.iter().any(|f| same(&f.path, path)) { return }
        let f = Favorite { name: view::name_of(path), path: path.into(), icon: view::icon_of(path) };
        let at = at.unwrap_or(self.favorites.len()).min(self.favorites.len());
        self.favorites.insert(at, f);
        self.touch();
        self.redraw();
    }
    pub fn drop_favorite(&mut self, i: usize) {
        if i < self.favorites.len() { unsafe { DestroyIcon(self.favorites.remove(i).icon); } }
        self.touch();
        self.redraw();
    }
    pub fn starred(&self, path: &str) -> Option<usize> { self.favorites.iter().position(|f| same(&f.path, path)) }

    fn make(&mut self, path: &str) -> Tab {
        self.next += 1;
        let name = if path.starts_with("::") { view::name_of(path) } else { icon_leaf(path) };
        Tab { id: self.next, path: path.into(), name, icon: null_mut(), view: None, past: vec![], at: 0, going: None, pick: None, tries: 0, rename: false, note: String::new() }
    }
    fn find(&self, id: u64) -> Option<(usize, usize)> { self.panes.iter().enumerate().find_map(|(p, q)| q.tabs.iter().position(|t| t.id == id).map(|i| (p, i))) }
}

#[cfg(test)]
pub fn tab_for_check(path: &str) -> Tab { a().make(path) }

// ---- 아래는 윈도우 부품을 부르는 일. 도중에 창 메시지가 돌 수 있어 그때마다 a() 를 새로 부른다. ----

/// 보이는 창마다 고른 탭의 목록을 띄우고 제 위치에 놓는다.
pub fn layout() {
    a().round += 1;
    let (n, round) = (a().split, a().round);
    if n == 0 { return } // 끝내는 중
    a().active = a().active.min(n - 1);
    for p in 0..n {
        if a().panes[p].tabs.is_empty() { let t = a().make(MY_PC); a().panes[p] = Pane { tabs: vec![t], ..Pane::default() } }
        if a().tab(p).view.is_none() && a().tab(p).note.is_empty() {
            let (id, r, main) = (a().tab(p).id, a().view_rect(p), a().main);
            let v = View::new(main, id, r);
            let Some((q, i)) = a().find(id) else { continue };
            a().panes[q].tabs[i].view = v;
            let path = a().panes[q].tabs[i].path.clone();
            show(id, &path);
            // 폴더를 여는 동안에도 마우스와 글쇠가 들어온다. 그 사이에 화면이 바뀌었으면 그쪽이 이미 끝까지 맞춰 두었다.
            if a().round != round { return }
        }
    }
    for p in 0..a().panes.len() {
        let r = if p < n { a().view_rect(p) } else { RECT::default() };
        let on = a().panes[p].on;
        for (i, t) in a().panes[p].tabs.iter().enumerate() {
            if let Some(v) = &t.view { v.place(r, p < n && i == on && t.note.is_empty()) }
        }
    }
    a().title();
    a().redraw();
}

/// 그 탭에 폴더를 연다. 열지 못하면 거짓.
fn show(id: u64, path: &str) -> bool {
    let Some((p, i)) = a().find(id) else { return false };
    let Some(go) = a().panes[p].tabs[i].view.as_ref().map(|v| v.go(path)) else { return false };
    let ok = browse(go);
    if !ok { failed(id, path) }
    ok
}
/// 폴더를 여는 일은 모두 이것으로 부른다. 여는 동안 들어온 「닫기」는 다 연 뒤에 한다.
fn browse(go: impl FnOnce() -> bool) -> bool {
    a().opening += 1;
    let ok = go();
    a().opening -= 1;
    if a().opening == 0 && a().closing { unsafe { PostMessageW(a().main, WM_CLOSE, 0, 0); } }
    ok
}

fn failed(id: u64, path: &str) {
    let Some((p, i)) = a().find(id) else { return };
    let t = &mut a().panes[p].tabs[i];
    t.going = None;
    t.pick = None;
    if t.past.is_empty() {
        // 다시 켰을 때 없어진 폴더. 탭은 남겨 어느 폴더였는지 보이게 한다.
        t.note = format!("이 폴더를 열 수 없습니다.\n{path}\n\n옮겼거나 지웠거나, 연결되지 않은 드라이브일 수 있습니다.\n위로 가기를 누르면 가까운 폴더로 갑니다.");
        t.view = None;
        a().redraw();
    } else { say(&format!("이 폴더를 열 수 없습니다.\n\n{path}")) }
}

/// 창 `p` 의 지금 탭에서 연다. `pick` 은 열고 나서 고를 파일.
pub fn open(p: usize, path: &str, pick: Option<String>) {
    let t = a().tab(p);
    let id = t.id;
    if t.note.is_empty() && t.view.is_some() && same(&t.path, path) {
        if pick.is_some() { t.pick = pick; t.tries = 0; unsafe { SetTimer(a().main, T_PICK, 30, None); } }
        if let Some(v) = &a().tab(p).view { v.focus() }
        return;
    }
    if !t.note.is_empty() || t.view.is_none() {
        (t.note, t.path, t.pick, t.tries) = (String::new(), path.into(), pick, 0);
        return layout();
    }
    (t.pick, t.tries) = (pick, 0);
    show(id, path);
}

pub fn new_tab(p: usize, path: &str, front: bool) {
    let mut t = a().make(path);
    t.icon = view::icon_of(path);
    let q = &mut a().panes[p];
    let at = if q.tabs.is_empty() { 0 } else { q.on + 1 };
    q.tabs.insert(at, t);
    if front || q.tabs.len() == 1 { q.on = at }
    a().touch();
    layout();
    if front { focus(p) }
}

pub fn close_tab(p: usize, i: usize) {
    if i >= a().panes[p].tabs.len() { return }
    let t = a().panes[p].tabs.remove(i);
    a().keep_tab(&t);
    a().closed.push((p, t.path.clone()));
    if a().closed.len() > 30 { a().closed.remove(0); }
    let q = &mut a().panes[p];
    if q.on > i || q.on >= q.tabs.len() { q.on = q.on.max(1) - 1 }
    drop(t);
    a().touch();
    layout();
    focus(a().active);
}
pub fn reopen() { if let Some((p, path)) = a().closed.pop() { let p = if p < a().split { p } else { a().active }; activate(p); new_tab(p, &path, true) } }

pub fn pick_tab(p: usize, i: usize) {
    if i >= a().panes[p].tabs.len() { return }
    a().panes[p].on = i;
    a().active = p;
    a().touch();
    layout();
    focus(p);
}
/// 탭을 같은 창의 다른 순서나 다른 창으로 옮긴다.
pub fn move_tab(from: (usize, usize), p: usize, at: usize) {
    if from.1 >= a().panes[from.0].tabs.len() { return }
    let t = a().panes[from.0].tabs.remove(from.1);
    let q = &mut a().panes[from.0];
    if q.on > from.1 || q.on >= q.tabs.len() { q.on = q.on.max(1) - 1 }
    let q = &mut a().panes[p];
    let at = at.min(q.tabs.len());
    q.tabs.insert(at, t);
    q.on = at;
    a().active = p;
    a().touch();
    layout();
    focus(p);
}

/// 쓰는 창을 바꾼다. 파란 표시와 글쇠를 받는 목록이 늘 같아야 지우기나 붙여넣기가 엉뚱한 창에 가지 않는다.
pub fn activate(p: usize) { if a().active != p && p < a().split { a().active = p; a().title(); a().touch(); a().redraw(); focus(p) } }
pub fn focus(p: usize) {
    if a().editing.is_some() { return }
    if let Some(v) = a().panes.get(p).and_then(|q| q.tabs.get(q.on)).and_then(|t| t.view.as_ref()) { v.focus() }
}

/// 뒤로 -1, 앞으로 1.
pub fn step(p: usize, by: isize) {
    let t = a().tab(p);
    let Some(to) = t.at.checked_add_signed(by).filter(|i| *i < t.past.len()) else { return };
    let (id, left, path) = (t.id, t.path.clone(), t.past[to].clone());
    (t.going, t.pick, t.tries) = (Some(to), below(&path, &left), 0);
    show(id, &path);
}
pub fn can_step(p: usize, by: isize) -> bool { let t = a().tab(p); t.at.checked_add_signed(by).is_some_and(|i| i < t.past.len()) }

/// `deep` 이 `top` 안에 있으면, `top` 에서 그리로 가는 첫 폴더. 위로 가거나 뒤로 갔을 때 있던 폴더를 골라 둔다.
fn below(top: &str, deep: &str) -> Option<String> {
    let rest = Path::new(deep).strip_prefix(top).ok()?;
    let first = rest.iter().next()?;
    Some(Path::new(top).join(first).to_string_lossy().into_owned())
}

pub fn up(p: usize) {
    let t = a().tab(p);
    if !t.note.is_empty() || t.view.is_none() {
        // 없어진 폴더에서는 남아 있는 가장 가까운 윗폴더로.
        let near = Path::new(&t.path).ancestors().skip(1).map(|q| q.to_string_lossy().into_owned()).find(|q| view::is_dir(q)).unwrap_or(MY_PC.into());
        return open(p, &near, None);
    }
    (t.pick, t.tries) = (Some(t.path.clone()), 0);
    let Some(go) = t.view.as_ref().map(|v| v.up()) else { return };
    let id = t.id;
    if browse(go) { return }
    let Some((p, i)) = a().find(id) else { return };
    if i != a().panes[p].on { return }
    // 아직 여는 중이면 탐색기 부품이 윗폴더를 모른다. 적힌 경로로 간다.
    let t = a().tab(p);
    t.pick = None;
    let from = t.path.clone();
    if let Some(q) = Path::new(&from).parent().filter(|q| view::is_dir(&q.to_string_lossy())) { open(p, &q.to_string_lossy(), Some(from.clone())) }
}

/// 탐색기 부품이 폴더를 다 열었다고 알려 왔다.
pub fn went() {
    for (id, e) in view::events() {
        if let Event::Left { path, look } = e { a().keep_look(path, look); continue }
        let Some((p, i)) = a().find(id) else { continue };
        let Event::Went { path, name } = e else {
            // 부르는 쪽이 이미 알렸으면 조용히.
            let t = &mut a().panes[p].tabs[i];
            t.going = None;
            t.pick = None;
            continue;
        };
        let icon = view::icon_of(&path);
        let t = &mut a().panes[p].tabs[i];
        match t.going.take() {
            Some(n) if t.past.get(n).is_some_and(|q| same(q, &path)) => t.at = n,
            _ if t.past.get(t.at).is_some_and(|q| same(q, &path)) => {}
            _ => { t.past.truncate(t.at + 1); t.past.push(path.clone()); t.at = t.past.len() - 1 }
        }
        unsafe { DestroyIcon(t.icon); }
        (t.path, t.name, t.icon) = (path, name, icon);
        let look = a().looks.iter().find(|l| same(&l.0, &a().panes[p].tabs[i].path)).map(|l| l.1.clone());
        if let Some(v) = &a().panes[p].tabs[i].view { view::dark(v.hwnd); 
            // 바꾼 적이 없는 폴더는 늘 보통 보기로. 윈도우가 폴더 내용을 보고 정렬을 바꿔 두는 때가 있다. 내 PC·다운로드 같은 특별한 폴더는 윈도우가 정한 대로 둔다.
            let want = look.or_else(|| { let q = &a().panes[p].tabs[i].path; (Path::new(q).is_absolute() && !same(q, &a().downloads)).then(Look::default) });
            if let Some(l) = want.filter(|l| v.look().is_none_or(|now| now.1 != *l)) { v.set_look(&l) }
        }
        let t = &mut a().panes[p].tabs[i];
        if t.pick.is_some() { t.tries = 0; unsafe { SetTimer(a().main, T_PICK, 30, None); } }
        if p == a().active && i == a().panes[p].on { focus(p) }
    }
    a().title();
    a().touch();
    a().redraw();
}

/// 목록이 뜨는 데 시간이 걸리므로 골라질 때까지 잠깐씩 다시 해 본다.
pub fn try_pick() {
    let mut left = false;
    let ids: Vec<u64> = a().panes.iter().flat_map(|p| &p.tabs).filter(|t| t.pick.is_some()).map(|t| t.id).collect();
    for id in ids {
        let Some((p, i)) = a().find(id) else { continue };
        let t = &mut a().panes[p].tabs[i];
        let Some(f) = t.pick.clone() else { continue };
        let edit = t.rename && Path::new(&t.path) == Path::new(&f).parent().unwrap_or(Path::new(""));
        t.tries += 1;
        let done = t.view.as_ref().is_none_or(|v| v.select(&f, edit)) || t.tries > 60;
        if let Some((p, i)) = a().find(id) { if done { let t = &mut a().panes[p].tabs[i]; t.pick = None; t.rename = false } else { left = true } }
    }
    if !left { unsafe { KillTimer(a().main, T_PICK); } }
}

/// 보기 방식이나 정렬을 바꾼다. 폴더마다 기억한다.
pub fn set_view(p: usize, change: impl FnOnce(Look) -> Look) {
    if let Some(v) = &a().tab(p).view { if let Some((_, l)) = v.look() { v.set_look(&change(l)) } }
    a().touch();
    focus(p);
}

/// 「새 폴더」를 만들고 이름을 고칠 수 있게 한다.
pub fn new_folder(p: usize) {
    let (id, dir) = (a().tab(p).id, a().tab(p).path.clone());
    if !Path::new(&dir).is_absolute() { return }
    let Some(made) = view::new_folder(a().main, &dir) else { return };
    let Some((p, i)) = a().find(id) else { return };
    let t = &mut a().panes[p].tabs[i];
    (t.pick, t.tries, t.rename) = (Some(made), 0, true);
    unsafe { SetTimer(a().main, T_PICK, 30, None); }
}

/// 적어 넣은 경로로 간다. 파일이면 그 폴더를 열고 파일을 고른다.
pub fn go_to(p: usize, text: &str) -> bool {
    let path = clean(text);
    if path.is_empty() { return false }
    let f = Path::new(&path);
    let what = view::kind(&path);
    if what == Some(false) {
        let Some(d) = f.parent() else { return false };
        open(p, &d.to_string_lossy(), Some(path.clone()));
        return true;
    }
    if f.is_absolute() && what != Some(true) { say(&format!("이 폴더를 찾을 수 없습니다.\n\n{path}")); return false }
    open(p, &path, None);
    true
}
/// 다른 곳(두 번째 실행)에서 부탁한 폴더를 연다. 이미 열려 있으면 그 탭을 보인다.
pub fn visit(text: &str) {
    let path = clean(text);
    let f = Path::new(&path);
    let (dir, pick) = if view::kind(&path) == Some(false) { (f.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(), Some(path.clone())) } else { (path.clone(), None) };
    if dir.is_empty() { return }
    if !dir.starts_with("::") && !view::is_dir(&dir) { return say(&format!("이 폴더를 찾을 수 없습니다.\n\n{path}")) }
    let there = (0..a().split).find_map(|p| a().panes[p].tabs.iter().position(|t| same(&t.path, &dir)).map(|i| (p, i)));
    match there { Some((p, i)) => pick_tab(p, i), None => new_tab(a().active, &dir, true) }
    if pick.is_some() { open(a().active, &dir, pick) }
}

pub fn set_split(n: usize) {
    if a().split == n { return }
    let old = a().active;
    a().split = n;
    // 가려지는 창을 쓰고 있었으면 그 창을 앞으로 가져온다.
    if old >= n { let to = if n == 2 { old % 2 } else { 0 }; a().panes.swap(old, to); a().active = to }
    a().touch();
    layout();
    focus(a().active);
}

pub fn set_screen(s: &Screen) {
    let old = std::mem::take(&mut a().panes);
    let panes: Vec<Pane> = (0..4).map(|p| {
        let (on, paths) = s.panes.get(p).cloned().unwrap_or_default();
        let tabs: Vec<Tab> = paths.iter().map(|q| { let mut t = a().make(q); t.icon = view::icon_of(q); t }).collect();
        Pane { on: on.min(tabs.len().max(1) - 1), tabs, first: 0 }
    }).collect();
    for t in old.iter().flat_map(|p| &p.tabs) { a().keep_tab(t) }
    a().panes = panes;
    (a().split, a().active) = (s.split.max(1), s.active);
    drop(old);
    a().touch();
    layout();
    focus(a().active);
}
pub fn open_group(i: usize) {
    let Some((_, s)) = a().groups.get(i).cloned() else { return };
    a().before = Some(a().screen());
    set_screen(&s);
}
pub fn save_group() {
    // 보이는 창만 담는다.
    let mut s = a().screen();
    s.panes.truncate(s.split);
    let Some(name) = ask::name(a().main, "폴더 묶음", "지금 열린 폴더들을 이 이름으로 저장합니다.", "", a().f.body) else { return };
    match a().groups.iter_mut().find(|g| g.0 == name) { Some(g) => g.1 = s, None => a().groups.push((name, s)) }
    a().save();
}

// ---- 방금 바뀐 파일 ----
pub fn start_recent() {
    a().recent = None;
    a().rows.clear();
    if a().side && !a().roots.is_empty() { a().recent = Some(Recent::start(a().main, &a().roots, &a().skips)); }
    a().scanning = a().recent.is_some();
    unsafe { if a().side { SetTimer(a().main, T_CLOCK, 30_000, None); } else { KillTimer(a().main, T_CLOCK); } }
    a().redraw_side();
}
pub fn show_side(on: bool) { a().side = on; a().scroll = 0; a().touch(); start_recent(); layout() }
pub fn fill_recent() {
    let Some(r) = &a().recent else { return };
    let (files, scanning) = r.list();
    a().rows = recent::rows(&files, &a().unfold);
    a().scanning = scanning;
    scroll_by(0);
}
pub fn row_h() -> i32 { a().s(46) }
pub fn side_top() -> i32 { a().bar_h() + a().s(40) }
pub fn scroll_by(d: i32) {
    let all = a().rows.len() as i32 * row_h();
    let see = a().side_rect().bottom - side_top();
    a().scroll = (a().scroll + d).clamp(0, (all - see).max(0));
    a().redraw_side();
}
/// 파일이 든 폴더를 열고 그 파일을 고른다.
pub fn open_file(f: &Path, new: bool) {
    let (f, d) = (f.to_string_lossy().into_owned(), f.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default());
    if new { return new_tab(a().active, &d, true) }
    // 그 폴더가 이미 열려 있으면 보던 화면을 바꾸지 않고 그 탭으로 간다.
    let there = (0..a().split).find_map(|p| { let q = &a().panes[p]; q.tabs.iter().position(|t| same(&t.path, &d)).map(|i| (p, i)) });
    if let Some((p, i)) = there { pick_tab(p, i) }
    open(a().active, &d, Some(f));
}
pub fn click_row(i: usize, new: bool) {
    match a().rows.get(i) {
        Some(recent::Row::File(f, _)) => { let f = f.clone(); open_file(&f, new) }
        Some(recent::Row::More(d, _)) => { let d = d.clone(); a().unfold.push(d); fill_recent() }
        None => {}
    }
}

// ---- 주소 적기 ----
pub fn edit_address(p: usize) {
    activate(p);
    let t = a().tab(p).path.clone();
    let t = if t.starts_with("::") { String::new() } else { t };
    let r = address_rect(p);
    let h = a().s(20);
    let mid = (r.top + r.bottom) / 2;
    unsafe {
        SetWindowTextW(a().edit, wide(&t).as_ptr());
        SetWindowPos(a().edit, HWND_TOP, r.left + a().s(10), mid - h / 2, (r.right - r.left - a().s(46)).max(a().s(20)), h, SWP_SHOWWINDOW);
        a().editing = Some(p);
        SetFocus(a().edit);
        SendMessageW(a().edit, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);
    }
    a().redraw();
}
pub fn end_edit(go: bool) {
    let Some(p) = a().editing.take() else { return };
    let mut b = vec![0u16; 4096];
    let n = unsafe { GetWindowTextW(a().edit, b.as_mut_ptr(), 4096) } as usize;
    unsafe { ShowWindow(a().edit, SW_HIDE); }
    a().redraw();
    if go && p < a().split { go_to(p, &String::from_utf16_lossy(&b[..n])); }
    if p < a().split { focus(p) }
}
pub fn address_rect(p: usize) -> RECT {
    let r = a().pane_rect(p);
    let t = r.top + a().tabs_h();
    draw::rect((r.left + a().s(10 + 34 * nav(p).len() as i32)).min(r.right - 20), t + a().s(5), r.right - a().s(if look_fits(p) { 44 } else { 6 }), t + a().s(35))
}
/// 주소 오른쪽에 「보기」 단추를 둘 너비가 되는가.
pub fn look_fits(p: usize) -> bool { let r = a().pane_rect(p); r.right - r.left >= a().s(200) }
/// 주소 앞에 보일 단추. 창이 좁으면 덜 쓰는 것부터 뺀다.
pub fn nav(p: usize) -> Vec<(&'static str, Hit, bool)> {
    let r = a().pane_rect(p);
    let w = (r.right - r.left) * 96 / a().f.dpi.max(1);
    let all = [("\u{E72B}", Hit::Back(p), can_step(p, -1), 170), ("\u{E72A}", Hit::Forward(p), can_step(p, 1), 230), ("\u{E74A}", Hit::Up(p), true, 0), ("\u{E72C}", Hit::Refresh(p), true, 264)];
    all.into_iter().filter(|b| w >= b.3).map(|b| (b.0, b.1, b.2)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_paths() {
        for (i, o) in [
            (r#" "C:\가 나\다" "#, r"C:\가 나\다"), ("C:/가/나.txt", r"C:\가\나.txt"), ("file:///C:/Users/a%20b/%EA%B0%80", r"C:\Users\a b\가"),
            ("c:", r"c:\"), ("`D:\\가`", r"D:\가"), ("shell:Downloads", "shell:Downloads"), ("%SystemRoot%", &std::env::var("SystemRoot").unwrap()), ("100%", "100%"),
        ] { assert_eq!(clean(i), o) }
    }
    #[test]
    fn child_of() {
        assert_eq!(below(r"C:\가", r"C:\가\나\다").as_deref(), Some(r"C:\가\나"));
        assert_eq!(below(r"C:\가\나", r"C:\가"), None);
        assert_eq!(below(r"C:\가", r"C:\가나"), None);
    }
}
