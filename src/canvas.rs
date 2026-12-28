//! Drawing for the window of the recovery disk. WinPE has GDI, which writes Persian correctly but has no smooth
//! shapes, and neither Direct2D nor WebView2; so shapes are computed here and only the text comes from GDI.

use crate::disk::wide;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;

/// Vazirmatn (SIL Open Font License), reduced to the letters needed here.
const FONTS: [(&str, &[u8]); 2] =
    [("AWBack UI", include_bytes!("fonts/regular.ttf")), ("AWBack UI Bold", include_bytes!("fonts/bold.ttf"))];

pub fn load_fonts() {
    for (_, data) in FONTS {
        let count = 0u32;
        unsafe { AddFontMemResourceEx(data.as_ptr().cast(), data.len() as u32, null(), &count) };
    }
}

/// In units of the design, which the canvas scales to the screen.
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn inset(self, x: f32, y: f32) -> Rect {
        Rect::new(self.x + x, self.y + y, self.w - 2.0 * x, self.h - 2.0 * y)
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    /// Where a line begins: at the right in Persian.
    Start,
    Center,
    End,
    /// At the left in both languages, for the output of a tool.
    Left,
}

pub fn mix(a: u32, b: u32, part: f32) -> u32 {
    let channel = |shift: u32| {
        let (a, b) = ((a >> shift & 255) as f32, (b >> shift & 255) as f32);
        ((a + (b - a) * part).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    size: (i32, i32),
    pub scale: f32,
    /// The window is laid out from right to left; for English everything is drawn at the opposite side.
    pub mirrored: bool,
    /// Top and bottom of the part that may be drawn on, in pixels.
    clip: (i32, i32),
    fonts: RefCell<HashMap<(i32, bool), HFONT>>,
}

impl Canvas {
    pub fn new(target: HDC, width: i32, height: i32, scale: f32, mirrored: bool) -> Canvas {
        unsafe {
            let dc = CreateCompatibleDC(target);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            (info.bmiHeader.biWidth, info.bmiHeader.biHeight) = (width, -height);
            (info.bmiHeader.biPlanes, info.bmiHeader.biBitCount) = (1, 32);
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bits.is_null(), "no memory for the window");
            SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT as i32);
            Canvas { dc, bitmap, bits: bits.cast(), size: (width, height), scale, mirrored, clip: (0, height), fonts: RefCell::default() }
        }
    }

    pub fn show(&self, target: HDC) {
        unsafe { BitBlt(target, 0, 0, self.size.0, self.size.1, self.dc, 0, 0, SRCCOPY) };
    }

    /// Limits drawing to these heights until the next call; None allows all of it.
    pub fn clip(&mut self, part: Option<(f32, f32)>) {
        self.clip = part.map_or((0, self.size.1), |(top, bottom)| {
            (((top * self.scale) as i32).clamp(0, self.size.1), ((bottom * self.scale) as i32).clamp(0, self.size.1))
        });
        unsafe {
            SelectClipRgn(self.dc, null_mut());
            IntersectClipRect(self.dc, 0, self.clip.0, self.size.0, self.clip.1);
        }
    }

    pub fn rect(&self, r: Rect, radius: f32, color: u32) {
        let (k, r) = (self.scale, self.place(r));
        let (x0, y0, x1, y1) = (r.x * k, r.y * k, (r.x + r.w) * k, (r.y + r.h) * k);
        let radius = (radius * k).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        self.shape((x0, y0, x1, y1), color, |x, y| {
            let dx = (x0 + radius - x).max(x - x1 + radius);
            let dy = (y0 + radius - y).max(y - y1 + radius);
            dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
        });
    }

    /// Where a rectangle of the layout is on the screen.
    fn place(&self, r: Rect) -> Rect {
        if self.mirrored { Rect { x: self.size.0 as f32 / self.scale - r.x - r.w, ..r } } else { r }
    }

    /// A tick over a box.
    pub fn tick(&self, r: Rect, color: u32) {
        let r = self.place(r);
        let at = |x: f32, y: f32| (r.x + r.w * x, r.y + r.h * y);
        self.line(at(0.28, 0.52), at(0.44, 0.68), 2.6, color);
        self.line(at(0.44, 0.68), at(0.73, 0.35), 2.6, color);
    }

    /// A line with round ends.
    fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, color: u32) {
        let k = self.scale;
        let (ax, ay, bx, by, r) = (from.0 * k, from.1 * k, to.0 * k, to.1 * k, width * k / 2.0);
        self.shape((ax.min(bx) - r, ay.min(by) - r, ax.max(bx) + r, ay.max(by) + r), color, |x, y| {
            let (dx, dy) = (bx - ax, by - ay);
            let along = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            (x - ax - along * dx).hypot(y - ay - along * dy) - r
        });
    }

    /// Fills the pixels whose distance to the shape is negative, and those at its edge in part.
    fn shape(&self, (x0, y0, x1, y1): (f32, f32, f32, f32), color: u32, distance: impl Fn(f32, f32) -> f32) {
        // Text that GDI has not written yet would come out on top.
        unsafe { GdiFlush() };
        for y in (y0.floor() as i32).max(self.clip.0)..(y1.ceil() as i32).min(self.clip.1) {
            for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(self.size.0) {
                let cover = 0.5 - distance(x as f32 + 0.5, y as f32 + 0.5);
                if cover > 0.0 {
                    // x and y are inside the bitmap.
                    let pixel = unsafe { &mut *self.bits.add((y * self.size.0 + x) as usize) };
                    *pixel = if cover >= 1.0 { color } else { mix(*pixel, color, cover) };
                }
            }
        }
    }

    fn font(&self, size: f32, bold: bool) {
        let height = (size * self.scale).round() as i32;
        let font = *self.fonts.borrow_mut().entry((height, bold)).or_insert_with(|| {
            let name = wide(FONTS[bold as usize].0);
            let (charset, quality) = (DEFAULT_CHARSET as u32, ANTIALIASED_QUALITY as u32);
            unsafe { CreateFontW(-height, 0, 0, 0, FW_NORMAL as i32, 0, 0, 0, charset, 0, 0, quality, 0, name.as_ptr()) }
        });
        unsafe { SelectObject(self.dc, font) };
    }

    fn draw(&self, text: &str, r: &mut RECT, align: Align, flags: u32) {
        let align = match (align, self.mirrored) {
            (Align::Start, false) => DT_RIGHT | DT_RTLREADING,
            (Align::Center, false) => DT_CENTER | DT_RTLREADING,
            (Align::End, false) => DT_LEFT | DT_RTLREADING,
            (Align::Center, true) => DT_CENTER,
            (Align::End, true) => DT_RIGHT,
            (Align::Start, true) | (Align::Left, _) => DT_LEFT,
        };
        unsafe { DrawTextW(self.dc, wide(text).as_ptr(), -1, r, align | DT_NOPREFIX | flags) };
    }

    fn pixels(&self, r: Rect) -> RECT {
        let (k, r) = (|v: f32| (v * self.scale).round() as i32, self.place(r));
        RECT { left: k(r.x), top: k(r.y), right: k(r.x + r.w), bottom: k(r.y + r.h) }
    }

    /// One line, in the middle of the height; what does not fit ends with dots.
    pub fn text(&self, text: &str, r: Rect, size: f32, bold: bool, color: u32, align: Align) {
        self.font(size, bold);
        unsafe { SetTextColor(self.dc, color >> 16 | color & 0xff00 | (color & 255) << 16) };
        self.draw(text, &mut self.pixels(r), align, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    pub fn width(&self, text: &str, size: f32, bold: bool) -> f32 {
        self.font(size, bold);
        let mut r = RECT::default();
        self.draw(text, &mut r, Align::Left, DT_SINGLELINE | DT_CALCRECT);
        r.right as f32 / self.scale
    }

    /// Text of several lines, starting at the top of the rectangle.
    pub fn lines(&self, text: &str, r: Rect, size: f32, color: u32, align: Align) {
        self.font(size, false);
        unsafe { SetTextColor(self.dc, color >> 16 | color & 0xff00 | (color & 255) << 16) };
        self.draw(text, &mut self.pixels(r), align, DT_WORDBREAK | DT_EDITCONTROL);
    }

    /// Height that `lines` needs.
    pub fn height(&self, text: &str, width: f32, size: f32) -> f32 {
        self.font(size, false);
        let mut r = self.pixels(Rect::new(0.0, 0.0, width, 0.0));
        self.draw(text, &mut r, Align::Start, DT_WORDBREAK | DT_EDITCONTROL | DT_CALCRECT);
        r.bottom as f32 / self.scale
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
            for font in self.fonts.borrow().values() {
                DeleteObject(*font);
            }
        }
    }
}
