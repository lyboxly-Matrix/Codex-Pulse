use crate::util::wide;
use std::collections::HashMap;

type H = isize;
#[repr(C)]
struct Startup {
    version: u32,
    cb: H,
    thread: i32,
    codec: i32,
}
#[repr(C)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
#[derive(Clone, Copy)]
#[repr(C)]
struct Point {
    x: f32,
    y: f32,
}
#[link(name = "shlwapi")]
extern "system" {
    fn SHCreateMemStream(b: *const u8, n: u32) -> H;
}
#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: &mut usize, init: &Startup, out: H) -> i32;
    fn GdiplusShutdown(t: usize);
    fn GdipResetWorldTransform(g: H) -> i32;
    fn GdipCreateBitmapFromScan0(
        w: i32,
        h: i32,
        stride: i32,
        format: i32,
        buffer: *mut u8,
        image: &mut H,
    ) -> i32;
    fn GdipDrawImageRectI(g: H, image: H, x: i32, y: i32, w: i32, h: i32) -> i32;
    fn GdipCreateFromHDC(dc: H, g: &mut H) -> i32;
    fn GdipGetImageGraphicsContext(image: H, g: &mut H) -> i32;
    fn GdipDeleteGraphics(g: H) -> i32;
    fn GdipSetSmoothingMode(g: H, m: i32) -> i32;
    fn GdipSetTextRenderingHint(g: H, m: i32) -> i32;
    fn GdipSetTextContrast(g: H, v: u32) -> i32;
    fn GdipSetInterpolationMode(g: H, m: i32) -> i32;
    fn GdipTranslateWorldTransform(g: H, x: f32, y: f32, order: i32) -> i32;
    fn GdipScaleWorldTransform(g: H, x: f32, y: f32, order: i32) -> i32;
    fn GdipSetClipRect(g: H, x: f32, y: f32, w: f32, h: f32, mode: i32) -> i32;
    fn GdipSaveGraphics(g: H, s: &mut u32) -> i32;
    fn GdipRestoreGraphics(g: H, s: u32) -> i32;
    fn GdipGraphicsClear(g: H, color: u32) -> i32;
    fn GdipCreateSolidFill(color: u32, b: &mut H) -> i32;
    fn GdipCreateLineBrush(a: &Point, b: &Point, c1: u32, c2: u32, wrap: i32, p: &mut H) -> i32;
    fn GdipDeleteBrush(b: H) -> i32;
    fn GdipCreatePen1(color: u32, width: f32, unit: i32, p: &mut H) -> i32;
    fn GdipSetPenLineJoin(p: H, join: i32) -> i32;
    fn GdipSetPenLineCap197819(p: H, a: i32, b: i32, c: i32) -> i32;
    fn GdipDeletePen(p: H) -> i32;
    fn GdipCreatePath(mode: i32, p: &mut H) -> i32;
    fn GdipAddPathArc(p: H, x: f32, y: f32, w: f32, h: f32, a: f32, b: f32) -> i32;
    fn GdipAddPathLine(p: H, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
    fn GdipAddPathLine2(p: H, pts: *const Point, n: i32) -> i32;
    fn GdipAddPathBezier(
        p: H,
        x: f32,
        y: f32,
        a: f32,
        b: f32,
        c: f32,
        d: f32,
        e: f32,
        f: f32,
    ) -> i32;
    fn GdipClosePathFigure(p: H) -> i32;
    fn GdipStartPathFigure(p: H) -> i32;
    fn GdipDeletePath(p: H) -> i32;
    fn GdipFillPath(g: H, b: H, p: H) -> i32;
    fn GdipSetClipPath(g: H, p: H, mode: i32) -> i32;
    fn GdipDrawPath(g: H, b: H, p: H) -> i32;
    fn GdipDrawLine(g: H, p: H, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
    fn GdipDrawLines(g: H, p: H, points: *const Point, n: i32) -> i32;
    fn GdipDrawArc(g: H, p: H, x: f32, y: f32, w: f32, h: f32, a: f32, b: f32) -> i32;
    fn GdipFillRectangle(g: H, p: H, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipDrawRectangle(g: H, p: H, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipFillEllipse(g: H, b: H, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipDrawEllipse(g: H, p: H, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipCreateFontFamilyFromName(name: *const u16, col: H, f: &mut H) -> i32;
    fn GdipDeleteFontFamily(f: H) -> i32;
    fn GdipCreateFont(f: H, size: f32, style: i32, unit: i32, out: &mut H) -> i32;
    fn GdipDeleteFont(f: H) -> i32;
    fn GdipCloneStringFormat(orig: H, format: &mut H) -> i32;
    fn GdipStringFormatGetGenericTypographic(format: &mut H) -> i32;
    fn GdipSetStringFormatFlags(f: H, flags: i32) -> i32;
    fn GdipSetStringFormatAlign(f: H, v: i32) -> i32;
    fn GdipSetStringFormatLineAlign(f: H, v: i32) -> i32;
    fn GdipSetStringFormatTrimming(f: H, v: i32) -> i32;
    fn GdipDeleteStringFormat(f: H) -> i32;
    fn GdipDrawString(g: H, s: *const u16, len: i32, font: H, r: &Rect, format: H, brush: H)
        -> i32;
    fn GdipLoadImageFromStream(s: H, p: &mut H) -> i32;
    fn GdipGetImageWidth(img: H, w: &mut u32) -> i32;
    fn GdipGetImageHeight(img: H, h: &mut u32) -> i32;
    fn GdipCreateImageAttributes(attr: *mut H) -> i32;
    fn GdipSetImageAttributesColorMatrix(
        attr: H, kind: i32, enabled: i32, matrix: &[f32; 25], gray: H, flags: i32,
    ) -> i32;
    fn GdipDisposeImageAttributes(attr: H) -> i32;
    fn GdipDrawImageRectRect(
        g: H,
        img: H,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        sx: f32,
        sy: f32,
        sw: f32,
        sh: f32,
        unit: i32,
        attr: H,
        cb: H,
        arg: H,
    ) -> i32;
    fn GdipDisposeImage(img: H) -> i32;
    fn GdipCreateBitmapFromHICON(icon: H, img: &mut H) -> i32;
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Koi,
    Abyss,
    Prism,
    Matrix,
    Gold,
    Jade,
    Classic,
}
// The six static themes keep their existing IDs and saved theme.txt values.
// The live Koi theme is listed last and remembers the previous static choice.
pub const THEMES: [Theme; 6] = [
    Theme::Matrix,
    Theme::Gold,
    Theme::Classic,
    Theme::Jade,
    Theme::Prism,
    Theme::Abyss,
];
impl Theme {
    pub fn read(s: &str) -> Self {
        THEMES
            .into_iter()
            .find(|t| format!("{t:?}").eq_ignore_ascii_case(s.trim()))
            .unwrap_or(Self::Abyss)
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Koi => "清溪锦鲤",
            Self::Abyss => "深海霓光",
            Self::Prism => "极光琉璃",
            Self::Gold => "黑金",
            Self::Jade => "青白玉镯",
            Self::Matrix => "矩阵绿",
            Self::Classic => "经典蓝",
        }
    }
    pub fn studio(self) -> bool {
        matches!(self, Self::Koi | Self::Abyss | Self::Prism)
    }
}
#[derive(Clone, Copy)]
pub struct Palette {
    pub fg: u32,
    pub muted: u32,
    pub accent: u32,
    pub good: u32,
    pub warn: u32,
    pub bad: u32,
    pub panel: u32,
    pub line: u32,
    pub wash: u32,
    pub bg: u32,
    pub up: u32,
    pub down: u32,
}
impl Palette {
    fn get(theme: Theme) -> Self {
        let [fg, muted, accent, good, warn, bad, panel, line, wash, bg] = match theme {
            Theme::Koi => [
                0xfff4fcf9, 0xffcbe1de, 0xff8fe8d7, 0xff83efb9, 0xffffd995, 0xffff9f90, 0xff10383d,
                0x3f8bc6bf, 0x19adede2, 0xff06242a,
            ],
            Theme::Abyss => [
                0xfff9faff, 0xffc7d5fa, 0xffa4d9ff, 0xff76efd8, 0xffffd379, 0xffffa5b0, 0xff1b2b5e,
                0x654f6daa, 0x19bbd6ff, 0xff182550,
            ],
            Theme::Prism => [
                0xffffffff, 0xffe7e9ff, 0xffb6e4ff, 0xff84ffda, 0xffffdc96, 0xffffb2c5, 0xff384877,
                0x53e6e4ff, 0x1dffffff, 0xff233166,
            ],
            Theme::Matrix => [
                0xffedfff9, 0xffa1c3ba, 0xff66ffcc, 0xff75f6a2, 0xffffd879, 0xffff9076, 0xff0a211c,
                0x5639866d, 0x1249c89e, 0xff041311,
            ],
            Theme::Classic => [
                0xffedf7ff, 0xffb4cce2, 0xff93daff, 0xff67f1d3, 0xffffcf6d, 0xffff9682, 0xff132a3d,
                0x603f6688, 0x206cb7ea, 0xff091727,
            ],
            Theme::Gold => [
                0xfff8f4ec, 0xffc3baac, 0xffecc781, 0xffffe2a1, 0xffffcf7a, 0xffffa477, 0xff1c1916,
                0x635f5144, 0x1adeba7a, 0xff0f1011,
            ],
            Theme::Jade => [
                0xff102f26, 0xff395e52, 0xff08664e, 0xff39773e, 0xff915317, 0xffac3817, 0xffe6efe5,
                0x61719880, 0x13006441, 0xfff7f9f2,
            ],
        };
        let (up, down) = if theme == Theme::Jade {
            (0xffb32726, 0xff00663f)
        } else {
            (0xffff8976, 0xff53e5ab)
        };
        Self {
            fg,
            muted,
            accent,
            good,
            warn,
            bad,
            panel,
            line,
            wash,
            bg,
            up,
            down,
        }
    }
}
struct Brush(H);
impl Drop for Brush {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteBrush(self.0);
        }
    }
}
fn solid(color: u32) -> Brush {
    let mut b = 0;
    unsafe {
        GdipCreateSolidFill(color, &mut b);
    }
    Brush(b)
}
fn blend(x: f32, y: f32, w: f32, h: f32, a: u32, b: u32) -> Brush {
    let mut p = 0;
    unsafe {
        GdipCreateLineBrush(
            &Point { x, y },
            &Point { x: x + w, y: y + h },
            a,
            b,
            3,
            &mut p,
        );
    }
    Brush(p)
}
struct Pen(H);
impl Drop for Pen {
    fn drop(&mut self) {
        unsafe {
            GdipDeletePen(self.0);
        }
    }
}
fn pen(color: u32, width: f32) -> Pen {
    let mut p = 0;
    unsafe {
        GdipCreatePen1(color, width, 2, &mut p);
        GdipSetPenLineJoin(p, 2);
        GdipSetPenLineCap197819(p, 2, 2, 0);
    }
    Pen(p)
}
struct Path(H);
impl Drop for Path {
    fn drop(&mut self) {
        unsafe {
            GdipDeletePath(self.0);
        }
    }
}
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    let r = r.min(w / 2.).min(h / 2.).max(0.01);
    let d = r * 2.;
    let mut p = 0;
    unsafe {
        GdipCreatePath(0, &mut p);
        for (a, b, ang) in [
            (x, y, 180.),
            (x + w - d, y, 270.),
            (x + w - d, y + h - d, 0.),
            (x, y + h - d, 90.),
        ] {
            GdipAddPathArc(p, a, b, d, d, ang, 90.);
        }
        GdipClosePathFigure(p);
    }
    Path(p)
}
struct Image {
    img: H,
    stream: H,
    w: f32,
    h: f32,
}
impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.img);
            if self.stream != 0 {
                let v = *(self.stream as *mut *mut H);
                let release: unsafe extern "system" fn(H) -> u32 = std::mem::transmute(*v.add(2));
                release(self.stream);
            }
        }
    }
}
impl Image {
    fn new(b: &[u8]) -> Self {
        unsafe {
            let mut img = 0;
            let stream = SHCreateMemStream(b.as_ptr(), b.len() as u32);
            if stream != 0 {
                GdipLoadImageFromStream(stream, &mut img);
            }
            let (mut w, mut h) = (0, 0);
            GdipGetImageWidth(img, &mut w);
            GdipGetImageHeight(img, &mut h);
            Self {
                img,
                stream,
                w: w as f32,
                h: h as f32,
            }
        }
    }
}
// A single scaled weather photograph, independent of the controls and text
// above it. Fields drop in declaration order: GDI+ must release the image
// before its external pixel storage is freed.
struct Banner {
    image: Image,
    _pixels: Vec<u32>,
    name: String,
    anchor: f64,
    used: std::time::Instant,
}
fn weather_photo(name: &str) -> bool {
    matches!(
        name,
        "Taihu.jpg" | "Skyline.jpg" | "Bridge.jpg" | "Buns.jpg" | "Canal.jpg" | "Theatre.jpg"
    )
}
pub struct Renderer {
    banner: Option<Banner>,
    token: usize,
    fonts: HashMap<(i32, bool, bool), H>,
    families: [H; 4],
    images: HashMap<String, Image>,
    icons: HashMap<String, Path>,
    formats: [H; 3],
}
impl Renderer {
    pub fn release_banner(&mut self) {
        self.banner = None;
        self.images.retain(|name, _| !weather_photo(name));
    }
    pub fn expire_banner(&mut self) {
        if self
            .banner
            .as_ref()
            .is_some_and(|b| b.used.elapsed().as_secs() >= 30)
        {
            self.release_banner();
        }
    }
    fn banner(&mut self, name: &str, w: i32, h: i32, anchor: f64) -> Option<H> {
        if w <= 0 || h <= 0 || w as i64 * h as i64 > 1_048_576 {
            return None;
        }
        if let Some(old) = &mut self.banner {
            if old.name == name
                && old.image.w == w as f32
                && old.image.h == h as f32
                && old.anchor == anchor
            {
                old.used = std::time::Instant::now();
                return Some(old.image.img);
            }
        }
        self.banner = None;
        let src = self.image(name)?;
        let len = (w * h) as usize;
        let mut pixels = Vec::<u32>::new();
        pixels.try_reserve_exact(len).ok()?;
        pixels.resize(len, 0);
        let mut img = 0;
        unsafe {
            if !photo::fill_region(src, pixels.as_mut_ptr() as H, w, h, anchor)
                || GdipCreateBitmapFromScan0(
                    w,
                    h,
                    w * 4,
                    0x000e200b,
                    pixels.as_mut_ptr().cast(),
                    &mut img,
                ) != 0
            {
                return None;
            }
        }
        self.banner = Some(Banner {
            image: Image {
                img,
                stream: 0,
                w: w as f32,
                h: h as f32,
            },
            _pixels: pixels,
            name: name.into(),
            anchor,
            used: std::time::Instant::now(),
        });
        Some(img)
    }
    fn image(&mut self, name: &str) -> Option<&Image> {
        if !self.images.contains_key(name) {
            macro_rules! pic{($($f:literal),*)=>{match name{$($f=>include_bytes!(concat!("../assets/",$f)).as_slice(),)*_=>return None}}}
            let b = pic!(
                "abyss.jpg",
                "prism.jpg",
                "prism-logo.png",
                "jade.jpg",
                "jade-tile.jpg",
                "Taihu.jpg",
                "Skyline.jpg",
                "Bridge.jpg",
                "Buns.jpg",
                "Canal.jpg",
                "Theatre.jpg"
            );
            if weather_photo(name) {
                self.images.retain(|key, _| !weather_photo(key));
            }
            self.images.insert(name.into(), Image::new(b));
        }
        self.images.get(name)
    }
    pub fn new() -> Self {
        unsafe {
            let mut token = 0;
            assert_eq!(
                GdiplusStartup(
                    &mut token,
                    &Startup {
                        version: 1,
                        cb: 0,
                        thread: 0,
                        codec: 0
                    },
                    0
                ),
                0
            );
            let families = [
                "Microsoft YaHei UI",
                "Segoe UI",
                "Segoe UI Light",
                "Segoe UI Semibold",
            ]
            .map(|name| {
                let mut f = 0;
                if GdipCreateFontFamilyFromName(wide(name).as_ptr(), 0, &mut f) != 0 {
                    GdipCreateFontFamilyFromName(wide("Microsoft YaHei").as_ptr(), 0, &mut f);
                }
                f
            });
            let mut typographic = 0;
            GdipStringFormatGetGenericTypographic(&mut typographic);
            let formats = [0, 1, 2].map(|a| {
                let mut f = 0;
                GdipCloneStringFormat(typographic, &mut f);
                GdipSetStringFormatFlags(f, 0x1000 | 0x4000 | 0x800 | 0x4);
                GdipSetStringFormatAlign(f, a);
                GdipSetStringFormatLineAlign(f, 1);
                GdipSetStringFormatTrimming(f, 3);
                f
            });
            let mut icons = HashMap::new();
            for set in [
                include_str!("../assets/StudioIcons.txt"),
                include_str!("../assets/WeatherIcons.txt"),
            ] {
                for row in set.lines() {
                    if let Some((k, v)) = row.split_once('|') {
                        icons.insert(k.trim_start_matches('\u{feff}').into(), svg(v));
                    }
                }
            }
            Self {
                token,
                fonts: HashMap::new(),
                families,
                images: HashMap::new(),
                banner: None,
                icons,
                formats,
            }
        }
    }
    fn font(&mut self, size: f32, bold: bool, latin: bool) -> H {
        let key = ((size * 4.).round() as i32, bold, latin);
        if let Some(&f) = self.fonts.get(&key) {
            return f;
        }
        let family = if latin && bold {
            3
        } else if latin && size > 36. && !bold {
            2
        } else if latin {
            1
        } else {
            0
        };
        let mut f = 0;
        unsafe {
            GdipCreateFont(
                self.families[family],
                size,
                (bold && !latin) as i32,
                2,
                &mut f,
            );
        }
        self.fonts.insert(key, f);
        f
    }
}
impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            self.banner = None;
            self.images.clear();
            self.icons.clear();
            for f in self.fonts.values() {
                GdipDeleteFont(*f);
            }
            for f in self.families {
                GdipDeleteFontFamily(f);
            }
            for f in self.formats {
                GdipDeleteStringFormat(f);
            }
            GdiplusShutdown(self.token);
        }
    }
}
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub id: String,
    pub page: i32,
}
impl Hit {
    pub fn inside(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}
mod photo;
mod scene;
pub use scene::{Canvas, Panel, Scene};

struct Raster<'a> {
    origin: (f32, f32),
    g: H,
    r: &'a mut Renderer,
    dpi: f32,
    z: f32,
    states: Vec<u32>,
}
impl Drop for Raster<'_> {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.g);
        }
    }
}
impl<'a> Raster<'a> {
    fn new(dc: H, r: &'a mut Renderer, dpi: f32, clip: &[crate::Rect]) -> Option<Self> {
        let mut g = 0;
        unsafe {
            if GdipCreateFromHDC(dc, &mut g) != 0 {
                return None;
            }
        }
        Self::configure(g, r, dpi, clip)
    }
    fn configure(g: H, r: &'a mut Renderer, dpi: f32, clip: &[crate::Rect]) -> Option<Self> {
        unsafe {
            for (i, a) in clip.iter().enumerate() {
                if GdipSetClipRect(
                    g,
                    a.l as f32,
                    a.t as f32,
                    (a.r - a.l) as f32,
                    (a.b - a.t) as f32,
                    if i == 0 { 0 } else { 2 },
                ) != 0
                {
                    GdipDeleteGraphics(g);
                    return None;
                }
            }
            GdipSetSmoothingMode(g, 4);
            GdipSetTextRenderingHint(g, 3);
            GdipSetTextContrast(g, 1);
            GdipSetInterpolationMode(g, 3);
            GdipScaleWorldTransform(g, dpi, dpi, 0);
        }
        Some(Self {
            origin: (0., 0.),
            g,
            r,
            dpi,
            z: 1.,
            states: Vec::new(),
        })
    }
    fn save(&mut self) {
        let mut s = 0;
        unsafe {
            GdipSaveGraphics(self.g, &mut s);
        }
        self.states.push(s);
    }
    fn begin(&mut self, x: f32, y: f32, z: f32) {
        self.save();
        self.z = z;
        self.origin = (x, y);
        unsafe {
            GdipTranslateWorldTransform(self.g, x, y, 0);
            GdipScaleWorldTransform(self.g, z, z, 0);
        }
    }
    pub fn clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.save();
        unsafe {
            GdipSetClipRect(self.g, x, y, w, h, 1);
        }
    }
    pub fn rounded_clip(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.save();
        unsafe {
            GdipSetClipPath(self.g, rounded(x, y, w, h, r).0, 1);
        }
    }
    pub fn unclip(&mut self) {
        if let Some(s) = self.states.pop() {
            unsafe {
                GdipRestoreGraphics(self.g, s);
            }
        }
    }
    pub fn text(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: impl AsRef<str>,
        size: f32,
        color: u32,
        bold: bool,
        align: i32,
    ) {
        let text = text.as_ref();
        if text.is_empty() || w <= 0. || h <= 0. {
            return;
        }
        // Draw glyphs at the destination DPI. Grayscale avoids colored fringes on dark gradients.
        let size = if size < 13. && !text.is_ascii() {
            size + 0.25
        } else {
            size
        };
        let font = self.r.font(
            size,
            bold,
            text.is_ascii() || size > 36. && text.contains('°'),
        );
        let s: Vec<_> = text.encode_utf16().collect();
        let a = (align + 1).clamp(0, 2) as usize;
        let scale = self.dpi * self.z;
        let snap = |n: f32| (n * scale).round() / scale;
        let brush = solid(color);
        let hh = (size * 1.8).max(h);
        let r = Rect {
            x: snap(x - (align + 1) as f32 * 1.5),
            y: snap(y + (h - hh) * 0.5),
            w: snap(w + 3.0),
            h: hh,
        };
        unsafe {
            let natural = size * scale > 20. || scale < 0.98;
            if natural {
                GdipSetTextRenderingHint(self.g, 4);
            }
            GdipDrawString(
                self.g,
                s.as_ptr(),
                s.len() as i32,
                font,
                &r,
                self.r.formats[a],
                brush.0,
            );
            if natural {
                GdipSetTextRenderingHint(self.g, 3);
            }
        }
    }
    fn shape(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, b: H, border: u32) {
        if w <= 0. || h <= 0. {
            return;
        }
        unsafe {
            if r <= 0. {
                if b != 0 {
                    GdipFillRectangle(self.g, b, x, y, w, h);
                }
                if border != 0 {
                    GdipDrawRectangle(self.g, pen(border, 1.).0, x, y, w, h);
                }
            } else {
                let p = rounded(x, y, w, h, r);
                if b != 0 {
                    GdipFillPath(self.g, b, p.0);
                }
                if border != 0 {
                    GdipDrawPath(self.g, pen(border, 1.).0, p.0);
                }
            }
        }
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: u32, border: u32) {
        let b = if fill != 0 { Some(solid(fill)) } else { None };
        self.shape(x, y, w, h, r, b.as_ref().map_or(0, |v| v.0), border);
    }
    fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32) {
        // All four shadows have identical RGB and overlap across the center.
        // Composite their common interior once, leaving the rounded edges intact.
        let mut saved = 0;
        let mut clipped = None;
        if w > 60. && h > 20. {
            let snap =
                |v: f32, o: f32| (((v * self.z + o) * self.dpi).round() / self.dpi - o) / self.z;
            let left = snap(x + 24., self.origin.0);
            let top = snap(y + 4., self.origin.1);
            let inner = snap(x + w - 24., self.origin.0) - left;
            let height = snap(y + h - 2., self.origin.1) - top;
            unsafe {
                if GdipSaveGraphics(self.g, &mut saved) == 0 {
                    if GdipSetClipRect(self.g, left, top, inner, height, 4) == 0 {
                        clipped = Some((left, top, inner, height));
                    } else {
                        GdipRestoreGraphics(self.g, saved);
                    }
                }
            }
        }
        for i in [8., 5., 3., 1.] {
            self.rect(
                x - i * 0.75,
                y + 2.,
                w + i * 1.5,
                h + i,
                17. + i * 0.6,
                0x27000522,
                0,
            );
        }
        if let Some((left, top, inner, height)) = clipped {
            unsafe {
                GdipRestoreGraphics(self.g, saved);
            }
            // 255 * (1 - (1 - 39/255)^4), rounded.
            self.rect(left, top, inner, height, 0., 0x7c000522, 0);
        }
    }
    pub fn grad(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, top: u32, bottom: u32) {
        self.shape(
            x,
            y,
            w,
            h,
            r,
            blend(x, y - 1., 0., h + 2., top, bottom).0,
            0,
        );
    }
    pub fn hgrad(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, left: u32, right: u32) {
        self.shape(
            x,
            y,
            w,
            h,
            r,
            blend(x - 1., y, w + 2., 0., left, right).0,
            0,
        );
    }
    pub fn line(&mut self, x: f32, y: f32, x2: f32, y2: f32, color: u32, width: f32) {
        unsafe {
            GdipDrawLine(self.g, pen(color, width).0, x, y, x2, y2);
        }
    }
    pub fn arc(&mut self, x: f32, y: f32, r: f32, start: f32, sweep: f32, color: u32, width: f32) {
        unsafe {
            GdipDrawArc(
                self.g,
                pen(color, width).0,
                x - r,
                y - r,
                2. * r,
                2. * r,
                start,
                sweep,
            );
        }
    }
    pub fn circle(&mut self, x: f32, y: f32, r: f32, fill: u32, border: u32) {
        unsafe {
            if fill != 0 {
                GdipFillEllipse(self.g, solid(fill).0, x - r, y - r, r * 2., r * 2.);
            }
            if border != 0 {
                GdipDrawEllipse(self.g, pen(border, 1.).0, x - r, y - r, r * 2., r * 2.);
            }
        }
    }
    pub fn chart(&mut self, points: &[(f32, f32)], base: f32, color: u32, width: f32) {
        if points.len() < 2 {
            return;
        }
        let pts = points
            .iter()
            .map(|&(x, y)| Point { x, y })
            .collect::<Vec<_>>();
        let n = pts.len();
        unsafe {
            if base > 0. {
                let mut path = 0;
                GdipCreatePath(0, &mut path);
                GdipAddPathLine2(path, pts.as_ptr(), n as i32);
                GdipAddPathLine(path, pts[n - 1].x, base, pts[0].x, base);
                GdipClosePathFigure(path);
                let y = pts.iter().map(|p| p.y).fold(base, f32::min);
                GdipFillPath(
                    self.g,
                    blend(
                        0.,
                        y - 1.,
                        0.,
                        base - y + 2.,
                        (color & 0xffffff) | 0x50000000,
                        color & 0xffffff,
                    )
                    .0,
                    path,
                );
                GdipDeletePath(path);
            }
            GdipDrawLines(self.g, pen(color, width).0, pts.as_ptr(), n as i32);
        }
    }
    pub fn icon(&mut self, name: &str, x: f32, y: f32, size: f32, color: u32) {
        if let Some(p) = self.r.icons.get(name) {
            unsafe {
                let mut s = 0;
                GdipSaveGraphics(self.g, &mut s);
                GdipTranslateWorldTransform(self.g, x, y, 0);
                GdipScaleWorldTransform(self.g, size / 24., size / 24., 0);
                GdipDrawPath(
                    self.g,
                    pen(color, if size < 19. { 1.4 } else { 1.75 }).0,
                    p.0,
                );
                GdipRestoreGraphics(self.g, s);
            }
        }
    }
    pub fn image(&mut self, name: &str, x: f32, y: f32, w: f32, h: f32) {
        let pond_logo = name == "koi-logo";
        let name = if pond_logo { "prism-logo.png" } else { name };
        let anchor = if name == "Taihu.jpg" && w / h > 5.5 {
            0.19
        } else {
            0.5
        };
        if weather_photo(name) {
            let px =
                |value: f32, origin: f32| ((value * self.z + origin) * self.dpi).round() as i32;
            let left = px(x, self.origin.0);
            let top = px(y, self.origin.1);
            let width = px(x + w, self.origin.0) - left;
            let height = px(y + h, self.origin.1) - top;
            if let Some(bmp) = self.r.banner(name, width, height, anchor) {
                unsafe {
                    let mut state = 0;
                    if GdipSaveGraphics(self.g, &mut state) == 0 {
                        let drawn = GdipResetWorldTransform(self.g) == 0
                            && GdipDrawImageRectI(self.g, bmp, left, top, width, height) == 0;
                        GdipRestoreGraphics(self.g, state);
                        if drawn {
                            return;
                        }
                    }
                }
            }
        }
        let Some(i) = self.r.image(name) else {
            return;
        };
        if i.w == 0. || w <= 0. || h <= 0. {
            return;
        }
        let s = (i.w / w).min(i.h / h);
        let sw = w * s;
        let sh = h * s;
        unsafe {
            let logo = name == "prism-logo.png";
            if logo {
                GdipSetInterpolationMode(self.g, 7);
            }
            // Keep the existing crystal facets and alpha. Tint this draw only,
            // so switching themes reuses the original cached image unchanged.
            let mut tint = 0;
            if pond_logo && GdipCreateImageAttributes(&mut tint) == 0 {
                let matrix = [
                    0.10, -0.08, -0.17, 0., 0.,
                    1.20,  0.78,  0.66, 0., 0.,
                   -0.29,  0.39,  0.55, 0., 0.,
                    0.,    0.,    0.,   1., 0.,
                    0.,    0.,    0.,   0., 1.,
                ];
                GdipSetImageAttributesColorMatrix(tint, 1, 1, &matrix, 0, 0);
            }
            GdipDrawImageRectRect(
                self.g,
                i.img,
                x,
                y,
                w,
                h,
                (i.w - sw) * 0.5,
                (i.h - sh) * anchor as f32,
                sw,
                sh,
                2,
                tint,
                0,
                0,
            );
            if tint != 0 {
                GdipDisposeImageAttributes(tint);
            }
            if logo {
                GdipSetInterpolationMode(self.g, 3);
            }
        }
    }
    pub fn hicon(&mut self, icon: H, x: f32, y: f32, size: f32) {
        unsafe {
            let mut im = 0;
            if GdipCreateBitmapFromHICON(icon, &mut im) == 0 {
                let (mut w, mut h) = (0, 0);
                GdipGetImageWidth(im, &mut w);
                GdipGetImageHeight(im, &mut h);
                GdipDrawImageRectRect(
                    self.g, im, x, y, size, size, 0., 0., w as f32, h as f32, 2, 0, 0, 0,
                );
                GdipDisposeImage(im);
            }
        }
    }
}
// Parse the subset used by the embedded 24-unit Tabler paths.
fn svg(data: &str) -> Path {
    let mut tokens = Vec::new();
    let mut num = String::new();
    for c in data.chars().chain(Some(' ')) {
        if c.is_ascii_alphabetic()
            || c == ' '
            || c == ','
            || c == '-'
            || c == '.' && num.contains('.')
        {
            if !num.is_empty() {
                tokens.push(std::mem::take(&mut num));
            }
            if c.is_ascii_alphabetic() {
                tokens.push(c.to_string());
                continue;
            }
        }
        if c == '-' || c == '.' || c.is_ascii_digit() {
            num.push(c);
        }
    }
    let mut path = 0;
    unsafe {
        GdipCreatePath(0, &mut path);
    }
    let mut i = 0;
    let mut cmd = 'M';
    let (mut x, mut y, mut u, mut v, mut bx, mut by) = (0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
    while i < tokens.len() {
        let ch = tokens[i].chars().next().unwrap();
        if ch.is_ascii_alphabetic() {
            cmd = ch;
            i += 1;
        }
        let mut read = || {
            let s = tokens
                .get(i)
                .and_then(|t| t.parse::<f32>().ok())
                .unwrap_or(0.);
            i += 1;
            s
        };
        let (a, b) = if cmd.is_ascii_lowercase() {
            (x, y)
        } else {
            (0., 0.)
        };
        unsafe {
            match cmd.to_ascii_lowercase() {
                'm' => {
                    GdipStartPathFigure(path);
                    x = a + read();
                    y = b + read();
                    u = x;
                    v = y;
                    cmd = if cmd == 'm' { 'l' } else { 'L' };
                }
                'z' => {
                    GdipClosePathFigure(path);
                    x = u;
                    y = v;
                    cmd = 'M';
                }
                'h' | 'v' | 'l' => {
                    let xx = if cmd == 'v' { x } else { a + read() };
                    let yy = if cmd.eq_ignore_ascii_case(&'h') {
                        y
                    } else {
                        b + read()
                    };
                    GdipAddPathLine(path, x, y, xx, yy);
                    x = xx;
                    y = yy;
                }
                'c' | 's' => {
                    let (cx, cy) = if cmd == 's' {
                        (2. * x - bx, 2. * y - by)
                    } else {
                        (a + read(), b + read())
                    };
                    bx = a + read();
                    by = b + read();
                    let xx = a + read();
                    let yy = b + read();
                    GdipAddPathBezier(path, x, y, cx, cy, bx, by, xx, yy);
                    x = xx;
                    y = yy;
                    continue;
                }
                'a' => {
                    let rx = read().abs().max(0.01);
                    let ry = read().abs().max(0.01);
                    let _rot = read();
                    let large = read() > 0.;
                    let sweep = read() > 0.;
                    let xx = a + read();
                    let yy = b + read();
                    let dx = (x - xx) / 2. / rx;
                    let dy = (y - yy) / 2. / ry;
                    let l = (dx * dx + dy * dy).max(1e-9);
                    let f = ((1. / l - 1.).max(0.)).sqrt() * if large == sweep { -1. } else { 1. };
                    let cx = (x + xx) / 2. + f * dy * rx;
                    let cy = (y + yy) / 2. - f * dx * ry;
                    let angle = |x: f32, y: f32| ((y - cy) / ry).atan2((x - cx) / rx).to_degrees();
                    let start = angle(x, y);
                    let mut delta = angle(xx, yy) - start;
                    if sweep && delta < 0. {
                        delta += 360.
                    }
                    if !sweep && delta > 0. {
                        delta -= 360.
                    }
                    let scale = l.sqrt().max(1.);
                    GdipAddPathArc(
                        path,
                        cx - rx * scale,
                        cy - ry * scale,
                        2. * rx * scale,
                        2. * ry * scale,
                        start,
                        delta,
                    );
                    x = xx;
                    y = yy;
                }
                _ => break,
            }
        }
        bx = x;
        by = y;
    }
    Path(path)
}
