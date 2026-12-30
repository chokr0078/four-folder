//! 숨긴 창으로 하는 검사 — 화면에 나오지 않는 따로 만든 데스크톱에서 돌아, 쓰는 사람의 마우스와 글쇠가 섞이지 않는다.
//! 상태를 하나만 두는 프로그램이라 검사마다 프로세스를 따로 띄운다: `python -X utf8 tests/inner_check.py`
use crate::*;
fn root() -> String { std::env::var("FOURFOLDER_DATA").expect("tests/inner_check.py 로 돌린다") }
fn dir(n: &str) -> String { format!("{}\\d\\{n}", root()) }
#[link(name = "user32")] extern "system" { fn CreateDesktopW(n: *const u16, a: *const u16, b: *const u16, f: u32, r: u32, s: *const u16) -> HANDLE; fn SetThreadDesktop(d: HANDLE) -> i32; }
unsafe fn desk() {
    let d = CreateDesktopW(wide(&format!("fourfolder_{}", std::process::id())).as_ptr(), null(), null(), 0, 0x01FF, null());
    assert!(!d.is_null() && SetThreadDesktop(d) != 0, "데스크톱");
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
}
/// `main` 과 같은 차례로 창을 만든다. 보이게 하지는 않는다.
unsafe fn setup(text: &str) -> HWND {
    for n in ["가", "나", "다", "라"] { std::fs::create_dir_all(dir(n)).unwrap(); std::fs::write(format!("{}\\글.txt", dir(n)), "x").unwrap(); }
    desk();
    view::start_ole(); draw::start(); view::dark_app();
    let inst = GetModuleHandleW(null());
    let c = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: CLASS, ..std::mem::zeroed() };
    RegisterClassW(&c);
    let s = settings::parse(text);
    let h = CreateWindowExW(0, CLASS, w!("rv2"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, null_mut(), null_mut(), inst, null());
    let dpi = GetDpiForWindow(h).max(96) as i32;
    let f = draw::Fonts::new(dpi);
    let edit = CreateWindowExW(0, w!("EDIT"), null(), WS_CHILD | ES_AUTOHSCROLL as u32, 0, 0, 10, 10, h, 500 as _, inst, null());
    APP = Box::into_raw(Box::new(App {
        main: h, edit, tip: null_mut(), f, panes: (0..4).map(|_| Pane::default()).collect(), split: s.screen.split, active: s.screen.active, ratio: s.ratio,
        favorites: vec![], groups: s.groups, before: None, side: s.recent, roots: s.roots, skips: s.skips, recent: None, rows: vec![], scanning: false, unfold: vec![], scroll: 0,
        hits: vec![], hover: None, press: None, dragging: false, mouse: (0, 0), editing: None, held: None, drop_on: false, closed: vec![], looks: s.looks, downloads: view::downloads(),
        update: s.update, news: None, next: 0, place: s.place, saved: String::new(), failed_save: false, round: 0, opening: 0, closing: false,
    }));
    a().favorites = s.favorites.into_iter().map(|(name, path)| Favorite { icon: view::icon_of(&path), name, path }).collect();
    if let Some([x, y, w, k, _]) = s.place {
        let r = RECT { left: x, top: y, right: x + w.max(300), bottom: y + k.max(200) };
        put_window(h, r);
    }
    set_screen(&s.screen);
    h
}
/// 본 프로그램의 고리와 같게 `before` 를 거친다.
unsafe fn run(ms: u64) {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    let mut m: MSG = std::mem::zeroed();
    while std::time::Instant::now() < end { while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { if !before(&m) { TranslateMessage(&m); DispatchMessageW(&m); } } std::thread::sleep(std::time::Duration::from_millis(5)); }
}
unsafe fn draw() { let c = a().client(); let dc = GetDC(null_mut()); let m = CreateCompatibleDC(dc); paint::paint(m, c); DeleteDC(m); ReleaseDC(null_mut(), dc); }
unsafe fn tap(h: HWND, x: i32, y: i32) { let at = (y << 16 | x) as isize; PostMessageW(h, WM_LBUTTONDOWN, 1, at); PostMessageW(h, WM_LBUTTONUP, 0, at); }
fn four() -> String { format!("나눔=1,1\n창 위치=100,100,1600,1200,0\n창=0|{}\n창=0|{}\n창=0|{}\n창=0|{}", dir("가"), dir("나"), dir("다"), dir("라")) }
unsafe fn shown() -> Vec<usize> { a().panes.iter().enumerate().filter(|(_, q)| q.tabs.get(q.on).and_then(|t| t.view.as_ref()).is_some_and(|v| GetWindowLongW(v.hwnd, GWL_STYLE) as u32 & WS_VISIBLE != 0)).map(|p| p.0).collect() }

