//! 「방금 바뀐 파일」 — 정해 둔 작업 폴더를 한 번 훑고, 그 뒤로는 윈도우가 알려 주는 것만 받는다.
//!
//! 파일의 이름과 바뀐 때만 보고 내용은 읽지 않는다. 읽지 않기로 한 폴더는 열지도, 지켜보지도 않는다.

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::IO::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_RECENT: u32 = WM_APP + 3;
/// 만들어 내는 폴더. 사람이 고친 파일이 아니다.
const NOISE: [&str; 6] = [".git", "node_modules", "target", "__pycache__", ".venv", "$recycle.bin"];
const ENDS: [&str; 7] = [".tmp", ".crdownload", ".partial", ".part", ".lock", ".pyc", ".swp"];
const KEEP: usize = 1000;

fn quiet(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with("~$") || n == "desktop.ini" || n == "thumbs.db" || ENDS.iter().any(|e| n.ends_with(e))
}
fn noise(name: &str) -> bool { NOISE.iter().any(|n| n.eq_ignore_ascii_case(name)) }

/// 비교하기 좋은 모양. 뒤의 `\` 를 붙여 「개인」이 「개인2」를 막지 않게 한다.
fn key(p: &str) -> String { format!("{}\\", plain(&p.replace('/', "\\")).trim_end_matches('\\').to_lowercase()) }
/// `\\?\` 를 떼고, 이 컴퓨터의 드라이브를 네트워크 이름으로 적은 것(`\\localhost\D$`)은 드라이브로 바꾼다.
fn plain(p: &str) -> String {
    let p = match p.strip_prefix(r"\\?\UNC\") { Some(r) => format!(r"\\{r}"), None => p.trim_start_matches(r"\\?\").to_string() };
    let mut it = p.strip_prefix(r"\\").unwrap_or_default().splitn(3, '\\');
    if let (Some(host), Some(share)) = (it.next(), it.next()) {
        let me = std::env::var("COMPUTERNAME").unwrap_or_default();
        let here = ["localhost", "127.0.0.1", "::1", ".", me.as_str()].iter().any(|h| h.eq_ignore_ascii_case(host));
        if here && share.len() == 2 && share.ends_with('$') { return format!(r"{}:\{}", &share[..1], it.next().unwrap_or_default()) }
    }
    p
}
/// 연결된 폴더와 짧은 이름을 모두 푼 진짜 경로.
fn real(p: &Path) -> Option<PathBuf> { std::fs::canonicalize(p).ok().map(|r| PathBuf::from(plain(&r.to_string_lossy()))) }
/// 읽지 않는 폴더의 진짜 경로. 윗폴더의 목록에서 이름만 알아내고 그 폴더는 열지 않는다. 그 폴더가 다른 곳으로 연결된 것일 때만 연결된 곳을 푼다.
fn real_closed(p: &str) -> Option<PathBuf> {
    let p = PathBuf::from(plain(&p.replace('/', "\\")).trim_end_matches('\\'));
    let (up, name) = (p.parent()?, p.file_name()?);
    unsafe {
        let mut d: WIN32_FIND_DATAW = std::mem::zeroed();
        let h = FindFirstFileW(crate::draw::wide(&p.to_string_lossy()).as_ptr(), &mut d);
        if h == INVALID_HANDLE_VALUE { return Some(real(up)?.join(name)) }
        FindClose(h);
        if d.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 { return real(&p) }
        let n = d.cFileName.iter().position(|c| *c == 0).unwrap_or(d.cFileName.len());
        Some(real(up)?.join(OsString::from_wide(&d.cFileName[..n])))
    }
}

#[derive(Clone)]
pub struct Rules { skips: Vec<String> }
impl Rules {
    /// 적힌 경로와 진짜 경로를 모두 막는다.
    pub fn new(skips: &[String]) -> Rules {
        Rules { skips: skips.iter().flat_map(|s| [Some(key(s)), real_closed(s).map(|r| key(&r.to_string_lossy()))]).flatten().collect() }
    }
    /// 읽지 않는 폴더이거나 그 안.
    pub fn closed(&self, p: &Path) -> bool { let k = key(&p.to_string_lossy()); self.skips.iter().any(|s| k.starts_with(s.as_str())) }
    /// 안에 읽지 않는 폴더가 있다.
    fn holds(&self, p: &Path) -> bool { let k = key(&p.to_string_lossy()); self.skips.iter().any(|s| s.starts_with(&k) && *s != k) }
}

/// 지켜볼 폴더. 연결된 폴더나 짧은 이름으로 적었어도 진짜 경로를 함께 두고 그것으로 막는다.
#[derive(Clone, Debug, PartialEq)]
struct Place { path: PathBuf, real: PathBuf, deep: bool }

/// 지켜볼 폴더로 푼다. 안에 읽지 않는 폴더가 있으면 통째로 지켜보지 않고 한 단계씩 나눠 그 폴더만 뺀다.
fn spread(path: &Path, r: &Rules, out: &mut Vec<Place>) {
    if r.closed(path) { return } // 진짜 경로를 알아보려면 열어야 하므로 적힌 경로부터 본다
    let real = match real(path) { Some(p) => p, None if r.skips.is_empty() => path.into(), None => return };
    if r.closed(&real) { return }
    let deep = !r.holds(path) && !r.holds(&real);
    out.push(Place { path: path.into(), real: real.clone(), deep });
    if deep { return }
    for e in std::fs::read_dir(path).into_iter().flatten().flatten() {
        // 연결된 폴더는 따라가지 않는다. 연결 너머에 읽지 않는 폴더가 있을 수 있다.
        if e.file_type().is_ok_and(|t| t.is_dir()) && !noise(&e.file_name().to_string_lossy()) && !r.closed(&real.join(e.file_name())) { spread(&e.path(), r, out) }
    }
}

#[derive(Default)]
struct Found { files: HashMap<PathBuf, u64>, scanning: usize, told: bool }
type Shared = Arc<Mutex<Found>>;

impl Found {
    fn put(&mut self, p: PathBuf, t: u64) {
        if t > now() + 864_000_000_000 { return } // 날짜가 앞날로 잘못 적힌 파일이 맨 위를 차지하지 않게
        self.files.insert(p, t);
        if self.files.len() > KEEP * 4 {
            let mut t: Vec<u64> = self.files.values().copied().collect();
            t.sort_unstable_by(|a, b| b.cmp(a));
            let least = t[KEEP];
            self.files.retain(|_, t| *t > least);
        }
    }
}

pub struct Recent { found: Shared, stop: usize }
unsafe fn tell(found: &Shared, main: usize) {
    let mut f = found.lock().unwrap_or_else(|e| e.into_inner());
    if !f.told { f.told = true; PostMessageW(main as HWND, WM_RECENT, 0, 0); }
}

fn scan(dir: PathBuf, deep: bool, found: &Shared, stop: usize) {
    let mut todo = vec![dir];
    let (mut some, mut newest) = (Vec::new(), Vec::new());
    while let Some(d) = todo.pop() {
        if unsafe { WaitForSingleObject(stop as HANDLE, 0) } == WAIT_OBJECT_0 { return }
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let (Ok(t), n) = (e.file_type(), e.file_name()) else { continue };
            let n = n.to_string_lossy();
            if t.is_dir() { if deep && !noise(&n) { todo.push(e.path()) } }
            else if t.is_file() && !quiet(&n) { if let Ok(m) = e.metadata() { some.push((m.last_write_time(), e.path())) } }
        }
        if some.len() > KEEP * 4 || todo.is_empty() {
            newest.append(&mut some);
            newest.sort_unstable_by(|a: &(u64, PathBuf), b| b.0.cmp(&a.0));
            newest.truncate(KEEP);
        }
    }
    let mut f = found.lock().unwrap_or_else(|e| e.into_inner());
    for (t, p) in newest { f.put(p, t) }
}

