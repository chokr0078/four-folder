//! 윈도우 탐색기의 목록 화면(IExplorerBrowser)을 창 안에 넣는다.
//!
//! 파일 그림·오른쪽 클릭 메뉴·끌어 놓기·이름 바꾸기·지우기·되돌리기는 모두 윈도우가 한다. 이 프로그램은 파일을 직접 옮기거나 지우지 않는다.

use crate::draw::wide;
use std::cell::RefCell;
use std::ptr::null_mut;
use windows::core::{implement, w, Interface, Ref, Result, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{POINTL, RECT as WRECT};
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::UI::Controls::SetWindowTheme;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const MY_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

/// 탐색기 부품이 알려 온 일. 부르는 도중에 끼어들지 않게 모아 두고 `WM_WENT` 로 알린다.
pub enum Event { Went { path: String, name: String }, Failed, /** 다른 폴더로 떠나기 직전의 보기 방식. */ Left { path: String, look: Look } }
thread_local! { static EVENTS: RefCell<Vec<(u64, Event)>> = const { RefCell::new(Vec::new()) }; }
pub const WM_WENT: u32 = WM_APP + 1;
pub fn events() -> Vec<(u64, Event)> { EVENTS.with(|e| e.take()) }

unsafe fn take(p: Result<PWSTR>) -> Option<String> {
    let p = p.ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as _));
    s
}
fn item(path: &str) -> Result<IShellItem> { unsafe { SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None) } }

/// 폴더의 이름. 읽지 못하면 경로의 끝.
pub fn name_of(path: &str) -> String {
    unsafe { item(path).ok().and_then(|i| take(i.GetDisplayName(SIGDN_NORMALDISPLAY))) }
        .unwrap_or_else(|| path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(path).to_string())
}

/// 네트워크에 있는 경로. 연결이 끊겼으면 묻는 데만 수십 초가 걸린다.
fn far(path: &str) -> bool {
    let b = path.as_bytes();
    path.starts_with(r"\\") || b.len() > 1 && b[1] == b':' && unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(wide(&format!("{}\\", &path[..2])).as_ptr()) == 4 }
}
thread_local! { static DEAD: RefCell<Vec<(String, std::time::Instant)>> = const { RefCell::new(Vec::new()) }; }
/// 응답이 없던 네트워크 위치를 잊고 다시 물어보게 한다.
pub fn ask_again() { DEAD.with(|d| d.borrow_mut().clear()) }
/// 폴더면 참, 파일이면 거짓, 없거나 닿지 않으면 `None`. 네트워크는 다른 스레드에서 묻고 2초만 기다려, 끊긴 폴더 하나가 네 창을 모두 멈추지 않게 한다.
pub fn kind(path: &str) -> Option<bool> {
    let ask = |p: &str| std::fs::metadata(p).ok().map(|m| m.is_dir());
    if !far(path) { return ask(path) }
    let root: String = if path.starts_with(r"\\") { path.split('\\').take(4).collect::<Vec<_>>().join("\\") } else { path[..2].into() }.to_lowercase();
    if DEAD.with(|d| d.borrow().iter().any(|(r, t)| *r == root && t.elapsed().as_secs() < 20)) { return None }
    let (tell, hear) = std::sync::mpsc::channel();
    let p = path.to_string();
    std::thread::spawn(move || { let _ = tell.send(ask(&p)); });
    hear.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or_else(|_| { DEAD.with(|d| { let mut d = d.borrow_mut(); d.retain(|x| x.0 != root); d.push((root, std::time::Instant::now())) }); None })
}
pub fn is_dir(path: &str) -> bool { kind(path) == Some(true) }

/// 폴더의 작은 그림. 네트워크 폴더는 응답을 기다리지 않게 보통 폴더 그림을 쓴다.
pub fn icon_of(path: &str) -> HICON {
    use windows_sys::Win32::UI::Shell as sys;
    unsafe {
        let mut i: sys::SHFILEINFOW = std::mem::zeroed();
        let size = size_of::<sys::SHFILEINFOW>() as u32;
        let how = sys::SHGFI_ICON | sys::SHGFI_SMALLICON;
        let mut p = null_mut();
        if !path.starts_with(r"\\") && (!far(path) || kind(path).is_some()) && SHParseDisplayName(PCWSTR(wide(path).as_ptr()), None, &mut p, 0, None).is_ok() {
            sys::SHGetFileInfoW(p as _, 0, &mut i, size, how | sys::SHGFI_PIDL);
            CoTaskMemFree(Some(p as _));
        }
        if i.hIcon.is_null() { sys::SHGetFileInfoW(wide("folder").as_ptr(), 0x10, &mut i, size, how | sys::SHGFI_USEFILEATTRIBUTES); }
        i.hIcon
    }
}