/// 배율이 다른 모니터마다 두 번 켜도 크기가 그대로.
#[test] #[ignore] fn place_stays() { unsafe {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> i32 { let v = &mut *(l as *mut Vec<RECT>); let mut i = MONITORINFO { cbSize: 40, ..std::mem::zeroed() }; GetMonitorInfoW(m, &mut i); v.push(i.rcWork); 1 }
    desk();
    let mut all: Vec<RECT> = vec![]; EnumDisplayMonitors(null_mut(), null(), Some(each), &mut all as *mut _ as isize);
    let h = setup("나눔=1,1");
    for r in all {
        let want = RECT { left: r.left, top: r.top + 40, right: r.left + 1120, bottom: r.top + 1240 };
        put_window(h, want); a().keep_place();
        assert_eq!(a().place.unwrap()[..4], [want.left, want.top, 1120, 1200], "모니터 {},{} 글꼴 {}", r.left, r.top, a().f.dpi);
    }
} }
/// 폴더를 여는 사이에 닫기가 끼어들어도 꺼지지 않고 끝난다.
#[test] #[ignore] fn close_while_opening() { unsafe {
    let h = setup(&four()); run(800);
    PostMessageW(h, WM_CLOSE, 0, 0); set_split(4); run(500);
    assert!(a().main.is_null() && IsWindow(h) == 0);
} }
/// 폴더를 여는 사이에 「나누지 않기」를 눌러도 목록이 겹치지 않는다.
#[test] #[ignore] fn split_while_opening() { unsafe {
    let h = setup(&four()); run(800); draw();
    let r = a().hit_rect(&Hit::Split(1)).unwrap(); tap(h, r.left + 5, r.top + 5);
    set_split(4); run(500);
    assert_eq!(shown().len(), a().split, "나눔 {} 보임 {:?}", a().split, shown());
} }
/// 처음 여는 탭을 눌렀다 떼도 마우스가 붙잡히지 않는다.
#[test] #[ignore] fn press_is_released() { unsafe {
    let h = setup(&format!("나눔=1,1\n창 위치=100,100,1600,1200,0\n창=0|{}|{}|{}", dir("가"), dir("나"), dir("다"))); run(800);
    for i in [1, 2] { draw(); let r = a().hit_rect(&Hit::Tab(0, i)).unwrap(); tap(h, r.left + 20, r.top + 20); run(600); assert!(a().press.is_none() && GetCapture() != h && a().panes[0].on == i, "탭 {i}") }
} }
/// 보기를 바꾸고 탭을 닫아도 기억한다.
#[test] #[ignore] fn look_is_kept() { unsafe {
    setup(&format!("나눔=1,1\n창 위치=100,100,1600,1200,0\n창=0|{}|{}", dir("가"), dir("나"))); run(1500);
    a().tab(0).view.as_ref().unwrap().set_look(&view::Look { mode: 1, size: 96, ..Default::default() }); run(500);
    close_tab(0, 0); assert_eq!(a().looks.len(), 1);
} }
/// 보기 단추로 고르는 여덟 가지가 모두 그대로 적용되고 기억된다.
#[test] #[ignore] fn every_view() { unsafe {
    setup(&format!("나눔=1,1\n창 위치=100,100,1600,1200,0\n창=0|{}", dir("가"))); run(1200);
    for (n, mode, size) in view::VIEWS {
        set_view(0, |l| view::Look { mode, size, ..l }); run(250);
        let l = a().tab(0).view.as_ref().unwrap().look().unwrap().1; assert_eq!((l.mode, if mode == 1 { l.size } else { size }), (mode, size), "{n}");
        a().save(); assert_eq!(a().looks.iter().map(|l| l.1.mode).collect::<Vec<_>>(), if mode == view::Look::default().mode { vec![] } else { vec![mode] }, "{n}");
    }
} }
/// 정렬이 실제 목록의 순서를 바꾸고 기억된다. 보기를 바꿔도 정렬은 남는다.
#[test] #[ignore] fn every_sort() { unsafe {
    let d = dir("정렬"); std::fs::create_dir_all(&d).unwrap();
    for (n, size, day) in [("가.txt", 30, 2), ("나.abc", 10, 3), ("다.zzz", 20, 1)] { let f = std::fs::File::create(format!("{d}\\{n}")).unwrap(); f.set_len(size * 1024).unwrap(); f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + day * 86400)).unwrap(); }
    setup(&format!("나눔=1,1\n창 위치=100,100,1600,1200,0\n창=0|{d}")); run(1200);
    let order = || a().tab(0).view.as_ref().unwrap().shown().iter().map(|p| p.rsplit('\\').next().unwrap().chars().next().unwrap()).collect::<String>();
    for (pid, down, want) in [(10, false, "가나다"), (10, true, "다나가"), (14, true, "나가다"), (14, false, "다가나"), (12, true, "가다나"), (12, false, "나다가")] {
        set_view(0, |l| l.sort(pid, down)); run(300); assert_eq!(order(), want, "{pid} {down}");
        a().save(); assert_eq!(a().looks.iter().map(|l| (l.1.pid, l.1.down)).collect::<Vec<_>>(), if (pid, down) == (10, false) { vec![] } else { vec![(pid, down)] });
    }
    for (n, pid, down) in view::SORTS { set_view(0, |l| l.sort(pid, down)); run(200); let l = a().tab(0).view.as_ref().unwrap().look().unwrap().1; assert!(l.sorted_by(pid) && l.down == down, "{n} {l:?}"); }
    set_view(0, |l| view::Look { mode: 1, size: 96, ..l }); run(300); assert!(a().tab(0).view.as_ref().unwrap().look().unwrap().1.sorted_by(15));
} }
/// 이미 고른 폴더를 가운데 단추로 다시 눌러도 이름 고치기가 열리지 않는다.
#[test] #[ignore] fn middle_twice() { unsafe {
    setup(&format!("나눔=1,1\n창 위치=100,100,1600,1200,0\n창=0|{}\\d", root())); run(1500); focus(0);
    let l = GetFocus();
    let hit = |y: i32| { let at = (y << 16 | 80) as isize; PostMessageW(l, WM_MBUTTONDOWN, 1, at); PostMessageW(l, WM_MBUTTONUP, 0, at); };
    let y = (30..400).step_by(20).find(|y| { hit(*y); run(300); a().panes[0].tabs.len() > 1 }).expect("폴더");
    run(1200); hit(y); run(1800);
    assert!(a().panes[0].tabs.len() == 3 && class_of(GetFocus()) != "Edit", "탭 {} 초점 {}", a().panes[0].tabs.len(), class_of(GetFocus()));
} }
/// 쓰는 창이 바뀌면 글쇠를 받는 목록도 함께 바뀐다. 목록이 스스로 글쇠를 가져가도 파란 표시가 있는 창에 준다.
#[test] #[ignore] fn keys_follow_mark() { unsafe {
    setup(&four().replace("나눔=1,1", "나눔=2,1")); run(1500); focus(0);
    assert_eq!(pane_of(GetFocus()), Some(0));
    activate(1); step(1, -1); assert_eq!(pane_of(GetFocus()), Some(1), "뒤로 갈 곳이 없어도");
    a().panes[0].tabs[0].view.as_ref().unwrap().focus(); assert_eq!((pane_of(GetFocus()), a().active), (Some(0), 1));
    PostMessageW(GetFocus(), WM_KEYDOWN, VK_DOWN as usize, 1); run(300);
    assert_eq!(pane_of(GetFocus()), Some(1));
} }
/// 주소를 적을 때 나오는 목록을 마우스로 고른다.
#[test] #[ignore] fn suggestion_can_be_clicked() { unsafe {
    static mut SEEN: Vec<isize> = Vec::new();
    #[allow(static_mut_refs)] unsafe extern "system" fn each(h: HWND, _: LPARAM) -> i32 { SEEN.push(h as isize); EnumChildWindows(h, Some(each), 0); 1 }
    setup(&format!("나눔=1,1\n창 위치=100,100,1600,1200,0\n창=0|{}", dir("가"))); run(1200);
    SHAutoComplete(a().edit, SHACF_FILESYS_DIRS | SHACF_AUTOSUGGEST_FORCE_ON | SHACF_AUTOAPPEND_FORCE_OFF);
    edit_address(0); SetWindowTextW(a().edit, wide("").as_ptr());
    for c in format!("{}\\d\\", root()).encode_utf16() { SendMessageW(a().edit, WM_CHAR, c as usize, 1); run(15); }
    run(2000); EnumThreadWindows(windows_sys::Win32::System::Threading::GetCurrentThreadId(), Some(each), 0);
    #[allow(static_mut_refs)] let l = SEEN.iter().map(|d| *d as HWND).find(|d| class_of(*d) == "SysListView32" && class_of(GetParent(*d)).contains("Suggest")).expect("제안 목록");
    PostMessageW(l, WM_MOUSEMOVE, 0, (30 << 16 | 40) as isize); tap(l, 40, 30); run(1000);
    let mut b = [0u16; 300]; let n = GetWindowTextW(a().edit, b.as_mut_ptr(), 300) as usize;
    let t = String::from_utf16_lossy(&b[..n]);
    assert!(a().tab(0).path != dir("가") || a().editing.is_some() && ["가", "나", "다", "라"].iter().any(|n| same(&t, &dir(n))), "적는 중 {:?} 글 {t}", a().editing);
} }
/// 누를 수 있는 것들이 창을 벗어나거나 겹치지 않는다. 배율과 너비, 탭 수를 바꿔 가며 본다.
#[test] #[ignore] fn nothing_overlaps() { unsafe {
    let h = setup("나눔=1,1");
    let out = std::env::var("FOURFOLDER_PICTURES").ok();
    for (dpi, w, k, per, split) in [(192, 2400, 1200, 3, 4), (144, 1800, 900, 3, 4), (144, 1064, 1500, 3, 2), (120, 1500, 800, 2, 4), (168, 2100, 1100, 2, 4), (192, 2400, 1200, 25, 2), (192, 1120, 720, 3, 2), (192, 1120, 720, 9, 4), (96, 560, 400, 2, 4)] {
        SetWindowPos(h, null_mut(), 0, 0, w, k, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        a().f = crate::draw::Fonts::new(dpi); a().side = true; a().roots = vec!["C:\\x".into()];
        a().panes.clear(); a().split = 0; // 목록 부품 없이 그리기만 본다
        let one = |i: usize| { let mut t = tab_for_check(&dir(["가", "나"][i % 2])); t.icon = view::icon_of(&dir("가")); t };
        a().panes = (0..4).map(|_| Pane { tabs: (0..per).map(one).collect(), on: per - 1, first: 0 }).collect(); a().split = split; a().active = 1;
        a().rows = (0..5).map(|i| recent::Row::File(format!("C:\\작업\\원고\\원고 {i}화 고침.txt").into(), recent::now() - i * 9_000_000_000)).collect();
        for ratio in [0.5, 0.15] {
            a().ratio = (ratio, 0.5); draw();
            let name = format!("{dpi} {w}x{k} 탭{per} 나눔{split} 비율{ratio}");
            if let Some(o) = &out { picture(&format!("{o}\\{name}.bmp")) }
            let c = a().client();
            let solid: Vec<_> = a().hits.iter().filter(|h| !matches!(h.1, Hit::Tabs(_) | Hit::Address(_) | Hit::FavBar | Hit::Side | Hit::SplitX | Hit::SplitY | Hit::SplitBoth | Hit::TabClose(..))).collect();
            for (i, (r, x)) in solid.iter().enumerate() {
                assert!(r.left >= 0 && r.right <= c.right && r.left < r.right, "{name}: 벗어남 {x:?}");
                if let Hit::Tab(p, _) | Hit::TabNew(p) | Hit::TabMore(p) | Hit::Star(p) | Hit::Look(p) | Hit::Up(p) = x { let q = a().pane_rect(*p); assert!(r.left >= q.left && r.right <= q.right, "{name}: 창을 벗어남 {x:?}") }
                for (q, y) in &solid[..i] { if matches!((x, y), (Hit::Row(_), _) | (_, Hit::Row(_))) { continue } assert!(r.left >= q.right || q.left >= r.right || r.top >= q.bottom || q.top >= r.bottom, "{name}: 겹침 {x:?} {y:?}") }
            }
        }
    }
} }
unsafe fn picture(file: &str) {
    let c = a().client(); let s = GetDC(null_mut()); let dc = CreateCompatibleDC(s);
    let mut b: BITMAPINFO = std::mem::zeroed(); b.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: c.right, biHeight: -c.bottom, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
    let mut bits = null_mut(); SelectObject(dc, CreateDIBSection(s, &b, 0, &mut bits, null_mut(), 0));
    paint::paint(dc, c); GdiFlush();
    let px = std::slice::from_raw_parts(bits as *const u8, (c.right * c.bottom * 4) as usize);
    let mut o = vec![b'B', b'M']; o.extend(((54 + px.len()) as u32).to_le_bytes()); o.extend([0; 4]); o.extend(54u32.to_le_bytes());
    for v in [40i32, c.right, -c.bottom] { o.extend(v.to_le_bytes()) } o.extend([1, 0, 32, 0]); o.extend([0; 24]); o.extend(px);
    std::fs::write(file, o).unwrap();
}
/// 닿지 않는 네트워크 폴더가 섞여 있어도 오래 멈추지 않는다(192.0.2.1 은 어디에도 없는 시험용 주소).
#[test] #[ignore] fn dead_network_is_short() { unsafe {
    let t = std::time::Instant::now();
    setup(&format!("나눔=4,1\n창 위치=100,100,1600,1200,0\n창=0|\\\\192.0.2.1\\글\\원고|{}\n창=0|\\\\192.0.2.1\\글\\자료\n창=0|{}\n창=0|{}", dir("가"), dir("나"), dir("다")));
    let first = t.elapsed().as_millis(); run(500);
    assert!(first < 4500 && !a().tab(0).note.is_empty() && shown() == [2, 3], "{first}ms 보임 {:?}", shown());
    println!("{first}ms");
} }
/// 설정 파일이 잠겼거나 깨졌을 때 덮어써 잃지 않는다.
#[test] #[ignore] fn settings_survive() {
    use std::os::windows::fs::OpenOptionsExt;
    let (f, copy) = (settings::file(), settings::file().with_file_name("설정_사본.txt"));
    let good = "나눔=2,1\r\n즐겨찾기=글|C:\\\r\n새 버전 확인=끔\r\n";
    assert!(settings::load().unwrap().0.favorites.is_empty()); // 파일이 없으면 처음 상태
    std::fs::write(&f, good).unwrap(); assert_eq!(settings::load().unwrap().0.favorites.len(), 1); assert!(copy.exists());
    let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&f).unwrap(); assert!(settings::load().is_err()); drop(lock);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), good);
    for bad in [&[0u8; 200][..], b"", b"\xB3\xAA=2"] { std::fs::write(&f, bad).unwrap(); let (s, say) = settings::load().unwrap(); assert!(s.favorites.len() == 1 && !s.update.daily && say.is_some()); assert_eq!(std::fs::read(f.with_file_name("설정_깨짐.txt")).unwrap(), bad); }
    assert!(settings::save(&settings::parse(good)) && settings::load().unwrap().1.is_none());
}