/// 폴더 하나를 지켜본다. 지켜보기를 먼저 걸고 훑으므로 그 사이에 바뀐 것도 놓치지 않는다.
unsafe fn watch(at: Place, r: Rules, found: Shared, stop: usize, main: usize) {
    let Place { path: dir, real, deep } = at;
    let name = crate::draw::wide(&dir.to_string_lossy());
    let h = CreateFileW(name.as_ptr(), FILE_LIST_DIRECTORY, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED, null_mut());
    let done = |found: &Shared| { found.lock().unwrap_or_else(|e| e.into_inner()).scanning -= 1; tell(found, main) };
    if h == INVALID_HANDLE_VALUE { return done(&found) }
    let ready = CreateEventW(null(), 1, 0, null());
    let mut buf = vec![0u64; 8192]; // 64KB, 8바이트 맞춤
    let mut first = true;
    loop {
        let mut o = OVERLAPPED { hEvent: ready, ..std::mem::zeroed() };
        ResetEvent(ready);
        let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE;
        if ReadDirectoryChangesW(h, buf.as_mut_ptr() as _, 65536, deep as i32, what, null_mut(), &mut o, None) == 0 { if first { done(&found) } break }
        if first { first = false; scan(dir.clone(), deep, &found, stop); done(&found); }
        let both = [stop as HANDLE, ready];
        if WaitForMultipleObjects(2, both.as_ptr(), 0, INFINITE) != WAIT_OBJECT_0 + 1 {
            CancelIoEx(h, &o);
            let mut n = 0;
            GetOverlappedResult(h, &o, &mut n, 1);
            break;
        }
        let mut n = 0;
        if GetOverlappedResult(h, &o, &mut n, 0) == 0 { break }
        if n == 0 { scan(dir.clone(), deep, &found, stop); tell(&found, main); continue } // 한꺼번에 너무 많이 바뀌면 다시 훑는다
        let base = buf.as_ptr() as *const u8;
        let mut at = 0usize;
        let mut names = Vec::new();
        loop {
            let i = &*(base.add(at) as *const FILE_NOTIFY_INFORMATION);
            let s = std::slice::from_raw_parts(i.FileName.as_ptr(), i.FileNameLength as usize / 2);
            names.push((i.Action, OsString::from_wide(s)));
            if i.NextEntryOffset == 0 { break }
            at += i.NextEntryOffset as usize;
        }
        for (act, n) in names {
            let rel = PathBuf::from(n);
            if rel.parent().is_some_and(|p| p.iter().any(|x| noise(&x.to_string_lossy()))) || quiet(&rel.file_name().unwrap_or_default().to_string_lossy()) { continue }
            let p = dir.join(&rel);
            let gone = act == FILE_ACTION_REMOVED || act == FILE_ACTION_RENAMED_OLD_NAME;
            let m = if gone || r.closed(&p) || r.closed(&real.join(&rel)) { None } else { std::fs::symlink_metadata(&p).ok() };
            // 옮겨 오거나 이름이 바뀐 폴더는 그 안을 훑는다. 옛 이름으로 있던 것들은 아래에서 지운다.
            if (act == FILE_ACTION_ADDED || act == FILE_ACTION_RENAMED_NEW_NAME) && m.as_ref().is_some_and(|m| m.is_dir()) && !noise(&rel.file_name().unwrap_or_default().to_string_lossy()) {
                if deep { scan(p.clone(), true, &found, stop) } else { begin(&p, &r, &found, stop, main) }
            }
            let mut f = found.lock().unwrap_or_else(|e| e.into_inner());
            match m {
                Some(m) if m.is_file() => f.put(p, m.last_write_time()),
                Some(_) => {}
                None => f.files.retain(|k, _| !k.starts_with(&p)),
            }
        }
        tell(&found, main);
        // 파일이 쏟아질 때 화면이 바쁘지 않게 조금 모은다.
        WaitForSingleObject(stop as HANDLE, 200);
    }
    CloseHandle(ready);
    CloseHandle(h);
}