/// 보기 방식(자세히·큰 아이콘 등)과 정렬. 폴더마다 기억한다.
#[derive(Clone, PartialEq, Debug)]
pub struct Look { pub mode: i32, pub size: i32, pub sort: String, pub pid: u32, pub down: bool }
/// 고를 수 있는 보기 — 이름, 방식, 그림 크기. 차례는 Ctrl+Shift+1~8 과 같다.
pub const VIEWS: [(&str, i32, i32); 8] = [("아주 큰 아이콘", FVM_ICON.0, 256), ("큰 아이콘", FVM_ICON.0, 96), ("보통 아이콘", FVM_ICON.0, 48), ("작은 아이콘", FVM_SMALLICON.0, 16), ("목록", FVM_LIST.0, 16), ("자세히", FVM_DETAILS.0, 16), ("타일", FVM_TILE.0, 48), ("내용", FVM_CONTENT.0, 32)];
/// 고를 수 있는 정렬 기준 — 이름, 윈도우의 속성 번호, 처음 고를 때 내림차순인가(새것·큰 것부터). 속성 묶음은 모두 `BY_NAME` 과 같다.
pub const SORTS: [(&str, u32, bool); 5] = [("이름", 10, false), ("수정한 날짜", 14, true), ("유형", 4, false), ("크기", 12, true), ("만든 날짜", 15, true)];
impl Look {
    pub fn sorted_by(&self, pid: u32) -> bool { self.pid == pid && self.sort.eq_ignore_ascii_case(BY_NAME) }
    pub fn sort(self, pid: u32, down: bool) -> Look { Look { sort: BY_NAME.into(), pid, down, ..self } }
}
const DETAILS: i32 = FVM_DETAILS.0;
const BY_NAME: &str = "B725F130-47EF-101A-A5F1-02608C9EEBAC";
impl Default for Look { fn default() -> Look { Look { mode: DETAILS, size: 16, sort: BY_NAME.into(), pid: 10, down: false } } }
impl Look {
    pub fn text(&self) -> String { format!("{},{},{},{},{}", self.mode, self.size, self.sort, self.pid, self.down as u8) }
    pub fn parse(s: &str) -> Option<Look> {
        let v: Vec<&str> = s.split(',').collect();
        let [m, z, k, p, d] = v[..] else { return None };
        let hex = k.len() == 36 && k.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() });
        let (m, z) = (m.parse().ok()?, z.parse().ok()?);
        (hex && (1..=8).contains(&m) && (8..=512).contains(&z)).then_some(Look { mode: m, size: z, sort: k.into(), pid: p.parse().ok()?, down: d == "1" })
    }
}
unsafe fn look_of(v: &IShellView) -> Option<(String, Look)> {
    let f: IFolderView2 = v.cast().ok()?;
    let at: IPersistFolder2 = f.GetFolder().ok()?;
    let p = at.GetCurFolder().ok()?;
    let path = take(SHGetNameFromIDList(p, SIGDN_DESKTOPABSOLUTEPARSING));
    CoTaskMemFree(Some(p as _));
    let (mut m, mut z) = (FOLDERVIEWMODE(0), 0);
    f.GetViewModeAndIconSize(&mut m, &mut z).ok()?;
    let mut c = [SORTCOLUMN::default()];
    let mut l = Look { mode: m.0, size: if m.0 == DETAILS { 16 } else { z }, ..Look::default() };
    if f.GetSortColumns(&mut c).is_ok() { (l.sort, l.pid, l.down) = (format!("{:?}", c[0].propkey.fmtid), c[0].propkey.pid, c[0].direction == SORT_DESCENDING) }
    Some((path?, l))
}

