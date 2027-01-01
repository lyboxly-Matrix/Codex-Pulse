//! Preserve the previous display list, including order and clipping. No raster work
//! for unchanged controls. All rectangles used for damage are in physical pixels.
use super::{Hit, Palette, Raster, Renderer, Theme, H};
use crate::Rect;
#[derive(PartialEq)]
enum Draw {
    Begin(f32, f32, f32),
    End,
    Clip(f32, f32, f32, f32, f32),
    Pop,
    Text(f32, f32, f32, f32, String, f32, u32, bool, i32),
    Rect(f32, f32, f32, f32, f32, u32, u32),
    Gradient(f32, f32, f32, f32, f32, u32, u32, bool),
    Line(f32, f32, f32, f32, u32, f32),
    Arc(f32, f32, f32, f32, f32, u32, f32),
    Circle(f32, f32, f32, u32, u32),
    Shadow(f32, f32, f32, f32),
    Chart(Vec<(f32, f32)>, f32, u32, f32),
    Icon(String, f32, f32, f32, u32),
    Image(String, f32, f32, f32, f32),
    Native(H, f32, f32, f32),
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignore_motion_inside_buttons_but_keep_chart_tracking() {
        let mut c = Canvas::new(Theme::Abyss, 1.5, 0., 0.);
        c.begin(2, 80., 130., 0.5);
        c.hover(0., 0., 100., 50.);
        c.hover_x(130., 0., 100., 50.);
        c.end();
        let s = c.scene;
        assert!(s.responds((10., 20.), (90., 140.)));
        assert!(!s.responds((90., 140.), (120., 150.)));
        assert!(s.responds((90., 140.), (-1., -1.)));
        assert!(s.responds((150., 140.), (160., 140.)));
        assert!(!s.responds((150., 140.), (150., 150.)));
    }
    #[test]
    fn scrolling_keeps_the_unchanged_window_outline() {
        let list = |rows| {
            let mut c = Canvas::new(Theme::Abyss, 1., 0., 0.);
            c.begin(5, 10., 40., 1.);
            c.clip(0., 100., 450., 240.);
            for n in 0..rows {
                c.rect(0., 102. + n as f32 * 10., 400., 9., 2., c.p.wash, 0);
            }
            c.unclip();
            c.end();
            c.rect(0.7, 0.7, 478.6, 398.6, 8., 0, c.p.line);
            c.scene
        };
        let (short, long) = (list(2), list(20));
        let full = Rect {
            l: 0,
            t: 0,
            r: 480,
            b: 400,
        };
        for changed in [long.damage(&short, full), short.damage(&long, full)] {
            assert!(!changed.is_empty());
            assert!(changed.iter().all(|r| r.t > 130 && r.b < 370));
            assert!(changed.iter().any(|r| r.t <= 332 && r.b >= 341));
        }
    }
    #[test]
    fn repaint_changed_geometry_and_clipping() {
        let canvas = |x: f32, clip: f32| {
            let mut c = Canvas::new(Theme::Gold, 1.5, 0., 0.);
            c.clip(0., 0., clip, 400.);
            c.rect(x, 10., 20., 20., 3., 0xffffffff, 0);
            c.unclip();
            c.scene
        };
        let old = canvas(20., 300.);
        let full = Rect {
            l: 0,
            t: 0,
            r: 600,
            b: 600,
        };
        assert!(canvas(20., 300.).damage(&old, full).is_empty());
        let parts = canvas(180., 300.).damage(&old, full);
        assert_eq!(parts.len(), 2);
        assert!(parts.iter().any(|a| a.l <= 30 && a.r >= 60));
        assert!(parts.iter().any(|a| a.l <= 270 && a.r >= 300));
        assert_eq!(canvas(20., 120.).damage(&old, full), vec![full]);
    }
}
impl Draw {
    fn paint(&self, r: &mut Raster) {
        match *self {
            Self::Begin(x, y, z) => r.begin(x, y, z),
            Self::End => {
                r.unclip();
                r.z = 1.;
                r.origin = (0., 0.);
            }
            Self::Clip(x, y, w, h, rad) => {
                if rad > 0. {
                    r.rounded_clip(x, y, w, h, rad)
                } else {
                    r.clip(x, y, w, h)
                }
            }
            Self::Pop => r.unclip(),
            Self::Text(x, y, w, h, ref text, size, color, bold, a) => {
                r.text(x, y, w, h, text, size, color, bold, a)
            }
            Self::Rect(x, y, w, h, rad, fill, border) => r.rect(x, y, w, h, rad, fill, border),
            Self::Gradient(x, y, w, h, rad, a, b, horizontal) => {
                if horizontal {
                    r.hgrad(x, y, w, h, rad, a, b)
                } else {
                    r.grad(x, y, w, h, rad, a, b)
                }
            }
            Self::Line(x, y, xx, yy, color, width) => r.line(x, y, xx, yy, color, width),
            Self::Arc(x, y, rad, a, b, color, width) => r.arc(x, y, rad, a, b, color, width),
            Self::Circle(x, y, rad, fill, border) => r.circle(x, y, rad, fill, border),
            Self::Shadow(x, y, w, h) => r.shadow(x, y, w, h),
            Self::Chart(ref pts, base, color, width) => r.chart(pts, base, color, width),
            Self::Icon(ref name, x, y, s, color) => r.icon(name, x, y, s, color),
            Self::Image(ref name, x, y, w, h) => r.image(name, x, y, w, h),
            Self::Native(icon, x, y, s) => r.hicon(icon, x, y, s),
        }
    }
}
#[derive(PartialEq)]
struct Item {
    op: Draw,
    bounds: Option<Rect>,
    scope: usize,
}
struct Zone {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    continuous: bool,
}
impl Zone {
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Panel(Theme, f32, f32, f32, f32, f32);

#[derive(Default)]
pub struct Scene {
    // Only the single-page network, weather, calendar and market views qualify.
    pub tab: Option<usize>,
    panel: Option<(Panel, std::ops::Range<usize>)>,
    items: Vec<Item>,
    zones: Vec<Zone>,
    scope: usize,
    base: usize,
    color: u32,
    pub pond: bool,
    dpi: f32,
}
pub struct Canvas {
    pub scene: Scene,
    pub p: Palette,
    pub theme: Theme,
    pub mx: f32,
    pub my: f32,
    pub hits: Vec<Hit>,
    pub page: i32,
    ox: f32,
    oy: f32,
    z: f32,
    dpi: f32,
}

impl Canvas {
    pub fn new(theme: Theme, dpi: f32, mx: f32, my: f32) -> Self {
        let p = Palette::get(theme);
        Self {
            p,
            theme,
            dpi,
            mx,
            my,
            hits: Vec::new(),
            page: -1,
            ox: 0.,
            oy: 0.,
            z: 1.,
            scene: Scene {
                color: p.bg,
                dpi,
                items: Vec::with_capacity(384),
                ..Scene::default()
            },
        }
    }
    // The existing background-density control also adjusts the pond tint.
    // Keep all labels, controls, chart lines and menus at their original alpha.
    pub fn pond(&mut self, opacity: u8) {
        debug_assert_eq!(self.theme, Theme::Koi);
        let density = u32::from(opacity.clamp(60, 100) - 60);
        self.scene.pond = true;
        self.scene.color = ((36 + density * 5 / 2) << 24) | 0x061c20;
    }

