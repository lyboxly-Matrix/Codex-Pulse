//! Window-owned DIBs. The OS clips the final blit to the exposed window area.
use super::*;

#[link(name = "gdi32")]
extern "system" {
    fn GdiFlush() -> i32;
    fn StretchDIBits(
        dc: H, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32,
        bits: *const u8, info: *const u32, usage: u32, rop: u32,
    ) -> i32;
    fn CreateDIBSection(
        dc: H,
        info: *const u32,
        usage: u32,
        bits: &mut H,
        section: H,
        offset: u32,
    ) -> H;
}
#[link(name = "msimg32")]
extern "system" {
    fn AlphaBlend(
        dc: H, x: i32, y: i32, w: i32, h: i32, src: H, sx: i32, sy: i32, sw: i32, sh: i32,
        blend: u32,
    ) -> i32;
}

// BITMAPINFOHEADER, top-down 32-bit BI_RGB, one plane.
fn header(w: i32, h: i32) -> [u32; 11] {
    [40, w as u32, (-h) as u32, (32 << 16) | 1, 0, 0, 0, 0, 0, 0, 0]
}

struct Bitmap {
    dc: H,
    bmp: H,
    bits: H,
    old: H,
}
impl Bitmap {
    unsafe fn new(dc: H, w: i32, h: i32) -> Option<Self> {
        let mem = CreateCompatibleDC(dc);
        if mem == 0 {
            return None;
        }
        let info = header(w, h);
        let mut bits = 0;
        let bmp = CreateDIBSection(dc, info.as_ptr(), 0, &mut bits, 0, 0);
        let old = if bmp != 0 { SelectObject(mem, bmp) } else { 0 };
        if old == 0 || old == -1 {
            if bmp != 0 {
                DeleteObject(bmp);
            }
            DeleteDC(mem);
            return None;
        }
        Some(Self {
            dc: mem,
            bmp,
            old,
            bits,
        })
    }
    unsafe fn copy(&self, dest: H, a: Rect) -> bool {
        BitBlt(
            dest,
            a.l,
            a.t,
            a.r - a.l,
            a.b - a.t,
            self.dc,
            a.l,
            a.t,
            0x00cc0020,
        ) != 0
    }
    unsafe fn save(&self, path: &str) -> bool {
        SelectObject(self.dc, self.old);
        let mut im = 0;
        let png = [0x557cf406u32, 0x11d31a04, 0x0000739a, 0x2ef31ef8];
        let ok = GdipCreateBitmapFromHBITMAP(self.bmp, 0, &mut im) == 0
            && GdipSaveImageToFile(im, wide(path).as_ptr(), png.as_ptr(), 0) == 0;
        if im != 0 {
            GdipDisposeImage(im);
        }
        SelectObject(self.dc, self.bmp);
        ok
    }
}
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
pub enum Output<'a> {
    Full,
    Changes,
    Capture(&'a str),
}
struct Saved {
    saved_at: std::time::Instant,
    scene: ui::Scene,
    surface: Bitmap,
}

// Keep the high-DPI budget for network and weather unchanged. Only compact
// surfaces can afford two extra short-lived slots. Never retain a portfolio,
// a process list, a tiled view or a mini window.
pub fn cacheable_page(page: usize, w: i32, h: i32) -> Option<usize> {
    // One auxiliary slot still lets two pages swap their front surface.
    match (page, cache_slots(w, h)) {
        (0..=3, 4) | (0..=1, 1) => Some(page),
        _ => None,
    }
}
fn cache_slots(w: i32, h: i32) -> usize {
    if w <= 0 || h <= 0 {
        return 0;
    }
    match w as i64 * h as i64 {
        ..=2_097_152 => 4, // <= 32 MiB
        ..=4_194_304 => 1, // <= 16 MiB
        _ => 0,
    }
}

#[derive(Default)]
pub struct Frame {
    recent: Vec<Saved>,
    panel: Option<(ui::Panel, Bitmap, std::time::Instant)>,
    size: Rect,
    front: Option<Bitmap>,
    backdrop: Option<Bitmap>,
    composite: Option<Bitmap>,
    pub scene: ui::Scene,
}
impl Frame {
    // Animation frames reuse the cached foreground. No model queries, layout,
    // hit-testing or text rasterization occur at the animation frame rate.
    pub unsafe fn animate(&self, dc: H, w: i32, h: i32) -> bool {
        let (Some(front), Some(mixed)) = (&self.front, &self.composite) else {
            return false;
        };
        if self.size.r != w || self.size.b != h {
            return false;
        }
        let Some((bits, sw, sh)) = koi::frame() else {
            return false;
        };
        Self::compose(front, mixed, w, h, bits, sw, sh) && mixed.copy(dc, self.size)
    }