#[implement(IExplorerBrowserEvents)]
struct Sink { id: u64, main: isize, eb: IExplorerBrowser }
impl Sink {
    fn push(&self, e: Event) {
        EVENTS.with(|q| q.borrow_mut().push((self.id, e)));
        unsafe { PostMessageW(self.main as HWND, WM_WENT, 0, 0) };
    }
}
impl IExplorerBrowserEvents_Impl for Sink_Impl {
    fn OnNavigationPending(&self, _: *const ITEMIDLIST) -> Result<()> {
        if let Some((path, look)) = unsafe { self.eb.GetCurrentView::<IShellView>().ok().and_then(|v| look_of(&v)) } { self.push(Event::Left { path, look }) }
        Ok(())
    }
    fn OnViewCreated(&self, v: Ref<IShellView>) -> Result<()> {
        if let Some(h) = v.as_ref().and_then(|v| unsafe { v.GetWindow().ok() }) { dark(h.0 as _) }
        Ok(())
    }
    fn OnNavigationComplete(&self, p: *const ITEMIDLIST) -> Result<()> {
        unsafe {
            let path = take(SHGetNameFromIDList(p, SIGDN_DESKTOPABSOLUTEPARSING)).unwrap_or_default();
            let name = take(SHGetNameFromIDList(p, SIGDN_NORMALDISPLAY)).unwrap_or_default();
            // 만들어진 뒤에 생기는 막대까지 어둡게.
            self.push(Event::Went { path, name });
        }
        Ok(())
    }
    fn OnNavigationFailed(&self, _: *const ITEMIDLIST) -> Result<()> { self.push(Event::Failed); Ok(()) }
}