    fn state(&mut self, op: Draw) {
        self.scene.scope += 1;
        self.scene.items.push(Item {
            op,
            bounds: None,
            scope: self.scene.scope,
        });
    }
    fn add(&mut self, x: f32, y: f32, w: f32, h: f32, extra: f32, op: Draw) {
        let scale = self.dpi * self.z;
        let left = self.ox * self.dpi + x * scale;
        let top = self.oy * self.dpi + y * scale;
        let pad = extra * scale + 2.;
        let bounds = Rect {
            l: (left - pad).floor() as i32,
            t: (top - pad).floor() as i32,
            r: (left + w * scale + pad).ceil() as i32,
            b: (top + h * scale + pad).ceil() as i32,
        };
        self.scene.items.push(Item {
            op,
            bounds: Some(bounds),
            scope: self.scene.scope,
        });
    }
    pub fn begin(&mut self, page: i32, x: f32, y: f32, z: f32) {
        self.state(Draw::Begin(x, y, z));
        self.page = page;
        self.ox = x;
        self.oy = y;
        self.z = z;
        self.mx = (self.mx - x) / z;
        self.my = (self.my - y) / z;
    }
    pub fn end(&mut self) {
        self.state(Draw::End);
        self.page = -1;
        self.mx = self.mx * self.z + self.ox;
        self.my = self.my * self.z + self.oy;
        self.z = 1.;
        self.ox = 0.;
        self.oy = 0.;
    }