    unsafe fn compose(
        front: &Bitmap, mixed: &Bitmap, w: i32, h: i32, bits: *const u8, sw: i32, sh: i32,
    ) -> bool {
        let lines = StretchDIBits(
            mixed.dc, 0, 0, w, h, 0, 0, sw, sh, bits, header(sw, sh).as_ptr(), 0, 0x00cc0020,
        );
        // AC_SRC_OVER, constant alpha 255, AC_SRC_ALPHA.
        lines > 0 && AlphaBlend(mixed.dc, 0, 0, w, h, front.dc, 0, 0, w, h, 0x01ff0000) != 0
    }

    pub fn expire(&mut self) {
        if self
            .panel
            .as_ref()
            .is_some_and(|p| p.2.elapsed().as_secs() >= 30)
        {
            self.panel = None;
        }
        self.recent.retain(|s| {
            let ttl = if matches!(s.scene.tab, Some(2 | 3)) {
                12
            } else {
                30
            };
            s.saved_at.elapsed().as_secs() < ttl
        });
    }
    // Reuse the page as a *diff baseline*. Never show cached pixels until the
    // current model, hover state and hit targets have been rebuilt and compared.
    unsafe fn switch(&mut self, dc: H, next: &ui::Scene) {
        self.expire();
        if !next.same_base(&self.scene) {
            self.recent.clear();
            return;
        }
        if next.tab == self.scene.tab {
            return;
        }
        let limit = cache_slots(self.size.r, self.size.b);
        if limit == 0 {
            return;
        }
        let restore = self
            .recent
            .iter()
            .position(|v| v.scene.tab == next.tab)
            .map(|i| self.recent.remove(i));
        let keep = self.scene.tab.is_some();
        let (surface, scene) = if let Some(old) = restore {
            (old.surface, old.scene)
        } else if keep {
            let other = if self.recent.len() >= limit {
                self.recent.remove(0).surface
            } else {
                let Some(fresh) = Bitmap::new(dc, self.size.r, self.size.b) else {
                    return;
                };
                fresh
            };
            (other, ui::Scene::default())
        } else {
            return;
        };
        let old = self.front.replace(surface).unwrap();
        let previous = std::mem::replace(&mut self.scene, scene);
        if keep {
            self.recent.push(Saved {
                surface: old,
                scene: previous,
                saved_at: std::time::Instant::now(),
            });
        }
    }