/// uxtheme 의 이름 없는 함수. 윈도우가 밝히지 않은 기능이라 없으면 그냥 둔다.
unsafe fn ordinal(n: usize) -> Option<unsafe extern "system" fn() -> isize> {
    let ux = LoadLibraryExW(windows_sys::core::w!("uxtheme.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
    if ux.is_null() { None } else { GetProcAddress(ux, n as _) }
}
/// 메뉴와 탐색기 부품을 어두운 색으로.
pub fn dark_app() {
    unsafe {
        if let Some(f) = ordinal(135) {
            let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(2);
        }
    }
}
pub fn dark(h: HWND) {
    unsafe extern "system" fn one(h: HWND, _: LPARAM) -> i32 {
        if let Some(f) = ordinal(133) {
            let f: unsafe extern "system" fn(HWND, bool) -> bool = std::mem::transmute(f);
            f(h, true);
        }
        let mut c = [0u16; 32];
        let n = GetClassNameW(h, c.as_mut_ptr(), 32) as usize;
        let t = match String::from_utf16_lossy(&c[..n]).as_str() { "DirectUIHWND" | "SysHeader32" => "DarkMode_ItemsView", _ => "DarkMode_Explorer" };
        SetWindowTheme(h, wide(t).as_ptr(), std::ptr::null());
        1
    }
    unsafe { one(h, 0); EnumChildWindows(h, Some(one), 0); }
}

/// 넣어 둔 탐색기 화면 하나.
pub struct View { eb: IExplorerBrowser, cookie: u32, pub hwnd: HWND }

fn area(r: RECT) -> WRECT { WRECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom } }

impl View {
    pub fn new(main: HWND, id: u64, r: RECT) -> Option<View> {
        unsafe {
            let eb: IExplorerBrowser = CoCreateInstance(&ExplorerBrowser, None, CLSCTX_INPROC_SERVER).ok()?;
            let fs = FOLDERSETTINGS { ViewMode: FVM_DETAILS.0 as u32, fFlags: (FWF_SHOWSELALWAYS.0 | FWF_NOWEBVIEW.0 | FWF_NOHEADERINALLVIEWS.0) as u32 };
            // 뒤로·앞으로와 보기 방식은 이 프로그램이 따로 기억한다. 윈도우 탐색기의 설정은 읽지도 바꾸지도 않는다.
            eb.SetOptions(EXPLORER_BROWSER_OPTIONS(EBO_NOBORDER.0 | EBO_NOTRAVELLOG.0 | EBO_NOPERSISTVIEWSTATE.0)).ok()?;
            eb.Initialize(windows::Win32::Foundation::HWND(main as _), &area(r), Some(&fs)).ok()?;
            let _ = eb.SetEmptyText(w!("빈 폴더입니다."));
            let sink: IExplorerBrowserEvents = Sink { id, main: main as isize, eb: eb.clone() }.into();
            let cookie = eb.Advise(&sink).ok()?;
            let hwnd = eb.cast::<IOleWindow>().and_then(|o| o.GetWindow()).map(|h| h.0 as HWND).unwrap_or(null_mut());
            Some(View { eb, cookie, hwnd })
        }
    }
    /// 부르는 동안 창 메시지가 돌 수 있어, 탭을 붙잡지 않은 사본으로 부른다.
    pub fn go(&self, path: &str) -> impl FnOnce() -> bool {
        let (eb, path) = (self.eb.clone(), path.to_string());
        // 닿지 않는 네트워크 폴더는 부르지 않는다. 부르면 창이 멈춘다.
        move || (!far(&path) || !std::path::Path::new(&path).is_absolute() || kind(&path).is_some()) && unsafe { item(&path).and_then(|i| eb.BrowseToObject(&i, 0)).is_ok() }
    }
    pub fn up(&self) -> impl FnOnce() -> bool {
        let eb = self.eb.clone();
        move || unsafe { eb.BrowseToIDList(std::ptr::null(), SBSP_PARENT).is_ok() }
    }
    pub fn place(&self, r: RECT, show: bool) {
        unsafe {
            if show { let _ = self.eb.SetRect(None, area(r)); }
            if (GetWindowLongW(self.hwnd, GWL_STYLE) as u32 & WS_VISIBLE != 0) != show { ShowWindow(self.hwnd, if show { SW_SHOWNA } else { SW_HIDE }); }
        }
    }
    pub fn look(&self) -> Option<(String, Look)> { self.shell().and_then(|v| unsafe { look_of(&v) }) }
    pub fn set_look(&self, l: &Look) {
        let Some(f) = self.shell().and_then(|v| v.cast::<IFolderView2>().ok()) else { return };
        unsafe {
            let _ = f.SetViewModeAndIconSize(FOLDERVIEWMODE(l.mode), l.size);
            let c = SORTCOLUMN { propkey: windows::Win32::Foundation::PROPERTYKEY { fmtid: windows::core::GUID::from_u128(u128::from_str_radix(&l.sort.replace('-', ""), 16).unwrap_or(0)), pid: l.pid }, direction: if l.down { SORT_DESCENDING } else { SORT_ASCENDING } };
            let _ = f.SetSortColumns(&[c]);
        }
    }
    fn shell(&self) -> Option<IShellView> { unsafe { self.eb.GetCurrentView().ok() } }
    pub fn focus(&self) {
        let Some(v) = self.shell() else { return };
        unsafe {
            let _ = v.UIActivate(SVUIA_ACTIVATE_FOCUS.0 as u32);
            // 탐색기 화면은 스스로 이미 켜져 있다고 여기면 아무것도 하지 않는다. 주소를 적은 뒤에 그렇다. 그때는 직접 옮긴다.
            if IsChild(self.hwnd, crate::GetFocus()) == 0 { if let Ok(h) = v.GetWindow() { crate::SetFocus(h.0 as _); } }
        }
    }
    pub fn refresh(&self) { if let Some(v) = self.shell() { unsafe { let _ = v.Refresh(); } } }
    /// F2·Del·Ctrl+C 같은 글쇠를 탐색기 화면에 먼저 준다.
    pub fn key(&self, m: &MSG) -> bool { self.shell().is_some_and(|v| unsafe { v.TranslateAccelerator(m as *const MSG as _) == HRESULT(0) }) }

    /// 목록에서 파일 하나를 고른다. `edit` 이면 이름을 고칠 수 있게 연다. 목록이 아직 다 뜨지 않았으면 거짓.
    pub fn select(&self, path: &str, edit: bool) -> bool {
        unsafe {
            let Some(v) = self.shell() else { return false };
            let Ok(f) = v.cast::<IFolderView>() else { return false };
            let mut p = null_mut();
            if SHParseDisplayName(PCWSTR(wide(path).as_ptr()), None, &mut p, 0, None).is_err() { return false }
            let last = ILFindLastID(p);
            let how = if edit { SVSI_EDIT.0 } else { SVSI_SELECT.0 } | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0;
            let _ = v.SelectItem(last, how as u32);
            CoTaskMemFree(Some(p as _));
            f.ItemCount(SVGIO_SELECTION).is_ok_and(|n| n > 0)
        }
    }
    /// 목록에 보이는 차례대로의 경로.
    #[cfg(test)]
    pub fn shown(&self) -> Vec<String> { unsafe { self.shell().and_then(|v| v.cast::<IFolderView>().ok()).and_then(|f| f.Items::<IShellItemArray>(SVGIO_ALLVIEW | SVGIO_FLAG_VIEWORDER).ok()).map(|a| list(&a).into_iter().map(|p| p.0).collect()).unwrap_or_default() } }
    /// 고른 것을 모두 푼다.
    pub fn select_none(&self) { if let Some(v) = self.shell() { unsafe { let _ = v.SelectItem(std::ptr::null(), SVSI_DESELECTOTHERS.0 as u32); } } }
    /// 고른 것들의 경로와 폴더인지.
    pub fn selected(&self) -> Vec<(String, bool)> {
        unsafe {
            let Some(v) = self.shell() else { return vec![] };
            v.cast::<IFolderView>().and_then(|f| f.Items::<IShellItemArray>(SVGIO_SELECTION)).map(|a| list(&a)).unwrap_or_default()
        }
    }
}

impl Drop for View {
    fn drop(&mut self) { unsafe { let _ = self.eb.Unadvise(self.cookie); let _ = self.eb.Destroy(); } }
}

/// 「새 폴더」를 만들고 경로를 돌려준다. 윈도우 파일 기능으로 만들어 되돌릴 수 있다.
pub fn new_folder(owner: HWND, dir: &str) -> Option<String> {
    let name = (1..1000).map(|i| if i == 1 { "새 폴더".to_string() } else { format!("새 폴더 ({i})") }).find(|n| std::fs::symlink_metadata(std::path::Path::new(dir).join(n)).is_err())?;
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL).ok()?;
        op.SetOwnerWindow(windows::Win32::Foundation::HWND(owner as _)).ok()?;
        op.SetOperationFlags(FOF_ALLOWUNDO | FOFX_ADDUNDORECORD).ok()?;
        op.NewItem(&item(dir).ok()?, 0x10, PCWSTR(wide(&name).as_ptr()), None, None).ok()?;
        op.PerformOperations().ok()?;
    }
    let p = std::path::Path::new(dir).join(name);
    p.is_dir().then(|| p.to_string_lossy().into_owned())
}