    pub fn clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.state(Draw::Clip(x, y, w, h, 0.));
    }
    pub fn rounded_clip(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.state(Draw::Clip(x, y, w, h, r));
    }
    pub fn unclip(&mut self) {
        self.state(Draw::Pop);
    }
    pub fn hover(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.zone(x, y, w, h, false)
    }
    pub fn hover_x(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.zone(x, y, w, h, true)
    }
    fn zone(&mut self, x: f32, y: f32, w: f32, h: f32, continuous: bool) -> bool {
        self.scene.zones.push(Zone {
            x: x * self.z + self.ox,
            y: y * self.z + self.oy,
            w: w * self.z,
            h: h * self.z,
            continuous,
        });
        self.mx >= x && self.mx < x + w && self.my >= y && self.my < y + h
    }
    pub fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, id: impl AsRef<str>) {
        self.hits.push(Hit {
            x: x * self.z + self.ox,
            y: y * self.z + self.oy,
            w: w * self.z,
            h: h * self.z,
            id: id.as_ref().into(),
            page: self.page,
        });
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

        let pad = 6. + size * 0.25;
        let height = h.max((size + 0.25) * 1.8);
        self.add(
            x,
            y + (h - height) * 0.5,
            w,
            height,
            pad,
            Draw::Text(x, y, w, h, text.into(), size, color, bold, align),
        );
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: u32, border: u32) {
        self.add(x, y, w, h, 1., Draw::Rect(x, y, w, h, r, fill, border));
    }
    pub fn grad(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, a: u32, b: u32) {
        self.add(x, y, w, h, 1., Draw::Gradient(x, y, w, h, r, a, b, false));
    }
    pub fn hgrad(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, a: u32, b: u32) {
        self.add(x, y, w, h, 1., Draw::Gradient(x, y, w, h, r, a, b, true));
    }
    pub fn line(&mut self, x: f32, y: f32, xx: f32, yy: f32, color: u32, width: f32) {
        self.add(
            x.min(xx),
            y.min(yy),
            (xx - x).abs(),
            (yy - y).abs(),
            width,
            Draw::Line(x, y, xx, yy, color, width),
        );
    }
    pub fn arc(&mut self, x: f32, y: f32, r: f32, start: f32, sweep: f32, color: u32, width: f32) {
        self.add(
            x - r,
            y - r,
            2. * r,
            2. * r,
            width,
            Draw::Arc(x, y, r, start, sweep, color, width),
        );
    }
    pub fn circle(&mut self, x: f32, y: f32, r: f32, fill: u32, border: u32) {
        self.add(
            x - r,
            y - r,
            2. * r,
            2. * r,
            1.,
            Draw::Circle(x, y, r, fill, border),
        );
    }
    // The shell's standard single-page panel has no controls behind it.
    // Its drawing range ends before any page data, text or icons are added.
    pub fn page_panel(&mut self, w: f32, h: f32) {
        let first = self.scene.items.len();
        self.panel(0., 0., w, h);
        self.scene.panel = Some((
            Panel(self.theme, self.ox, self.oy, self.z, w, h),
            first..self.scene.items.len(),
        ));
    }
    pub fn panel(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let (a, b, edge) = match self.theme {
            Theme::Koi if h > 140. => (0x73092c32, 0x6b051e24, self.p.line),
            Theme::Koi => (0x6511373c, 0x59072229, self.p.line),
            Theme::Abyss => (0xf1162653, 0xf1182856, 0x264e6997),
            Theme::Prism if h > 140. => (0x85202a59, 0x680f1e45, 0x99eee1ff),
            Theme::Prism => (0x25e0eaff, 0x37395098, 0x7adce7ff),
            _ => (self.p.panel, self.p.bg, self.p.line),
        };
        if self.theme == Theme::Abyss && self.page == 0 {
            self.add(
                x - 6.,
                y + 2.,
                w + 12.,
                h + 8.,
                1.,
                Draw::Shadow(x, y, w, h),
            );
        }
        self.grad(x, y, w, h, 17., a, b);
        if self.theme == Theme::Abyss {
            self.hgrad(x, y, w, h, 17., 0x071790ff, 0x19382162);
        }
        self.rect(x, y, w, h, 17., 0, edge);
    }
    pub fn button(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        id: impl AsRef<str>,
        t: impl AsRef<str>,
        sel: bool,
    ) {
        let hv = self.hover(x, y, w, h);
        let p = self.p;
        self.rect(
            x,
            y,
            w,
            h,
            (h * 0.32).min(13.),
            if sel { p.accent } else { p.wash },
            if hv { p.accent } else { 0 },
        );
        self.text(x, y, w, h, t, 12., if sel { p.bg } else { p.fg }, sel, 0);
        self.hit(x, y, w, h, id);
    }

    pub fn chart(&mut self, pts: &[(f32, f32)], base: f32, color: u32, width: f32) {
        if pts.len() < 2 {
            return;
        }
        let (mut l, mut t) = pts[0];
        let (mut r, mut b) = (l, t);
        for &(x, y) in pts {
            l = l.min(x);
            r = r.max(x);
            t = t.min(y);
            b = b.max(y);
        }
        if base > 0. {
            t = t.min(base);
            b = b.max(base);
        }
        self.add(
            l,
            t,
            r - l,
            b - t,
            width * 2.,
            Draw::Chart(pts.to_vec(), base, color, width),
        );
    }
    pub fn icon(&mut self, name: &str, x: f32, y: f32, s: f32, color: u32) {
        self.add(x, y, s, s, s * 0.2, Draw::Icon(name.into(), x, y, s, color));
    }
    pub fn image(&mut self, name: &str, x: f32, y: f32, w: f32, h: f32) {
        self.add(x, y, w, h, 2., Draw::Image(name.into(), x, y, w, h));
    }
    pub fn hicon(&mut self, icon: H, x: f32, y: f32, s: f32) {
        self.add(x, y, s, s, 2., Draw::Native(icon, x, y, s));
    }
}

