//! 실행 파일 옆의 「설정.txt」 — 열어 둔 폴더, 즐겨찾기, 폴더 묶음, 작업 폴더. 한 줄에 하나씩 사람이 읽을 수 있게 적는다.

use crate::update::Saved as Update;
use crate::view::Look;
use std::path::PathBuf;

/// 창 나눔 하나의 상태. 나누지 않아 가려진 창의 탭도 함께 적는다.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Screen { pub split: usize, pub active: usize, pub panes: Vec<(usize, Vec<String>)> }

#[derive(Clone, PartialEq)]
pub struct Settings {
    /// x, y, 너비, 높이, 최대화.
    pub place: Option<[i32; 5]>,
    pub ratio: (f64, f64),
    pub screen: Screen,
    pub favorites: Vec<(String, String)>,
    pub groups: Vec<(String, Screen)>,
    pub recent: bool,
    pub roots: Vec<String>,
    /// 「방금 바뀐 파일」이 읽지 않는 폴더.
    pub skips: Vec<String>,
    /// 폴더마다의 보기 방식. 오래된 것부터.
    pub looks: Vec<(String, Look)>,
    pub update: Update,
}

pub fn test() -> bool { std::env::var_os("FOURFOLDER_DATA").is_some() }

pub fn file() -> PathBuf {
    match std::env::var_os("FOURFOLDER_DATA") {
        Some(d) => PathBuf::from(d).join("설정.txt"), // 시험용
        None => std::env::current_exe().unwrap_or_default().with_file_name("설정.txt"),
    }
}

fn pane(v: &str) -> (usize, Vec<String>) {
    let mut p = v.split('|');
    let on = p.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let tabs: Vec<_> = p.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    (on.min(tabs.len().max(1) - 1), tabs)
}
fn split(v: &str) -> (usize, usize) {
    let mut p = v.split(',').map(|s| s.trim().parse().unwrap_or(0));
    let n = match p.next() { Some(2) => 2, Some(4) => 4, _ => 1 };
    (n, p.next().unwrap_or(1).clamp(1, n) - 1)
}

pub fn parse(text: &str) -> Settings {
    let mut s = Settings {
        place: None, ratio: (0.5, 0.5), screen: Screen { split: 1, ..Default::default() }, favorites: vec![], groups: vec![], recent: false, roots: vec![], skips: vec![], looks: vec![],
        update: Update { daily: true, checked: String::new(), noticed: String::new() },
    };
    for l in text.lines() {
        let Some((k, v)) = l.trim_start_matches('\u{feff}').split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "창 위치" => {
                let n: Vec<i32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                s.place = n.try_into().ok();
            }
            "나눔 비율" => if let Some((a, b)) = v.split_once(',') {
                let f = |t: &str| t.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.5).clamp(0.15, 0.85);
                s.ratio = (f(a), f(b));
            },
            "나눔" => (s.screen.split, s.screen.active) = split(v),
            "창" => s.screen.panes.push(pane(v)),
            "즐겨찾기" => if let Some((n, p)) = v.split_once('|') { s.favorites.push((n.trim().into(), p.trim().into())) },
            "묶음" => s.groups.push((v.into(), Screen { split: 1, ..Default::default() })),
            "묶음 나눔" => if let Some(g) = s.groups.last_mut() { (g.1.split, g.1.active) = split(v) },
            "묶음 창" => if let Some(g) = s.groups.last_mut() { g.1.panes.push(pane(v)) },
            "방금 바뀐 파일" => s.recent = v == "보기",
            "작업 폴더" if !v.is_empty() => s.roots.push(v.into()),
            "읽지 않는 폴더" if !v.is_empty() => s.skips.push(v.into()),
            "보기" => if let Some((l, p)) = v.split_once('|') { if let Some(l) = Look::parse(l) { s.looks.push((p.into(), l)) } },
            "새 버전 확인" => s.update.daily = v != "끔",
            "확인한 날" => s.update.checked = v.into(),
            "새 버전" => s.update.noticed = v.into(),
            _ => {}
        }
    }
    s
}

pub fn text(s: &Settings) -> String {
    let mut o = String::new();
    let mut put = |k: &str, v: String| { o.push_str(k); o.push('='); o.push_str(&v.replace(['\r', '\n'], " ")); o.push_str("\r\n") };
    if let Some(p) = s.place { put("창 위치", p.map(|n| n.to_string()).join(",")) }
    put("나눔 비율", format!("{:.3},{:.3}", s.ratio.0, s.ratio.1));
    let screen = |put: &mut dyn FnMut(&str, String), before: &str, c: &Screen| {
        put(&format!("{before}나눔"), format!("{},{}", c.split, c.active + 1));
        for (on, tabs) in &c.panes { put(&format!("{before}창"), format!("{on}|{}", tabs.join("|"))) }
    };
    screen(&mut put, "", &s.screen);
    for (n, p) in &s.favorites { put("즐겨찾기", format!("{}|{p}", n.replace('|', " "))) }
    for (n, c) in &s.groups { put("묶음", n.clone()); screen(&mut put, "묶음 ", c) }
    put("방금 바뀐 파일", if s.recent { "보기" } else { "숨김" }.into());
    for p in &s.roots { put("작업 폴더", p.clone()) }
    for p in &s.skips { put("읽지 않는 폴더", p.clone()) }
    for (p, l) in &s.looks { put("보기", format!("{}|{p}", l.text())) }
    put("새 버전 확인", if s.update.daily { "켬" } else { "끔" }.into());
    put("확인한 날", s.update.checked.clone());
    put("새 버전", s.update.noticed.clone());
    o
}