/// 폴더 하나를 나눠 지켜보기 시작한다.
fn begin(path: &Path, r: &Rules, found: &Shared, stop: usize, main: usize) {
    let mut all = Vec::new();
    spread(path, r, &mut all);
    found.lock().unwrap_or_else(|e| e.into_inner()).scanning += all.len();
    for p in all { let (r, f) = (r.clone(), found.clone()); std::thread::spawn(move || unsafe { watch(p, r, f, stop, main) }); }
}

impl Recent {
    pub fn start(main: HWND, roots: &[String], skips: &[String]) -> Recent {
        let stop = unsafe { CreateEventW(null(), 1, 0, null()) } as usize;
        let found: Shared = Arc::default();
        // 다른 작업 폴더 안에 든 것은 한 번만 본다.
        let keys: Vec<String> = roots.iter().map(|s| key(s)).collect();
        let main = main as usize;
        for (i, root) in roots.iter().enumerate() {
            if keys.iter().enumerate().any(|(j, k)| j != i && keys[i].starts_with(k.as_str()) && (*k != keys[i] || j < i)) { continue }
            found.lock().unwrap_or_else(|e| e.into_inner()).scanning += 1;
            let (root, r, found) = (PathBuf::from(root), skips.to_vec(), found.clone());
            std::thread::spawn(move || {
                // 뒤에서 도는 일이라 다른 프로그램에 양보한다.
                unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
                begin(&root, &Rules::new(&r), &found, stop, main);
                found.lock().unwrap_or_else(|e| e.into_inner()).scanning -= 1;
                unsafe { tell(&found, main) }
            });
        }
        Recent { found, stop }
    }
    /// 새것부터. 두 번째 값은 아직 훑는 중인가.
    pub fn list(&self) -> (Vec<(PathBuf, u64)>, bool) {
        let mut f = self.found.lock().unwrap_or_else(|e| e.into_inner());
        f.told = false;
        let mut v: Vec<_> = f.files.iter().map(|(p, t)| (p.clone(), *t)).collect();
        v.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.truncate(KEEP);
        (v, f.scanning > 0)
    }
}
impl Drop for Recent {
    fn drop(&mut self) { unsafe { SetEvent(self.stop as HANDLE) }; } // 도는 일들이 보고 끝내므로 닫지 않는다
}