impl Rect {
    fn overlaps(&self, b: &Rect) -> bool {
        self.l < b.r && b.l < self.r && self.t < b.b && b.t < self.b
    }
    fn merge(mut self, out: &mut Vec<Rect>, full: Rect) {
        self.l = self.l.max(0);
        self.t = self.t.max(0);
        self.r = self.r.min(full.r);
        self.b = self.b.min(full.b);
        if self.r <= self.l || self.b <= self.t {
            return;
        }
        let mut i = 0;
        while i < out.len() {
            if self.overlaps(&out[i]) {
                let b = out.swap_remove(i);
                self = Self {
                    l: self.l.min(b.l),
                    t: self.t.min(b.t),
                    r: self.r.max(b.r),
                    b: self.b.max(b.b),
                };
                i = 0;
            } else {
                i += 1;
            }
        }
        out.push(self);
    }
}
impl Scene {
    pub fn interactive(&self, x: f32, y: f32) -> bool {
        self.zones.iter().any(|z| z.contains(x, y))
    }
    pub fn responds(&self, old: (f32, f32), new: (f32, f32)) -> bool {
        self.zones.iter().any(|z| {
            let inside = z.contains(new.0, new.1);
            inside != z.contains(old.0, old.1) || (inside && z.continuous && new.0 != old.0)
        })
    }
    // Only the initial opaque wallpaper and its full-bleed overlays. Never cache
    // text, controls, native handles or a transformed/clipped subtree as backdrop.
    pub fn prepare(&mut self, full: Rect) {
        self.base = self
            .items
            .iter()
            .take_while(|i| match i.op {
                Draw::Image(_, x, y, w, h)
                | Draw::Rect(x, y, w, h, _, _, _)
                | Draw::Gradient(x, y, w, h, _, _, _, _) => {
                    x == 0.
                        && y == 0.
                        && (w * self.dpi).round() as i32 == full.r
                        && (h * self.dpi).round() as i32 == full.b
                }
                _ => false,
            })
            .count();
    }
    pub fn backdrop(&self) -> bool {
        self.base > 0
    }
    pub fn same_base(&self, other: &Self) -> bool {
        self.pond == other.pond
            && self.color == other.color
            && self.dpi == other.dpi
            && self.items[..self.base] == other.items[..other.base]
    }
    pub fn damage(&self, old: &Self, full: Rect) -> Vec<Rect> {
        if !self.same_base(old)
            || self.scope != old.scope
            || self
                .items
                .iter()
                .filter(|i| i.bounds.is_none())
                .ne(old.items.iter().filter(|i| i.bounds.is_none()))
        {
            return vec![full];
        }
        let mut result = Vec::new();
        let mut a = &old.items[old.base..];
        let mut b = &self.items[self.base..];
        // Preserve an identical tail even when a long scrolling list inserts
        // more drawing operations than the lookahead below. In particular, the
        // last full-window outline should not invalidate the entire surface.
        while !a.is_empty() && a.last() == b.last() {
            a = &a[..a.len() - 1];
            b = &b[..b.len() - 1];
        }
        // Align nearby insertions (e.g. a single hover highlight) without a
        // quadratic diff. Unknown changes always invalidate both footprints.
        while !a.is_empty() || !b.is_empty() {
            if !a.is_empty() && a.first() == b.first() {
                a = &a[1..];
                b = &b[1..];
                continue;
            }
            let skip_a = a.iter().take(12).position(|v| Some(v) == b.first());
            let skip_b = b.iter().take(12).position(|v| Some(v) == a.first());
            let (na, nb) = match (skip_a, skip_b) {
                (Some(i), Some(j)) if i <= j => (i, 0),
                (_, Some(j)) => (0, j),
                (Some(i), None) => (i, 0),
                _ => (a.len().min(1), b.len().min(1)),
            };
            for item in a[..na].iter().chain(&b[..nb]) {
                if let Some(bounds) = item.bounds {
                    bounds.merge(&mut result, full);
                    if result.len() > 12 {
                        // Scrolling can change many labels within a small list.
                        // Collapse only their union, never the entire window.
                        let union = result
                            .drain(..)
                            .reduce(|a, b| Rect {
                                l: a.l.min(b.l),
                                t: a.t.min(b.t),
                                r: a.r.max(b.r),
                                b: a.b.max(b.b),
                            })
                            .unwrap();
                        result.push(union);
                    }
                    if result.first() == Some(&full) {
                        return vec![full];
                    }
                }
            }
            a = &a[na..];
            b = &b[nb..];
        }
        result
    }

