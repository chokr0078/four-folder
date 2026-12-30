//! 화면 그리기 — 윈도우 11 탐색기를 닮은 어두운 색, 둥근 모서리, 글자, 아이콘 글꼴.

use std::ptr::null_mut;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::{Gdi::*, GdiPlus::*};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// 0xRRGGBB
pub const BACK: u32 = 0x202020;
/// 고른 탭과 주소 막대.
pub const CARD: u32 = 0x2D2D2D;
pub const FIELD: u32 = 0x383838;
pub const HOVER: u32 = 0x3D3D3D;
/// 탐색기 목록의 바탕. 목록이 뜨기 전에도 같은 색을 칠해 번쩍이지 않게 한다.
pub const VIEW: u32 = 0x191919;
/// 쓰는 창의 테두리.
pub const EDGE: u32 = 0x2F6F8F;
pub const LINE: u32 = 0x3A3A3A;
pub const TEXT: u32 = 0xF2F2F2;
pub const DIM: u32 = 0xA0A0A0;
pub const FAINT: u32 = 0x5C5C5C;
/// 윈도우 11 어두운 화면의 강조색.
pub const BLUE: u32 = 0x60CDFF;
pub const STAR: u32 = 0xFFC83D;

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
pub const fn bgr(c: u32) -> COLORREF { (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 }
pub fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT { RECT { left: l, top: t, right: r, bottom: b } }
pub fn inside(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

pub fn start() {
    unsafe {
        let mut token = 0;
        let mut i: GdiplusStartupInput = std::mem::zeroed();
        i.GdiplusVersion = 1;
        GdiplusStartup(&mut token, &i, null_mut());
    }
}

#[derive(Clone, Copy)]
pub struct Fonts { pub body: HFONT, pub bold: HFONT, pub icon: HFONT, pub tiny: HFONT, pub dpi: i32 }

impl Fonts {
    pub fn new(dpi: i32) -> Fonts {
        unsafe {
            let make = |size: i32, weight, face| CreateFontW(-(size * dpi / 96), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, face);
            // 윈도우 11 의 아이콘 글꼴. 윈도우 10 에는 없으므로 같은 글자 번호를 쓰는 옛 글꼴로 바꾼다.
            let dc = GetDC(null_mut());
            let f = make(14, 400, w!("Segoe Fluent Icons"));
            let old = SelectObject(dc, f);
            let mut face = [0u16; 64];
            let n = GetTextFaceW(dc, 64, face.as_mut_ptr()).max(1) as usize;
            let icons = if String::from_utf16_lossy(&face[..n - 1]) == "Segoe Fluent Icons" { w!("Segoe Fluent Icons") } else { w!("Segoe MDL2 Assets") };
            SelectObject(dc, old);
            DeleteObject(f);
            ReleaseDC(null_mut(), dc);
            Fonts { body: make(13, 400, w!("맑은 고딕")), bold: make(13, 700, w!("맑은 고딕")), icon: make(14, 400, icons), tiny: make(10, 400, icons), dpi }
        }
    }
    pub fn free(&self) { unsafe { for f in [self.body, self.bold, self.icon, self.tiny] { DeleteObject(f); } } }
    pub fn width(&self, s: &str) -> i32 {
        unsafe {
            let dc = GetDC(null_mut());
            let old = SelectObject(dc, self.body);
            let t: Vec<u16> = s.encode_utf16().collect();
            let mut z = std::mem::zeroed();
            GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut z);
            SelectObject(dc, old);
            ReleaseDC(null_mut(), dc);
            z.cx
        }
    }
}

/// 메모리에 그린 뒤 한 번에 옮기는 그림판.
pub struct Canvas { pub dc: HDC, to: HDC, area: RECT, bmp: HBITMAP, old: HGDIOBJ, g: *mut GpGraphics, f: Fonts }

impl Canvas {
    pub fn new(to: HDC, area: RECT, f: Fonts) -> Canvas {
        unsafe {
            let dc = CreateCompatibleDC(to);
            // 화면과 같은 그림판(CreateCompatibleBitmap)을 쓰면 GDI+ 가 그린 뒤 기준점이 0 으로 돌아가, 일부만 다시 그릴 때 글자와 아이콘이 밀린다.
            let mut head: BITMAPINFO = std::mem::zeroed();
            head.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: (area.right - area.left).max(1), biHeight: -(area.bottom - area.top).max(1), biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let bmp = CreateDIBSection(to, &head, DIB_RGB_COLORS, &mut null_mut(), null_mut(), 0);
            let old = SelectObject(dc, bmp);
            SetWindowOrgEx(dc, area.left, area.top, null_mut());
            SetBkMode(dc, TRANSPARENT as i32);
            let mut g = null_mut();
            GdipCreateFromHDC(dc, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            Canvas { dc, to, area, bmp, old, g, f }
        }
    }
    pub fn fill(&self, r: RECT, c: u32) { unsafe { SetDCBrushColor(self.dc, bgr(c)); FillRect(self.dc, &r, GetStockObject(DC_BRUSH)); } }
    /// 둥근 네모. `below` 가 거짓이면 위쪽 모서리만 둥글다.
    pub fn round(&self, r: RECT, radius: i32, below: bool, c: u32) {
        unsafe {
            let mut p = null_mut();
            GdipCreatePath(FillModeAlternate, &mut p);
            let d = (radius * self.f.dpi / 96 * 2).max(1);
            let (x, y, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
            GdipAddPathArcI(p, x, y, d, d, 180., 90.);
            GdipAddPathArcI(p, x + w - d, y, d, d, 270., 90.);
            if below {
                GdipAddPathArcI(p, x + w - d, y + h - d, d, d, 0., 90.);
                GdipAddPathArcI(p, x, y + h - d, d, d, 90., 90.);
            } else {
                GdipAddPathLineI(p, x + w, y + h, x, y + h);
            }
            GdipClosePathFigure(p);
            let mut b = null_mut();
            GdipCreateSolidFill(0xFF000000 | c, &mut b);
            GdipFillPath(self.g, b as _, p);
            GdipFlush(self.g, FlushIntentionSync);
            GdipDeleteBrush(b as _);
            GdipDeletePath(p);
        }
    }
    fn write(&self, font: HFONT, s: &str, mut r: RECT, c: u32, how: u32) {
        unsafe {
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, bgr(c));
            let t: Vec<u16> = s.encode_utf16().collect();
            DrawTextW(self.dc, t.as_ptr(), t.len() as i32, &mut r, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | how);
            SelectObject(self.dc, old);
        }
    }
    pub fn text(&self, s: &str, r: RECT, c: u32) { self.write(self.f.body, s, r, c, DT_LEFT | DT_END_ELLIPSIS) }
    pub fn right(&self, s: &str, r: RECT, c: u32) { self.write(self.f.body, s, r, c, DT_RIGHT) }
    pub fn center(&self, s: &str, r: RECT, c: u32) { self.write(self.f.body, s, r, c, DT_CENTER | DT_END_ELLIPSIS) }
    pub fn bold(&self, s: &str, r: RECT, c: u32) { self.write(self.f.bold, s, r, c, DT_LEFT | DT_END_ELLIPSIS) }
    pub fn glyph(&self, s: &str, r: RECT, c: u32) { self.write(self.f.icon, s, r, c, DT_CENTER) }
    pub fn small_glyph(&self, s: &str, r: RECT, c: u32) { self.write(self.f.tiny, s, r, c, DT_CENTER) }
    pub fn image(&self, i: HICON, x: i32, mid: i32) {
        let s = 16 * self.f.dpi / 96;
        unsafe { DrawIconEx(self.dc, x, mid - s / 2, i, s, s, 0, null_mut(), DI_NORMAL) };
    }
    /// 줄바꿈이 있는 글.
    pub fn lines(&self, s: &str, mut r: RECT, c: u32) {
        unsafe {
            let old = SelectObject(self.dc, self.f.body);
            SetTextColor(self.dc, bgr(c));
            DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, DT_WORDBREAK | DT_NOPREFIX | DT_CENTER | DT_EDITCONTROL);
            SelectObject(self.dc, old);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.g);
            let a = self.area;
            BitBlt(self.to, a.left, a.top, a.right - a.left, a.bottom - a.top, self.dc, a.left, a.top, SRCCOPY);
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 일부만 다시 그린 것이 전체를 그린 것과 화소까지 같다. 화면과 같은 그림판에 그려 본다.
    #[test] fn part_is_same_as_whole() {
        unsafe {
            start();
            let (w, h) = (400, 200);
            let f = Fonts::new(192);
            let screen = GetDC(null_mut());
            let page = || { let d = CreateCompatibleDC(screen); let b = CreateCompatibleBitmap(screen, w, h); SelectObject(d, b); d };
            let icon = LoadIconW(null_mut(), IDI_APPLICATION);
            let draw = |to, area| {
                let c = Canvas::new(to, area, f);
                c.fill(RECT { left: 0, top: 0, right: w, bottom: h }, BACK);
                for (x, y) in [(20, 20), (200, 20), (20, 110), (200, 110)] {
                    let r = RECT { left: x, top: y, right: x + 160, bottom: y + 64 };
                    c.round(r, 4, true, HOVER);
                    c.image(icon, x + 8, y + 32);
                    c.text("폴더", RECT { left: x + 50, ..r }, TEXT);
                    c.round(RECT { left: x + 120, top: y + 20, right: x + 150, bottom: y + 44 }, 2, true, BLUE);
                    c.fill(RECT { left: x + 124, top: y + 24, right: x + 146, bottom: y + 40 }, BACK);
                }
            };
            let (whole, part) = (page(), page());
            draw(whole, RECT { left: 0, top: 0, right: w, bottom: h });
            for a in [RECT { left: 200, top: 20, right: 360, bottom: 84 }, RECT { left: 20, top: 110, right: 180, bottom: 174 }, RECT { left: 210, top: 30, right: 390, bottom: 190 }] {
                draw(part, a);
                for y in a.top..a.bottom { for x in a.left..a.right { assert_eq!(GetPixel(whole, x, y), GetPixel(part, x, y), "{x},{y}") } }
            }
        }
    }
}