/// 한 폴더에서 연달아 바뀐 것은 몇 개만 보이고 접는다.
#[derive(Debug, PartialEq)]
pub enum Row { File(PathBuf, u64), More(PathBuf, usize) }
pub fn rows(files: &[(PathBuf, u64)], open: &[PathBuf]) -> Vec<Row> {
    const FEW: usize = 4;
    let mut out = Vec::new();
    let mut i = 0;
    while i < files.len() {
        let dir = files[i].0.parent();
        let n = files[i..].iter().take_while(|f| f.0.parent() == dir).count();
        let show = if n <= FEW + 1 || dir.is_some_and(|d| open.iter().any(|o| o == d)) { n } else { FEW };
        out.extend(files[i..i + show].iter().map(|f| Row::File(f.0.clone(), f.1)));
        if show < n { out.push(Row::More(dir.unwrap_or(Path::new("")).into(), n - show)) }
        i += n;
    }
    out
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64 / 100 + 116_444_736_000_000_000)
}
/// 바뀐 때를 짧은 말로.
pub fn ago(t: u64, now: u64) -> String {
    let s = now.saturating_sub(t) / 10_000_000;
    if s < 60 { return "방금".into() }
    if s < 3600 { return format!("{}분 전", s / 60) }
    let local = |t: u64| unsafe {
        let (mut a, mut b): (FILETIME, SYSTEMTIME) = std::mem::zeroed();
        let f = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        FileTimeToLocalFileTime(&f, &mut a);
        windows_sys::Win32::System::Time::FileTimeToSystemTime(&a, &mut b);
        b
    };
    let (a, b) = (local(t), local(now));
    let day = |x: &SYSTEMTIME| (x.wYear, x.wMonth, x.wDay);
    if day(&a) == day(&b) { return format!("{:02}:{:02}", a.wHour, a.wMinute) }
    if day(&a) == day(&local(now - 864_000_000_000)) { return format!("어제 {:02}:{:02}", a.wHour, a.wMinute) }
    if a.wYear == b.wYear { format!("{}월 {}일", a.wMonth, a.wDay) } else { format!("{}-{:02}-{:02}", a.wYear, a.wMonth, a.wDay) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closed_folders() {
        let r = Rules::new(&[r"D:\closed_one".into(), "d:/Closed/".into()]);
        for p in [r"D:\closed_one", r"d:\CLOSED_ONE\a\b.txt", r"D:\Closed\x"] { assert!(r.closed(Path::new(p)), "{p}") }
        for p in [r"D:\closed_one2", r"D:\Open", r"D:\"] { assert!(!r.closed(Path::new(p)), "{p}") }
        assert!(r.holds(Path::new(r"D:\")) && !r.holds(Path::new(r"D:\Closed")) && !r.holds(Path::new(r"D:\Open")));
    }
    /// 연결된 폴더로 돌아가도 읽지 않는 폴더의 이름이 나오지 않는다. 직접 만든 임시 폴더에서만 본다.
    #[test]
    fn links_do_not_open_closed() {
        let base = std::env::temp_dir().join(format!("4folder-{}", std::process::id()));
        let (all, shut, link) = (base.join("모두"), base.join("모두").join("읽지 않는 긴 이름의 폴더"), base.join("연결"));
        std::fs::create_dir_all(&shut).unwrap(); std::fs::create_dir_all(all.join("보통")).unwrap();
        std::fs::write(shut.join("비밀.txt"), "x").unwrap(); std::fs::write(all.join("보통").join("글.txt"), "x").unwrap();
        assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).args([&link, &all]).output().unwrap().status.success());
        let text = |p: &Path| p.to_string_lossy().to_string();
        let name = shut.file_name().unwrap();
        let seen = |root: &Path, skip: &str| {
            let r = Recent::start(null_mut(), &[text(root)], &[skip.into()]);
            std::thread::sleep(std::time::Duration::from_millis(400));
            // 지켜보는 동안 생긴 것도 같다.
            std::fs::write(shut.join("비밀 2.txt"), "x").unwrap(); std::fs::create_dir_all(all.join("새로")).unwrap(); std::fs::write(all.join("새로").join("새 글.txt"), "x").unwrap();
            std::fs::rename(all.join("새로"), all.join("보통").join("옮김")).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(900));
            let v: Vec<String> = r.list().0.iter().map(|f| text(&f.0)).collect();
            std::fs::remove_file(all.join("보통").join("옮김").join("새 글.txt")).unwrap(); std::fs::remove_dir(all.join("보통").join("옮김")).unwrap();
            v
        };
        for (root, skip) in [(&all, text(&shut)), (&link, text(&shut)), (&all, text(&link.join(name))), (&link, format!(r"\\?\{}", text(&shut))), (&link, text(&shut).to_uppercase() + "\\")] {
            let v = seen(root, &skip);
            assert!(!v.iter().any(|f| f.contains("비밀")), "{root:?} {skip} {v:?}");
            assert!(v.iter().any(|f| f.ends_with("글.txt")) && v.iter().any(|f| f.ends_with(r"옮김\새 글.txt")), "{root:?} {skip} {v:?}");
        }
        assert!(seen(&link, &text(&all)).is_empty() && seen(&all, &text(&link)).is_empty());
        assert!(Rules::new(&[r"D:\개인".into()]).closed(Path::new(r"\\localhost\D$\개인\가")) && Rules::new(&[r"\\서버\글".into()]).closed(Path::new(r"\\?\UNC\서버\글\가")));
        std::fs::remove_dir(&link).unwrap(); // 연결만 걷는다
        for f in [shut.join("비밀.txt"), shut.join("비밀 2.txt"), all.join("보통").join("글.txt")] { let _ = std::fs::remove_file(f); }
        for d in [&shut, &all.join("보통"), &all, &base] { let _ = std::fs::remove_dir(d); }
    }
    #[test]
    fn folding() {
        let f = |d: &str, n: usize| (0..n).map(|i| (PathBuf::from(format!(r"C:\{d}\{i}")), 1)).collect::<Vec<_>>();
        let all = [f("가", 2), f("나", 9), f("다", 5)].concat();
        let r = rows(&all, &[]);
        assert_eq!(r.len(), 2 + 4 + 1 + 5);
        assert_eq!(r[6], Row::More(r"C:\나".into(), 5));
        assert_eq!(rows(&all, &[r"C:\나".into()]).len(), 16);
    }
    #[test]
    fn times() {
        let n = now();
        assert_eq!((ago(n, n).as_str(), ago(n - 5 * 600_000_000, n).as_str(), ago(n + 99, n).as_str()), ("방금", "5분 전", "방금"));
        assert!(ago(n - 400 * 864_000_000_000, n).contains('-'));
    }
}