    /// Render the opaque desktop photo directly at the target size before its
    /// tint layers. Non-photo, transformed and partial draws use the usual path.
    pub unsafe fn paint_base(&self, dc: H, bits: H, size: Rect, r: &mut Renderer) -> bool {
        if self.base > 0 {
            if let Draw::Image(name, ..) = &self.items[0].op {
                if matches!(name.as_str(), "abyss.jpg" | "prism.jpg" | "jade.jpg") {
                    if let Some(img) = r.image(name) {
                        let tint = match self.items[1..self.base].first().map(|i| &i.op) {
                            Some(Draw::Gradient(_, _, _, _, 0., start, end, false)) => {
                                Some(super::photo::Tint(*start, *end, self.dpi))
                            }
                            _ => None,
                        };
                        if super::photo::fill(img, bits, size.r, size.b, 0.5, tint) {
                            let start = 1 + usize::from(tint.is_some());
                            if start == self.base {
                                return true;
                            }
                            let Some(mut g) = Raster::new(dc, r, self.dpi, &[]) else {
                                return false;
                            };
                            for layer in &self.items[start..self.base] {
                                layer.op.paint(&mut g);
                            }
                            return true;
                        }
                    }
                }
            }
        }
        self.paint(dc, r, &[], true, false, false)
    }