/// 읽은 글이 설정으로 보이면 그 글. 메모장이 UTF-16 으로 저장한 것도 읽는다.
fn decode(b: &[u8]) -> Option<String> {
    let wide = |f: fn([u8; 2]) -> u16| String::from_utf16(&b[2..].chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>()).ok();
    let t = match b { [0xFF, 0xFE, ..] => wide(u16::from_le_bytes), [0xFE, 0xFF, ..] => wide(u16::from_be_bytes), _ => String::from_utf8(b.to_vec()).ok() }?;
    (t.contains('=') && !t.contains('\0')).then_some(t)
}
fn beside(name: &str) -> PathBuf { file().with_file_name(name) }
const COPY: &str = "설정_사본.txt";
const BROKEN: &str = "설정_깨짐.txt";

/// 설정을 읽는다. 두 번째 값은 쓰는 사람에게 알릴 말. 파일이 없을 때만 처음 상태로 시작하고, 읽지 못하면 덮어쓰지 않게 `Err` 로 알린다.
pub fn load() -> Result<(Settings, Option<String>), String> {
    let mut tries = 0;
    let b = loop {
        match std::fs::read(file()) {
            Ok(b) => break b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((parse(""), None)),
            Err(e) if tries == 20 => return Err(format!("설정 파일을 읽을 수 없습니다.\n{}\n\n{e}\n\n다른 프로그램이 이 파일을 쓰고 있으면 닫은 뒤 다시 켜 주세요. 설정은 그대로 있습니다.", file().display())),
            Err(_) => { tries += 1; std::thread::sleep(std::time::Duration::from_millis(100)) }
        }
    };
    if let Some(t) = decode(&b) {
        if std::fs::read(beside(COPY)).ok().as_ref() != Some(&b) { let _ = std::fs::write(beside(COPY), &b); }
        return Ok((parse(&t), None));
    }
    let old = std::fs::read(beside(COPY)).ok().and_then(|b| decode(&b));
    if b.is_empty() && old.is_none() { return Ok((parse(""), None)) }
    // 깨진 것도 버리지 않고 옆에 둔다.
    if let Err(e) = std::fs::write(beside(BROKEN), &b) { return Err(format!("설정 파일이 깨졌는데 옆에 옮겨 둘 수 없습니다.\n{}\n\n{e}", file().display())) }
    let what = if old.is_some() { "지난번에 켰을 때의 설정으로 되돌렸습니다." } else { "처음 상태로 시작합니다." };
    Ok((parse(&old.unwrap_or_default()), Some(format!("설정 파일이 깨져 있어 {what}\n\n깨진 파일은 「{BROKEN}」로 남겨 두었습니다."))))
}

/// 옆에 다 쓴 뒤 바꾼다. 쓰다가 꺼지거나 정전이 되어도 앞의 설정이 남는다.
pub fn save(s: &Settings) -> bool {
    let tmp = file().with_extension("tmp");
    let write = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut f, text(s).as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, file())
    };
    let ok = write().is_ok();
    if !ok { let _ = std::fs::remove_file(&tmp); }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let mut s = parse("");
        assert_eq!((s.screen.split, s.ratio), (1, (0.5, 0.5)));
        s.place = Some([-5, 10, 900, 700, 1]);
        s.ratio = (0.3, 0.7);
        s.screen = Screen { split: 4, active: 2, panes: vec![(1, vec![r"C:\가".into(), r"D:\나 다".into()]), (0, vec![]), (0, vec!["::{20D04FE0-3AEA-1069-A2D8-08002B30309D}".into()])] };
        s.favorites = vec![("원고=첫째".into(), r"C:\가=나".into())];
        s.groups = vec![("원고".into(), s.screen.clone()), ("빈 것".into(), Screen { split: 2, active: 1, panes: vec![] })];
        s.recent = true;
        s.roots = vec![r"C:\일".into()];
        s.skips = vec![r"D:\개인".into()];
        s.looks = vec![(r"C:\가".into(), Look { mode: 1, size: 96, down: true, ..Look::default() })];
        assert!(parse(&text(&s)) == s);
    }
    #[test]
    fn broken() {
        let s = parse("나눔=7,9\n창=99|C:\\가\n창=\n나눔 비율=NaN,9\n창 위치=1,2\n묶음 창=0|x\n보기=9,1,2|C:\\\n보기=4,16,엉터리,1,0|C:\\\n엉뚱한 줄");
        assert_eq!(s.screen, Screen { split: 1, active: 0, panes: vec![(0, vec!["C:\\가".into()]), (0, vec![])] });
        assert_eq!((s.ratio, s.place, s.groups.len() + s.looks.len()), ((0.5, 0.85), None, 0));
    }
    #[test]
    fn reading_bytes() {
        let u16s = |f: fn(u16) -> [u8; 2]| "\u{feff}나눔=2,1".encode_utf16().flat_map(f).collect::<Vec<u8>>();
        for b in ["나눔=2,1".as_bytes().to_vec(), u16s(u16::to_le_bytes), u16s(u16::to_be_bytes)] { assert_eq!(parse(&decode(&b).unwrap()).screen.split, 2) }
        for b in [&b""[..], &[0; 300], b"\xB3\xAA\xB4\xAE=2,1", b"\xFF\xFE"] { assert!(decode(b).is_none()) }
    }
}