unsafe fn list(a: &IShellItemArray) -> Vec<(String, bool)> {
    let n = a.GetCount().unwrap_or(0).min(1000);
    (0..n).filter_map(|i| a.GetItemAt(i).ok()).filter_map(|i| {
        let p = take(i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING))?;
        // 압축 파일도 셸에서는 폴더로 나온다.
        let folder = if p.starts_with("::") { true } else { std::path::Path::new(&p).is_dir() };
        Some((p, folder))
    }).collect()
}

/// 폴더를 즐겨찾기 막대나 탭으로 끌어 온 일.
pub trait Target {
    /// 놓을 수 있는가. `folders` 는 끌고 있는 폴더들.
    fn over(&self, folders: &[String], x: i32, y: i32) -> bool;
    fn put(&self, folders: Vec<String>, x: i32, y: i32);
    fn leave(&self);
}

#[implement(IDropTarget)]
struct Drop_ { to: Box<dyn Target>, folders: RefCell<Vec<String>> }
impl Drop__Impl {
    unsafe fn ask(&self, pt: &POINTL, e: *mut DROPEFFECT) {
        let ok = self.to.over(&self.folders.borrow(), pt.x, pt.y) && (*e).0 & DROPEFFECT_LINK.0 != 0;
        *e = if ok { DROPEFFECT_LINK } else { DROPEFFECT_NONE };
    }
}
impl IDropTarget_Impl for Drop__Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            let a = d.as_ref().and_then(|d| SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(d).ok());
            *self.folders.borrow_mut() = a.map(|a| list(&a)).unwrap_or_default().into_iter().filter(|i| i.1).map(|i| i.0).collect();
            self.ask(pt, e);
        }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> { unsafe { self.ask(pt, e) }; Ok(()) }
    fn DragLeave(&self) -> Result<()> { self.to.leave(); Ok(()) }
    fn Drop(&self, _: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        unsafe { self.ask(pt, e); if (*e).0 != 0 { self.to.put(self.folders.take(), pt.x, pt.y) } }
        self.to.leave();
        Ok(())
    }
}
pub fn accept_drops(h: HWND, to: Box<dyn Target>) {
    unsafe {
        let t: IDropTarget = Drop_ { to, folders: RefCell::default() }.into();
        let _ = RegisterDragDrop(windows::Win32::Foundation::HWND(h as _), &t);
    }
}

/// 복사·옮기기가 뒤에서 도는 동안 프로그램이 꺼지지 않게 하는 표. 윈도우가 일을 맡으면 수가 늘고, 끝나면 준다.
pub struct Busy { count: &'static mut i32, _hold: Option<windows::core::IUnknown> }
impl Busy {
    pub fn new() -> Busy {
        unsafe {
            let count: &'static mut i32 = Box::leak(Box::new(0));
            let mut u = None;
            if SHCreateThreadRef(count, &mut u).is_ok() {
                if let Some(u) = &u { let _ = SHSetThreadRef(u); SHSetInstanceExplorer(u) }
            }
            Busy { count, _hold: u }
        }
    }
    pub fn working(&self) -> bool { unsafe { std::ptr::read_volatile(self.count) > 1 } }
}
/// 「다운로드」 폴더의 경로.
pub fn downloads() -> String { unsafe { take(SHGetKnownFolderPath(&FOLDERID_Downloads, KNOWN_FOLDER_FLAG(0), None)).unwrap_or_default() } }
pub fn start_ole() { unsafe { let _ = OleInitialize(None); } }