    pub fn panel_key(&self) -> Option<Panel> {
        self.panel.as_ref().map(|v| v.0)
    }
    pub fn paint_panel(&self, dc: H, r: &mut Renderer) -> bool {
        let Some((Panel(_, x, y, z, _, _), range)) = &self.panel else {
            return false;
        };
        let Some(mut g) = Raster::new(dc, r, self.dpi, &[]) else {
            return false;
        };
        g.begin(*x, *y, *z);
        for item in &self.items[range.clone()] {
            item.op.paint(&mut g);
        }
        g.unclip();
        true
    }

    // An HDC discards alpha. Wrap the foreground DIB as a premultiplied GDI+
    // bitmap instead, and redraw only the changed widgets over a clean tint.
    pub unsafe fn paint_foreground(
        &self, bits: H, full: Rect, r: &mut Renderer, dirty: &[Rect],
    ) -> bool {
        let alpha = self.color >> 24;
        let channel = |shift: u32| (((self.color >> shift) & 255) * alpha + 127) / 255;
        let tint = (alpha << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0);
        let pixels = std::slice::from_raw_parts_mut(
            bits as *mut u32, full.r as usize * full.b as usize,
        );
        for area in dirty {
            for y in area.t..area.b {
                let offset = y as usize * full.r as usize;
                pixels[offset + area.l as usize..offset + area.r as usize].fill(tint);
            }
        }
        let mut image = 0;
        if super::GdipCreateBitmapFromScan0(
            full.r, full.b, full.r * 4, 0x000e200b, bits as *mut u8, &mut image,
        ) != 0 {
            return false;
        }
        let mut g = 0;
        let clip = if dirty == [full] { &[][..] } else { dirty };
        let ok = super::GdipGetImageGraphicsContext(image, &mut g) == 0
            && Raster::configure(g, r, self.dpi, clip).is_some_and(|mut raster| {
                // Skip only the original full-window photo and its tint.
                self.paint_items(&mut raster, clip, self.base, self.items.len(), false);
                true
            });
        super::GdipDisposeImage(image);
        ok
    }

    pub fn paint(
        &self,
        dc: H,
        r: &mut Renderer,
        clip: &[Rect],
        base_only: bool,
        has_base: bool,
        has_panel: bool,
    ) -> bool {
        let Some(mut raster) = Raster::new(dc, r, self.dpi, clip) else {
            return false;
        };
        if !has_base {
            if clip.is_empty() {
                unsafe {
                    super::GdipGraphicsClear(raster.g, self.color);
                }
            } else {
                // Fill beyond the clip so fractional DPI cannot leave a seam.
                for a in clip {
                    raster.rect(
                        (a.l - 2) as f32 / self.dpi,
                        (a.t - 2) as f32 / self.dpi,
                        (a.r - a.l + 4) as f32 / self.dpi,
                        (a.b - a.t + 4) as f32 / self.dpi,
                        0.,
                        self.color,
                        0,
                    );
                }
            }
        }
        let start = if has_base { self.base } else { 0 };
        let end = if base_only {
            self.base
        } else {
            self.items.len()
        };
        self.paint_items(&mut raster, clip, start, end, has_panel);
        true
    }

    fn paint_items(&self, raster: &mut Raster, clip: &[Rect], start: usize, end: usize, has_panel: bool) {
        for (index, item) in self.items[start..end].iter().enumerate() {
            if has_panel
                && self
                    .panel
                    .as_ref()
                    .is_some_and(|(_, range)| range.contains(&(index + start)))
            {
                continue;
            }
            if !clip.is_empty()
                && item
                    .bounds
                    .is_some_and(|b| !clip.iter().any(|a| a.overlaps(&b)))
            {
                continue;
            }
            item.op.paint(raster);
        }
    }
}
