//! 탐색기 목록 둘레의 화면 — 즐겨찾기 막대, 탭, 주소, 방금 바뀐 파일. 그리면서 누를 수 있는 곳을 `hits` 에 적는다.

use crate::app::*;
use crate::draw::*;
use crate::recent::{self, Row};
use std::path::Path;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;

fn mid(r: &RECT) -> i32 { (r.top + r.bottom) / 2 }

/// 주소 막대에 보일 단계들과, 누르면 갈 폴더.
fn crumbs(path: &str, name: &str) -> Vec<(String, String)> {
    let b = path.as_bytes();
    let unc = path.starts_with(r"\\");
    if !(unc || b.len() > 1 && b[0].is_ascii_alphabetic() && b[1] == b':') { return vec![(name.into(), path.into())] }
    let mut out: Vec<(String, String)> = Vec::new();
    let mut so_far = String::new();
    for (i, s) in path.trim_start_matches('\\').split('\\').filter(|s| !s.is_empty()).enumerate() {
        if i == 0 { so_far = if unc { format!(r"\\{s}") } else { format!(r"{s}\") } } else { if !so_far.ends_with('\\') { so_far.push('\\') } so_far.push_str(s) }
        // `\\서버` 만으로는 갈 수 없으므로 공유 폴더까지를 첫 단계로.
        if unc && i == 1 { out.clear(); out.push((so_far.clone(), so_far.clone())) } else { out.push((s.into(), so_far.clone())) }
    }
    out
}

/// 뒤쪽 폴더가 보이게 앞을 줄인 경로.
fn tail(path: &Path, w: i32, f: &Fonts) -> String {
    let parts: Vec<String> = path.iter().map(|p| p.to_string_lossy().trim_end_matches('\\').to_string()).filter(|p| !p.is_empty()).collect();
    for i in 0..parts.len() {
        let s = format!("{}{}", if i > 0 { "… › " } else { "" }, parts[i..].join(" › "));
        if f.width(&s) <= w { return s }
    }
    parts.last().cloned().unwrap_or_default()
}

pub fn paint(dc: HDC, clip: RECT) {
    let c = Canvas::new(dc, clip, a().f);
    let mut hits = Vec::new();
    let r = a().client();
    c.fill(r, BACK);
    top(&c, r, &mut hits);
    for p in 0..a().split { pane(&c, p, &mut hits) }
    // 나눈 창 사이를 끌어 크기를 바꾼다.
    let (f, (x, y), g) = (a().field(), a().cross(), a().gap() / 2 + 1);
    if a().split >= 2 { hits.push((rect(x - g, f.top, x + g, f.bottom), Hit::SplitX)) }
    if a().split == 4 {
        hits.push((rect(f.left, y - g, f.right, y + g), Hit::SplitY));
        hits.push((rect(x - g, y - g, x + g, y + g), Hit::SplitBoth));
    }
    if a().side { side(&c, &mut hits) }
    if a().dragging { drag_mark(&c, &hits) }
    a().hits = hits;
}

type Hits = Vec<(RECT, Hit)>;
fn on(h: &Hit) -> bool { a().hover.as_ref() == Some(h) && !a().dragging }

/// 그림 단추 하나.
fn button(c: &Canvas, r: RECT, g: &str, h: Hit, live: bool, lit: bool, hits: &mut Hits) {
    if live && on(&h) { c.round(r, 4, true, HOVER) } else if lit { c.round(r, 4, true, FIELD) }
    c.glyph(g, r, if live { TEXT } else { FAINT });
    if live { hits.push((r, h)) }
}

fn top(c: &Canvas, all: RECT, hits: &mut Hits) {
    let s = a().s(1).max(1);
    let (t, b) = (a().s(6), a().bar_h() - a().s(5));
    // 오른쪽부터 — 더 보기, 나눔, 방금 바뀐 파일, 묶음
    let mut x = all.right - a().s(8);
    let mut place = |w: i32| { x -= w; rect(x, t, x + w, b) };
    button(c, place(a().s(34)), "\u{E712}", Hit::More, true, false, hits);
    for n in [4, 2, 1] {
        let r = place(a().s(32));
        let (me, lit) = (Hit::Split(n), a().split == n);
        if on(&me) { c.round(r, 4, true, HOVER) } else if lit { c.round(r, 4, true, FIELD) }
        let (w, h) = (a().s(16), a().s(12));
        let q = rect((r.left + r.right - w) / 2, mid(&r) - h / 2, (r.left + r.right - w) / 2 + w, mid(&r) - h / 2 + h);
        let ink = if lit { BLUE } else { TEXT };
        c.round(q, 2, true, ink);
        let back = if on(&me) { HOVER } else if lit { FIELD } else { BACK };
        let (cx, cy, k) = ((q.left + q.right) / 2, (q.top + q.bottom) / 2, s.max(1));
        let hole = |l, t, r, b| c.fill(rect(l, t, r, b), back);
        let (l, t2, r2, b2) = (q.left + k, q.top + k, q.right - k, q.bottom - k);
        match n {
            1 => hole(l, t2, r2, b2),
            2 => { hole(l, t2, cx - k / 2, b2); hole(cx + k - k / 2, t2, r2, b2) }
            _ => for (y1, y2) in [(t2, cy - k / 2), (cy + k - k / 2, b2)] { hole(l, y1, cx - k / 2, y2); hole(cx + k - k / 2, y1, r2, y2) },
        }
        hits.push((r, me));
    }
    let word = |w: RECT, g: &str, name: &str, h: Hit, lit: bool, hits: &mut Hits| {
        if on(&h) { c.round(w, 4, true, HOVER) } else if lit { c.round(w, 4, true, FIELD) }
        c.glyph(g, rect(w.left + a().s(6), w.top, w.left + a().s(26), w.bottom), if lit { BLUE } else { TEXT });
        c.text(name, rect(w.left + a().s(30), w.top, w.right, w.bottom), TEXT);
        hits.push((w, h));
    };
    // 창이 좁으면 글자를 빼고 그림만 둔다.
    let wide = all.right > a().s(760);
    let mut named = |g: &str, name: &str, h: Hit, lit: bool, hits: &mut Hits| {
        place(a().s(4));
        if wide { word(place(a().f.width(name) + a().s(38)), g, name, h, lit, hits) } else { button(c, place(a().s(34)), g, h, true, lit, hits) }
    };
    named("\u{E823}", "방금 바뀐 파일", Hit::Recent, a().side, hits);
    named("\u{E81E}", "폴더 묶음", Hit::Groups, false, hits);

    // 즐겨찾기
    let end = x - a().s(8);
    let mut x = a().s(8);
    hits.push((rect(0, 0, end, a().bar_h()), Hit::FavBar));
    if a().drop_on { c.round(rect(x, t, end, b), 4, true, 0x2F4450) }
    if a().favorites.is_empty() {
        c.text("자주 쓰는 폴더를 여기로 끌어 놓거나, 주소 막대의 별표를 누르세요.", rect(x + a().s(4), t, end, b), DIM);
    }
    let n = a().favorites.len();
    for (i, f) in a().favorites.iter().enumerate() {
        let w = (a().f.width(&f.name) + a().s(38)).min(a().s(190));
        let more = if i + 1 < n { a().s(34) } else { 0 };
        if x + w + more > end {
            button(c, rect(x, t, x + a().s(30), b), "\u{E70D}", Hit::FavMore, true, false, hits);
            break;
        }
        let r = rect(x, t, x + w, b);
        if on(&Hit::Fav(i)) { c.round(r, 4, true, HOVER) }
        c.image(f.icon, x + a().s(8), mid(&r));
        c.text(&f.name, rect(x + a().s(30), t, x + w - a().s(4), b), TEXT);
        hits.push((r, Hit::Fav(i)));
        x += w + a().s(2);
    }
}

fn pane(c: &Canvas, p: usize, hits: &mut Hits) {
    let r = a().pane_rect(p);
    let s = a().s(1).max(1);
    let me = a().active == p;
    let (tb, nb) = (r.top + a().tabs_h(), r.top + a().tabs_h() + a().nav_h());
    let n = a().panes[p].tabs.len() as i32;
    if n == 0 { return }
    hits.push((rect(r.left, r.top, r.right, tb), Hit::Tabs(p)));

    // 탭
    let least = a().s(56);
    let mut room = r.right - r.left - a().s(40);
    let many = n * least > room; // 다 들어가지 않으면 보이는 만큼만 그리고 나머지는 단추로 고른다
    if many { room -= a().s(30) }
    let show = if many { (room / least).max(1) } else { n };
    let w = (room / show).min(a().s(220)).max(a().s(20));
    let sel = a().panes[p].on as i32;
    let first = (a().panes[p].first as i32).clamp((sel - show + 1).max(0), sel).min(n - show);
    a().panes[p].first = first as usize;
    for (i, t) in a().panes[p].tabs.iter().enumerate().skip(first as usize).take(show as usize) {
        let i = i as i32;
        let q = rect(r.left + (i - first) * w, r.top + a().s(4), r.left + (i - first + 1) * w, tb);
        let (h, x) = (Hit::Tab(p, i as usize), Hit::TabClose(p, i as usize));
        let over = on(&h) || on(&x);
        if i == sel {
            c.round(q, 8, false, CARD);
            if me && a().split > 1 { c.fill(rect(q.left + a().s(9), q.top, q.right - a().s(9), q.top + a().s(3)), BLUE) }
        } else if over { c.round(rect(q.left + s, q.top + s, q.right - s, q.bottom - a().s(3)), 6, true, 0x2A2A2A) }
        else if i + 1 != sel && i + 1 != n { c.fill(rect(q.right - s, q.top + a().s(8), q.right, q.bottom - a().s(9)), LINE) }
        c.image(t.icon, q.left + a().s(10), mid(&q));
        let shut = w > a().s(80) && (i == sel || over);
        c.text(&t.name, rect(q.left + a().s(32), q.top, q.right - if shut { a().s(30) } else { a().s(6) }, q.bottom), if i == sel && (me || a().split == 1) { TEXT } else { DIM });
        hits.push((q, h));
        if shut {
            let k = rect(q.right - a().s(28), mid(&q) - a().s(11), q.right - a().s(6), mid(&q) + a().s(11));
            if on(&x) { c.round(k, 4, true, HOVER) }
            c.small_glyph("\u{E711}", k, TEXT);
            hits.push((k, x));
        }
    }
    let mut x = r.left + show * w;
    if many {
        let q = rect(x + a().s(2), r.top + a().s(5), x + a().s(28), tb - a().s(3));
        if on(&Hit::TabMore(p)) { c.round(q, 4, true, HOVER) }
        c.small_glyph("\u{E70D}", q, TEXT);
        hits.push((q, Hit::TabMore(p)));
        x += a().s(30);
    }
    let q = rect(x + a().s(4), r.top + a().s(5), (x + a().s(32)).min(r.right), tb - a().s(3));
    if on(&Hit::TabNew(p)) { c.round(q, 4, true, HOVER) }
    c.small_glyph("\u{E710}", q, TEXT);
    hits.push((q, Hit::TabNew(p)));

    // 뒤로·앞으로·위로·새로 고침
    c.fill(rect(r.left, tb, r.right, nb), CARD);
    // 쓰는 창에는 테두리를 둘러 어디에 열리고 지워지는지 바로 보이게 한다.
    if me && a().split > 1 {
        let (k, l, t) = (a().s(2), r.left + (sel - first) * w, r.left + (sel - first + 1) * w);
        for q in [rect(r.left - k, tb - k, l, tb), rect(t, tb - k, r.right + k, tb), rect(r.left - k, tb, r.left, r.bottom + k), rect(r.right, tb, r.right + k, r.bottom + k), rect(r.left, r.bottom, r.right, r.bottom + k)] { c.fill(q, EDGE) }
    }
    let t = a().tab(p);
    let (path, name, note) = (t.path.clone(), t.name.clone(), t.note.clone());
    for (i, (g, h, live)) in nav(p).into_iter().enumerate() {
        let x = r.left + a().s(6 + 34 * i as i32);
        button(c, rect(x, tb + a().s(5), x + a().s(32), nb - a().s(5)), g, h, live, false, hits);
    }
    // 주소
    let f = address_rect(p);
    c.round(f, 4, true, FIELD);
    hits.push((f, Hit::Address(p)));
    if look_fits(p) { button(c, rect(r.right - a().s(40), tb + a().s(5), r.right - a().s(6), nb - a().s(5)), "\u{E8A9}", Hit::Look(p), a().tab(p).note.is_empty(), false, hits) }
    let starry = f.right - f.left >= a().s(64);
    let star = rect(if starry { f.right - a().s(32) } else { f.right }, f.top + s, f.right - a().s(2), f.bottom - s);
    if a().editing != Some(p) {
        let steps = crumbs(&path, &name);
        let room = star.left - f.left - a().s(14);
        let size = |t: &str| a().f.width(t) + a().s(12);
        let arrow = a().s(14);
        // 뒤에서부터 들어가는 만큼 보인다.
        let (mut from, mut used) = (steps.len(), 0);
        while from > 0 {
            let w = size(&steps[from - 1].0) + arrow;
            if from < steps.len() && used + w > room - if from > 1 { a().s(20) } else { 0 } { break }
            used += w;
            from -= 1;
        }
        let mut x = f.left + a().s(6);
        if from > 0 { c.center("…", rect(x, f.top, x + a().s(18), f.bottom), DIM); x += a().s(18) }
        for (i, (t, to)) in steps.iter().enumerate().skip(from) {
            let w = size(t).min(star.left - x - a().s(2));
            if w < a().s(14) { break }
            let q = rect(x, f.top + a().s(3), x + w, f.bottom - a().s(3));
            let h = Hit::Crumb(p, to.clone());
            if i + 1 < steps.len() && on(&h) { c.round(q, 4, true, 0x484848) }
            c.text(t, rect(x + a().s(6), f.top, x + w, f.bottom), TEXT);
            if i + 1 < steps.len() {
                hits.push((q, h));
                c.small_glyph("\u{E76C}", rect(x + w, f.top, x + w + arrow, f.bottom), DIM);
            }
            x += w + arrow;
        }
    }
    let starred = a().starred(&path).is_some();
    if starry {
        if on(&Hit::Star(p)) { c.round(star, 4, true, 0x484848) }
        c.glyph(if starred { "\u{E735}" } else { "\u{E734}" }, star, if starred { STAR } else { DIM });
        hits.push((star, Hit::Star(p)));
    }

    let v = a().view_rect(p);
    c.fill(v, VIEW);
    if !note.is_empty() { c.lines(&note, rect(v.left + a().s(20), v.top + a().s(50), v.right - a().s(20), v.bottom), DIM) }
}

fn side(c: &Canvas, hits: &mut Hits) {
    let r = a().side_rect();
    let s = a().s(1).max(1);
    let head = side_top();
    let left = r.left + a().s(2);
    c.fill(rect(left, r.top, r.right, r.bottom), VIEW);
    hits.push((rect(left, r.top, r.right, r.bottom), Hit::Side));
    let (rh, now) = (row_h(), recent::now());
    for (i, row) in a().rows.iter().enumerate() {
        let y = head + i as i32 * rh - a().scroll;
        if y + rh < head || y > r.bottom { continue }
        let q = rect(left + a().s(6), y + s, r.right - a().s(12), y + rh - s);
        if on(&Hit::Row(i)) && a().mouse.1 >= head { c.round(q, 4, true, CARD) }
        match row {
            Row::File(f, t) => {
                let when = recent::ago(*t, now);
                let w = a().f.width(&when) + a().s(14);
                let half = q.top + a().s(23);
                c.text(&f.file_name().unwrap_or_default().to_string_lossy(), rect(q.left + a().s(8), q.top + a().s(2), q.right - w, half), TEXT);
                c.right(&when, rect(q.right - w, q.top + a().s(2), q.right - a().s(6), half), if when == "방금" { BLUE } else { DIM });
                c.text(&tail(f.parent().unwrap_or(Path::new("")), q.right - q.left - a().s(18), &a().f), rect(q.left + a().s(8), half - a().s(2), q.right - a().s(6), q.bottom), DIM);
            }
            Row::More(d, n) => c.text(&format!("「{}」에서 바뀐 파일 {n}개 더 보기", d.file_name().unwrap_or_default().to_string_lossy()), rect(q.left + a().s(8), q.top, q.right - a().s(6), q.bottom), BLUE),
        }
        hits.push((rect(q.left, q.top.max(head), q.right, q.bottom), Hit::Row(i)));
    }
    // 머리는 목록 위에 덮어 그린다.
    c.fill(rect(left, r.top, r.right, head), VIEW);
    hits.push((rect(left, r.top, r.right, head), Hit::Side));
    c.bold("방금 바뀐 파일", rect(left + a().s(14), r.top, r.right, head), TEXT);
    let x = r.right - a().s(10);
    button(c, rect(x - a().s(32), r.top + a().s(5), x, head - a().s(5)), "\u{E711}", Hit::SideClose, true, false, hits);
    button(c, rect(x - a().s(66), r.top + a().s(5), x - a().s(34), head - a().s(5)), "\u{E713}", Hit::SideGear, true, false, hits);
    if a().scanning { c.right("훑는 중…", rect(left, r.top, x - a().s(74), head), DIM) }

    if a().roots.is_empty() {
        c.lines("작업 폴더를 정해 두면 그 안에서\n방금 바뀐 파일을 시간순으로 보입니다.", rect(left + a().s(10), head + a().s(30), r.right - a().s(10), head + a().s(90)), DIM);
        let q = rect(left + a().s(40), head + a().s(100), r.right - a().s(40), head + a().s(134));
        c.round(q, 4, true, if on(&Hit::SideAdd) { HOVER } else { FIELD });
        c.center("지금 폴더를 작업 폴더로 더하기", q, TEXT);
        hits.push((q, Hit::SideAdd));
    } else if a().rows.is_empty() && !a().scanning {
        c.lines("바뀐 파일이 없습니다.", rect(left + a().s(10), head + a().s(30), r.right - a().s(10), head + a().s(90)), DIM);
    }
    let (all, see) = (a().rows.len() as i32 * rh, r.bottom - head);
    if all > see && see > 0 {
        let k = (see as i64 * see as i64 / all as i64).max(a().s(24) as i64) as i32;
        let y = head + ((see - k) as i64 * a().scroll as i64 / (all - see) as i64) as i32;
        c.round(rect(r.right - a().s(7), y, r.right - a().s(3), y + k), 2, true, 0x6A6A6A);
    }
}

/// 탭이나 즐겨찾기를 끌 때 놓일 곳을 보인다.
fn drag_mark(c: &Canvas, hits: &Hits) {
    let (x, y) = a().mouse;
    let Some((h, ..)) = &a().press else { return };
    let s = a().s(2).max(2);
    if let Some((r, _)) = drop_slot(h, x, y, hits) { c.fill(rect(r - s / 2, a().mark_y(h, x, y).0, r + s - s / 2, a().mark_y(h, x, y).1), BLUE) }
}

/// 끌던 것이 놓일 곳. 선을 그을 x 와 (창, 차례).
pub fn drop_slot(h: &Hit, x: i32, y: i32, hits: &Hits) -> Option<(i32, (usize, usize))> {
    let fits = |k: &Hit| match h { Hit::Tab(..) => matches!(k, Hit::Tab(..) | Hit::Tabs(_) | Hit::TabNew(_) | Hit::TabMore(_)), Hit::Fav(_) => matches!(k, Hit::Fav(_) | Hit::FavBar), _ => false };
    let (r, k) = hits.iter().rev().filter(|i| fits(&i.1)).find(|i| inside(&i.0, x, y))?;
    let after = x > (r.left + r.right) / 2;
    let line = if after { r.right } else { r.left };
    Some(match k {
        Hit::Tab(p, i) => (line, (*p, i + after as usize)),
        Hit::Fav(i) => (line, (0, i + after as usize)),
        Hit::Tabs(p) | Hit::TabNew(p) | Hit::TabMore(p) => {
            let n = a().panes[*p].tabs.len();
            (hits.iter().filter(|i| matches!(i.1, Hit::Tab(q, _) if q == *p)).map(|i| i.0.right).max().unwrap_or(r.left), (*p, n))
        }
        _ => { let n = hits.iter().filter(|i| matches!(i.1, Hit::Fav(_))).count(); (hits.iter().find(|i| n > 0 && i.1 == Hit::Fav(n - 1)).map_or(r.left, |i| i.0.right), (0, n)) }
    })
}

impl App {
    fn mark_y(&self, h: &Hit, x: i32, y: i32) -> (i32, i32) {
        match h {
            Hit::Fav(_) => (self.s(8), self.bar_h() - self.s(7)),
            _ => { let p = (0..self.split).find(|p| inside(&self.pane_rect(*p), x, y)).unwrap_or(0); let t = self.pane_rect(p).top; (t + self.s(6), t + self.tabs_h()) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::crumbs;
    #[test]
    fn steps() {
        let v = |p: &str| crumbs(p, "이름").into_iter().map(|c| format!("{}→{}", c.0, c.1)).collect::<Vec<_>>();
        assert_eq!(v(r"C:\가\나"), [r"C:→C:\", r"가→C:\가", r"나→C:\가\나"]);
        assert_eq!(v(r"\\서버\공유\가"), [r"\\서버\공유→\\서버\공유", r"가→\\서버\공유\가"]);
        assert_eq!(v("::{X}"), ["이름→::{X}"]);
    }
}