    pub unsafe fn present(
        &mut self,
        dc: H,
        w: i32,
        h: i32,
        mut next: ui::Scene,
        r: &mut Renderer,
        output: Output,
    ) -> bool {
        let full = Rect {
            l: 0,
            t: 0,
            r: w,
            b: h,
        };
        next.prepare(full);
        if self.size != full || next.pond != self.scene.pond {
            *self = Self::default();
            self.front = Bitmap::new(dc, w, h);
            if self.front.is_none() {
                return false;
            }
            self.size = full;
        }
        if next.pond {
            if self.composite.is_none() {
                self.composite = Bitmap::new(dc, w, h);
            }
            let Some(mixed) = self.composite.as_ref() else {
                return false;
            };
            let front = self.front.as_ref().unwrap();
            let dirty = next.damage(&self.scene, full);
            if !dirty.is_empty() {
                GdiFlush(); // Prior AlphaBlend can still be reading front.
                if !next.paint_foreground(front.bits, full, r, &dirty) {
                    *self = Self::default();
                    return false;
                }
            }
            self.scene = next;
            let Some((bits, sw, sh)) = koi::frame() else {
                return false;
            };
            if !Self::compose(front, mixed, w, h, bits, sw, sh) {
                return false;
            }
            return match output {
                Output::Capture(path) => mixed.save(path),
                _ => mixed.copy(dc, full),
            };
        }
        let changed_view = self.scene.tab != next.tab;
        let new_base = !next.same_base(&self.scene);
        self.switch(dc, &next);
        let front = self.front.as_ref().unwrap();
        let dirty = next.damage(&self.scene, full);
        if new_base {
            self.panel = None;
            self.backdrop = None;
            if next.backdrop() {
                self.backdrop =
                    Bitmap::new(dc, w, h).filter(|b| next.paint_base(b.dc, b.bits, full, r));
            }
        }
        if !dirty.is_empty() {
            // A separate empty panel shares the opaque backing across Calendar,
            // Markets, Portfolio and Resources. It never contains page contents.
            let mut floor = self.backdrop.as_ref();
            let mut use_panel = false;
            if let (Some(bg), Some(key)) = (floor, next.panel_key()) {
                if w as u64 * h as u64 <= 2_097_152 {
                    if self.panel.as_ref().is_none_or(|p| p.0 != key) {
                        self.panel = Bitmap::new(dc, w, h)
                            .filter(|b| bg.copy(b.dc, full) && next.paint_panel(b.dc, r))
                            .map(|b| (key, b, std::time::Instant::now()));
                    }
                    if let Some((_, b, t)) = self.panel.as_mut() {
                        *t = std::time::Instant::now();
                        floor = Some(b);
                        use_panel = true;
                    }
                }
            }
            let cached = floor.is_some_and(|bg| dirty.iter().all(|a| bg.copy(front.dc, *a)));
            let clip = if dirty == [full] { &[][..] } else { &dirty[..] };
            if !next.paint(front.dc, r, clip, false, cached, cached && use_panel)
                && !next.paint(front.dc, r, &[], false, false, false)
            {
                *self = Self::default();
                return false;
            }
        }
        self.scene = next;
        match output {
            Output::Capture(path) => front.save(path),
            Output::Changes if !changed_view && !new_base => {
                dirty.iter().all(|a| front.copy(dc, *a))
            }
            _ => front.copy(dc, full),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pond_moves_under_cached_widgets_and_preserves_opaque_controls() {
        let mut renderer = Renderer::new();
        let (w, h) = (320, 160);
        let full = Rect { l: 0, t: 0, r: w, b: h };
        let ui = |left: f32| {
            let mut c = Canvas::new(ui::Theme::Koi, 1., -1., -1.);
            c.pond(80);
            c.panel(16., 16., 270., 124.);
            c.rect(left, 32., 40., 48., 5., 0xff89faee, 0);
            c.text(85., 26., 115., 32., "网络监控", 16., c.p.fg, true, 0);
            c.scene.prepare(full);
            c.scene
        };
        unsafe {
            let front = Bitmap::new(0, w, h).unwrap();
            let mixed = Bitmap::new(0, w, h).unwrap();
            let pixel = |x: usize, y: usize| {
                GdiFlush();
                *((mixed.bits as *const u32).add(y * w as usize + x)) & 0x00ffffff
            };
            let draw = |color: u32| {
                let pond = [color; 2 * 4];
                assert!(Frame::compose(&front, &mixed, w, h, pond.as_ptr().cast(), 4, 2));
            };
            let before = ui(30.);
            assert!(before.paint_foreground(front.bits, full, &mut renderer, &[full]));
            draw(0xff0000ff);
            let water = pixel(8, 8);
            let panel = pixel(224, 52);
            assert_eq!(pixel(42, 48), 0x89faee);
            draw(0xffff0000);
            assert_ne!(water, pixel(8, 8));
            assert_ne!(panel, pixel(224, 52));
            assert_eq!(pixel(42, 48), 0x89faee);
            let after = ui(212.);
            let dirty = after.damage(&before, full);
            assert!(after.paint_foreground(front.bits, full, &mut renderer, &dirty));
            draw(0xff0000ff);
            assert_ne!(pixel(42, 48), 0x89faee);
            assert_eq!(pixel(224, 52), 0x89faee);
        }
    }
    fn fixture(dpi: f32, wallpaper: bool, hot: usize) -> ui::Scene {
        let mut c = Canvas::new(ui::Theme::Abyss, dpi, 0., 0.);
        if wallpaper {
            c.image("abyss.jpg", 0., 0., 480., 240.);
            c.grad(0., 0., 480., 240., 0., 0x20372e78, 0x28141842);
        }
        c.begin(0, 14., 32., 0.94);
        c.panel(0., 0., 450., 200.);
        c.rounded_clip(0., 0., 450., 200., 17.);
        if wallpaper {
            c.image("Taihu.jpg", 0., 0., 450., 70.);
        }
        for i in 0..7 {
            let x = 14. + i as f32 * 54.;
            if hot == i {
                c.rect(x, 12., 50., 112., 4., c.p.wash, 0);
            }
            c.grad(x + 10., 22., 26., 98., 4., 0xffa8ddff, 0x774854ad);
            c.text(x, 16., 50., 20., i.to_string(), 12., c.p.fg, false, 0);
        }
        c.text(
            21.,
            147.,
            361.,
            28.,
            format!("重连趋势 · 第 {hot} 个时段"),
            12.,
            c.p.muted,
            false,
            -1,
        );
        c.unclip();
        c.end();
        c.rect(0.7, 0.7, 478.6, 238.6, 8., 0, 0x668ba3df);
        c.scene
    }

    #[test]
    fn returning_pages_and_static_panels_match_fresh_composition() {
        let mut r = Renderer::new();
        let mut f = Frame::default();
        let page = |id: usize, value: usize, accelerate: bool| {
            let mut c = Canvas::new(ui::Theme::Abyss, 1.25, 0., 0.);
            c.image("abyss.jpg", 0., 0., 400., 232.);
            c.grad(0., 0., 400., 232., 0., 0x20372e78, 0x28141842);
            c.text(
                14.,
                0.,
                190.,
                30.,
                format!("页面 {id}"),
                14.,
                c.p.fg,
                true,
                -1,
            );
            c.begin(id as i32, 12., 34., 0.95);
            if id > 1 && accelerate {
                c.page_panel(390., 197.);
            } else {
                c.panel(0., 0., 390., 197.);
            }
            c.rounded_clip(0., 0., 390., 197., 17.);
            c.text(
                10.,
                50.,
                355.,
                34.,
                format!("第 {value} 次更新"),
                13.,
                c.p.accent,
                true,
                0,
            );
            c.unclip();
            c.end();
            if accelerate {
                c.scene.tab = cacheable_page(id, 500, 290);
            }
            c.scene
        };
        unsafe {
            let out = Bitmap::new(0, 500, 290).unwrap();
            let reference = Bitmap::new(0, 500, 290).unwrap();
            for (n, id) in [0, 1, 2, 3, 4, 5, 0, 1, 0, 2, 3, 4].into_iter().enumerate() {
                assert!(f.present(out.dc, 500, 290, page(id, n, true), &mut r, Output::Changes));
                let mut clean = Frame::default();
                assert!(clean.present(
                    reference.dc,
                    500,
                    290,
                    page(id, n, false),
                    &mut r,
                    Output::Full
                ));
                GdiFlush();
                let read = |b: &Bitmap| std::slice::from_raw_parts(b.bits as *const u32, 500 * 290);
                let diff = read(&out)
                    .iter()
                    .zip(read(&reference))
                    .filter(|(a, b)| (*a ^ *b) & 0xffffff != 0)
                    .count();
                assert_eq!(diff, 0, "page {id}, iteration {n}");
                assert!(
                    f.recent.len() <= 4
                        && f.recent.iter().all(|e| matches!(e.scene.tab, Some(0..=3)))
                );
            }
            for v in &mut f.recent {
                v.saved_at -= std::time::Duration::from_secs(13);
            }
            f.expire();
            assert_eq!(f.recent.len(), 2);
            for v in &mut f.recent {
                assert!(matches!(v.scene.tab, Some(0 | 1)));
                v.saved_at -= std::time::Duration::from_secs(18);
            }
            f.expire();
            assert!(f.recent.is_empty());
        }
    }
    #[test]
    fn page_history_is_bounded_by_window_size() {
        assert_eq!(cache_slots(1830, 1140), 4);
        assert_eq!(cache_slots(2048, 1024), 4);
        assert_eq!(cache_slots(2560, 1440), 1);
        assert_eq!(cacheable_page(1, 2560, 1440), Some(1));
        assert_eq!(cacheable_page(2, 2560, 1440), None);
        assert_eq!(cacheable_page(4, 1024, 768), None);
        assert_eq!(cache_slots(3840, 2160), 0);
    }
    #[test]
    fn incremental_render_matches_full_redraw() {
        let mut renderer = Renderer::new();
        unsafe {
            let mut frame = Frame::default();
            for scale in [1., 1.25, 1.5] {
                let w = (480. * scale) as i32;
                let h = (240. * scale) as i32;
                let bitmap = Bitmap::new(0, w, h).unwrap();
                let reference = Bitmap::new(0, w, h).unwrap();
                for wallpaper in [true, false] {
                    for column in [8, 1, 2, 6, 8] {
                        let next = fixture(scale, wallpaper, column);
                        let mut redraw = Frame::default();
                        assert!(redraw.present(
                            reference.dc,
                            w,
                            h,
                            fixture(scale, wallpaper, column),
                            &mut renderer,
                            Output::Full
                        ));
                        assert!(frame.present(
                            bitmap.dc,
                            w,
                            h,
                            next,
                            &mut renderer,
                            Output::Changes
                        ));
                        GdiFlush();
                        let read = |b: &Bitmap| {
                            std::slice::from_raw_parts(b.bits as *const u32, (w * h) as usize)
                        };
                        let diff = read(&bitmap)
                            .iter()
                            .zip(read(&reference))
                            .filter(|(a, b)| (*a ^ *b) & 0xffffff != 0)
                            .count();
                        assert_eq!(diff, 0, "{scale}x wallpaper={wallpaper}, column={column}");
                    }
                }
            }
        }
    }
}
