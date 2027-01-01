use crate::{
    design, finance, month, netpage, portfolio, resourcepage,
    ui::{Canvas, Theme, THEMES},
    util::*,
    weather,
};
use std::fs;
const NAMES: [&str; 7] = [
    "网络监控",
    "天气与踢球",
    "万年历",
    "市场行情",
    "我的持仓",
    "启动与资源",
    "同屏显示",
];
const SHORT: [&str; 7] = ["网络监控", "天气", "日历", "市场", "持仓", "资源", "同屏"];
const KEYS: [&str; 7] = [
    "network",
    "weather",
    "calendar",
    "markets",
    "portfolio",
    "resources",
    "multi",
];
const ICONS: [&str; 7] = [
    "activity",
    "cloud",
    "calendar",
    "chart-line",
    "wallet",
    "device-desktop-analytics",
    "layout-grid",
];
pub fn pref(name: &str) -> String {
    fs::read_to_string(home().join(name))
        .or_else(|_| fs::read_to_string(legacy().join(name)))
        .unwrap_or_default()
        .trim()
        .trim_matches('\u{feff}')
        .to_string()
}
pub fn save(name: &str, v: &str) {
    let _ = fs::write(home().join(name), v);
}
pub struct App {
    pub theme: Theme,
    pub page: usize,
    pub mini: bool,
    pub pinned: bool,
    pub opacity: u8,
    pub koi_opacity: u8,
    pub menu: i32,
    mask: u32,
    choice: u32,
    fit: bool,
    scroll: f32,
    scroll_limit: std::cell::Cell<f32>,
    net: netpage::Page,
    weather: weather::Page,
    calendar: month::Page,
    markets: finance::Page,
    portfolio: portfolio::Page,
    res: resourcepage::Page,
    pub auto: bool,
    pub message: String,
    pub message_end: i64,
}
impl App {
    pub fn new() -> Self {
        let args: Vec<_> = std::env::args().collect();
        let mut theme = Theme::read(&pref("theme.txt"));
        for t in THEMES {
            if args.contains(&format!("--{t:?}").to_lowercase()) {
                theme = t;
            }
        }
        let bits = pref("layout.txt").parse::<u32>().unwrap_or(1);
        let mut mask = ((bits & 31) | ((bits & 64) >> 1)).max(1);
        if args.contains(&"--multi".into()) && mask.count_ones() == 1 {
            mask = 3;
        }
        let mut page = if mask.count_ones() == 1 {
            mask.trailing_zeros() as usize
        } else {
            6
        };
        for (i, name) in KEYS.iter().enumerate() {
            if args.contains(&format!("--{name}")) {
                page = i;
            }
        }
        Self {
            theme,
            page,
            mask,
            scroll: 0.,
            scroll_limit: std::cell::Cell::new(0.),
            choice: mask,
            menu: 0,
            fit: bits & 32 == 0,
            mini: args.contains(&"--mini".into()),
            pinned: false,
            opacity: pref("opacity.txt").parse().unwrap_or(80).clamp(60, 100),
            koi_opacity: pref("koi-opacity.txt").parse().unwrap_or(80).clamp(60, 100),
            net: netpage::Page::new(),
            weather: weather::Page::new(),
            calendar: month::Page::new(),
            markets: finance::Page::new(),
            portfolio: portfolio::Page::new(),
            res: resourcepage::Page::new(),
            auto: false,
            message: String::new(),
            message_end: 0,
        }
    }
    pub fn allow_close(&self) -> bool {
        self.net.allow_close() && self.res.allow_close()
    }
    pub fn startup_changed(&mut self, enabled: bool) {
        self.auto = enabled;
        self.res.invalidate_startup();
    }
    fn visible_pages(&self, shown: bool) -> u32 {
        if !shown {
            0
        } else if self.mini {
            1
        } else if self.page == 6 {
            self.mask
        } else {
            1 << self.page
        }
    }
    pub fn attach_resources(&mut self, window: isize) {
        self.res.window = window;
        self.sync_resources(true);
    }
    pub fn sync_resources(&mut self, shown: bool) -> bool {
        self.res.sync_samples(self.visible_pages(shown) & 32 != 0)
    }
    pub fn tick(&mut self, shown: bool) {
        let visible = self.visible_pages(shown);
        self.net.tick(visible & 1 != 0);
        self.weather.tick(visible & 2 != 0);
        self.calendar.tick(visible & 4 != 0);
        self.markets.tick(visible & 8 != 0);
        self.portfolio.tick(visible & 16 != 0);
        self.res.tick(visible & 32 != 0, &mut self.auto);
    }
    pub fn key(&mut self, s: &str) {
        if s == "__esc" && self.menu != 0 {
            self.menu = 0;
            return;
        }
        if self.page == 6 {
            if self.mask & 2 != 0 && self.weather.input() {
                self.weather.click(s);
            } else if self.mask & 4 != 0 && self.calendar.input() {
                self.calendar.click(s);
            } else if self.mask & 32 != 0 {
                self.res.click(s);
            }
        } else {
            self.action(self.page as i32, s);
        }
    }
    pub fn action(&mut self, page: i32, id: &str) {
        if self.page == 6
            && !self.fit
            && self.scroll_limit.get() > 0.
            && matches!(id, "__up" | "__down")
        {
            self.scroll = (self.scroll + if id == "__down" { 94. } else { -94. })
                .clamp(0., self.scroll_limit.get());
            return;
        }
        if page >= 0 {
            // Open detail in the existing full-size page without changing the
            // saved selection. Clicking its active tab returns to the board.
            if self.page == 6
                && (0..6).contains(&page)
                && (id == "expand" || id.starts_with("expand:"))
            {
                self.page = page as usize;
                if let Some(action) = id.strip_prefix("expand:") {
                    self.action(page, action);
                }
                return;
            }
            match page {
                0 => self.net.click(id),
                1 => self.weather.click(id),
                2 => self.calendar.click(id),
                3 => self.markets.click(id),
                4 => self.portfolio.click(id),
                5 => self.res.click(id),
                _ => {}
            }
            return;
        }
        let prev = self.menu;
        self.menu = 0;
        if let Some(i) = id
            .strip_prefix("nav:")
            .and_then(|s| s.parse::<usize>().ok())
        {
            if i == 6 {
                if prev != 2 {
                    self.menu = 2;
                    self.choice = self.mask;
                }
            } else if i < 6 {
                self.page = if i != self.page {
                    i
                } else if self.mask.count_ones() > 1 {
                    6
                } else if self.mask != (1 << i) {
                    self.mask.trailing_zeros() as usize
                } else {
                    0
                };
            }
        } else if let Some(i) = id
            .strip_prefix("skin:")
            .and_then(|s| s.parse::<usize>().ok())
        {
            self.theme = THEMES[i];
            save("theme.txt", &format!("{:?}", self.theme).to_lowercase());
        } else if let Some(i) = id.strip_prefix("tile:").and_then(|s| s.parse::<u32>().ok()) {
            self.choice ^= 1 << i;
            self.menu = 2;
        } else if let Some(v) = id.strip_prefix("alpha:").and_then(|s| s.parse::<u8>().ok()) {
            if self.theme == Theme::Koi {
                self.koi_opacity = v;
                save("koi-opacity.txt", &v.to_string());
            } else {
                self.opacity = v;
                save("opacity.txt", &v.to_string());
            }
        } else {
            match id {
                "theme" if prev != 1 => self.menu = 1,
                "opacity" if prev != 3 => self.menu = 3,
                "auto" => self.net.click("auto"),
                "fit" => {
                    self.menu = 2;
                    self.fit = !self.fit;
                }
                "apply" | "single" => {
                    if id == "single" || self.choice == 0 {
                        self.choice = 1;
                    }
                    self.scroll = 0.;
                    self.mask = self.choice;
                    self.page = if self.mask.count_ones() > 1 {
                        6
                    } else {
                        self.mask.trailing_zeros() as usize
                    };
                    save(
                        "layout.txt",
                        &((self.mask & 31)
                            | ((self.mask & 32) << 1)
                            | if self.fit { 0 } else { 32 })
                        .to_string(),
                    );
                }
                _ => {}
            }
        }
    }
    pub fn dimensions(&self) -> (f32, f32) {
        if self.mini {
            (326., 108.)
        } else if self.page == 6 {
            (1440., 850.)
        } else if self.theme.studio() {
            (1220., 760.)
        } else {
            (740., 698.)
        }
    }
    fn controls(&self, c: &mut Canvas, w: f32, y: f32, compact: bool) {
        let prism = self.theme == Theme::Prism;
        let pond = self.theme == Theme::Koi;
        let bar = if compact { 30. } else { 36. };
        let color = if c.theme == Theme::Jade {
            0xffe9f9f3
        } else {
            c.p.fg
        };
        let mut x = w - if compact { 21. } else { 39. };
        let controls = if self.mini {
            vec![
                ("x", "close"),
                ("minus", "min"),
                ("maximize", "mini"),
                ("pin", "pin"),
                ("palette", "theme"),
                ("moon", "opacity"),
            ]
        } else if compact {
            vec![
                ("x", "close"),
                ("square", "max"),
                ("minus", "min"),
                ("arrows-maximize", "mini"),
                ("pin", "pin"),
                (
                    if self.net.auto() {
                        "player-pause"
                    } else {
                        "player-play"
                    },
                    "auto",
                ),
                ("palette", "theme"),
                ("moon", "opacity"),
            ]
        } else {
            vec![
                ("x", "close"),
                ("square", "max"),
                ("minus", "min"),
                ("minimize", "mini"),
                ("pin", "pin"),
                ("layers-intersect", "opacity"),
                ("palette", "theme"),
            ]
        };
        for (i, (name, id)) in controls.iter().enumerate() {
            let size = if compact { 14. } else { 16. };
            let hv = c.hover(x - bar / 2., y - 16., bar, 32.);
            if hv || i >= 3 && !compact || *id == "pin" && self.pinned {
                let fill = if *id == "close" {
                    0xffba314b
                } else if pond {
                    if hv || *id == "pin" && self.pinned { 0x4697eadd } else { c.p.wash }
                } else if hv || *id == "pin" && self.pinned {
                    0x46b4dbff
                } else {
                    0x1e91b9ff
                };
                c.rect(
                    x - 15.,
                    y - 15.,
                    30.,
                    30.,
                    if prism { 9. } else { 15. },
                    fill,
                    if prism { 0x55ffffff } else { 0 },
                );
            }
            c.icon(name, x - size / 2., y - size / 2., size, color);
            c.hit(x - bar / 2., y - 16., bar, 32., id);
            x -= bar;
        }
        if !self.mini {
            let sw = if compact { 61. } else { 95. };
            x += bar / 2. - sw - 9.;
            if !compact {
                let fill = if pond { c.p.wash } else { 0x167dc3ff };
                c.rect(x, y - 15., sw, 30., 10., fill, 0);
            }
            let fg = if self.auto {
                color
            } else {
                (color & 0xffffff) | 0xa0000000
            };
            c.text(
                x + 2.,
                y - 12.,
                sw - 30.,
                24.,
                if compact { "自启" } else { "开机自启" },
                11.5,
                fg,
                false,
                0,
            );
            c.rect(
                x + sw - 31.,
                y - 7.,
                25.,
                14.,
                7.,
                if self.auto { c.p.accent } else if pond { c.p.line } else { 0x33a2b6d1 },
                0,
            );
            c.circle(
                x + sw - if self.auto { 13. } else { 24. },
                y,
                5.,
                if self.auto { c.p.bg } else { fg },
                0,
            );
            c.hit(x, y - 14., sw, 28., "startup");
            if !compact && !prism && x > 658. {
                let (_, _, _, h, m, s) = local(now());
                c.text(
                    x - 75.,
                    y - 12.,
                    62.,
                    24.,
                    format!("{h:02}:{m:02}:{s:02}"),
                    12.,
                    c.p.muted,
                    false,
                    1,
                );
            }
        }
    }
    fn nav(&self, c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, i: usize, vertical: bool) {
        let sel = i == self.page;
        let hover = c.hover(x, y, w, h);
        let mut color = c.p.fg;
        if c.theme == Theme::Jade {
            color = 0xffecfff5;
        }
        let compact = !self.theme.studio();
        let radius = if vertical {
            12.
        } else if c.theme == Theme::Classic {
            4.
        } else {
            16.
        };
        if c.theme == Theme::Koi && (sel || hover) {
            let (top, bottom, edge) = if sel {
                (0x583ca595, 0x5a11635e, 0x889ce0d3)
            } else {
                (c.p.wash, 0x07388d87, c.p.line)
            };
            c.grad(x, y, w, h, radius, top, bottom);
            c.rect(x, y, w, h, radius, 0, edge);
        } else if sel || hover || compact {
            c.grad(
                x,
                y,
                w,
                h,
                radius,
                if sel {
                    0x57a7bdff
                } else if hover {
                    0x35b5bff5
                } else {
                    0x15ffffff
                },
                if sel { 0x254992ff } else { 0x04d6ffff },
            );
            c.rect(
                x,
                y,
                w,
                h,
                radius,
                0,
                if sel { 0x81899dff } else { 0x23ffffff },
            );
        }
        if vertical {
            c.icon(ICONS[i], x + 17., y + 13., 18., color);
        }
        let dx = if vertical { 49. } else { 0. };
        c.text(
            x + dx,
            y,
            w - dx,
            h,
            if vertical { NAMES[i] } else { SHORT[i] },
            if vertical {
                13.
            } else if compact {
                11.5
            } else {
                13.
            },
            color,
            sel,
            if vertical { -1 } else { 0 },
        );
        c.hit(x, y, w, h, format!("nav:{i}"));
    }
    fn header(&self, c: &mut Canvas, w: f32, h: f32) -> (f32, f32, f32, f32) {
        let t = self.theme;
        let p = c.p;
        if t.studio() {
            if t != Theme::Koi {
                let photo = if t == Theme::Prism { "prism.jpg" } else { "abyss.jpg" };
                c.image(photo, 0., 0., w, h);
                c.grad(0., 0., w, h, 0., 0x20372e78, 0x28141842);
                self.shade(c, w, h);
            }
            if matches!(t, Theme::Abyss | Theme::Koi) {
                if t == Theme::Koi {
                    c.grad(0., 0., w, 70., 0., 0x86051d21, 0x00051d21);
                    c.grad(0., 0., w, 18., 0., 0x29d3fff4, 0x00d3fff4);
                    c.image("koi-logo", 26., 22., 27., 28.);
                } else {
                    c.grad(0., 0., w, 37., 0., 0x53ffffff, 0x00101944);
                    c.grad(0., 0., w, 5., 0., 0x5affffff, 0x00FFFFFF);
                    c.image("prism-logo.png", 26., 22., 27., 28.);
                }
                c.text(
                    64.,
                    15.,
                    130.,
                    42.,
                    "Codex Pulse",
                    16.,
                    0xffffffff,
                    true,
                    -1,
                );
                let mut x = 184.;
                let small = w < 975.;
                for i in 0..7 {
                    let b = if i == 0 {
                        if small {
                            68.
                        } else {
                            77.
                        }
                    } else if small {
                        43.
                    } else {
                        50.
                    };
                    self.nav(c, x, 20., b, 34., i, false);
                    x += b + 3.;
                }
                self.controls(c, w, 37., false);
                (23., 70., w - 46., h - 92.)
            } else {
                c.grad(21., 19., 191., h - 41., 19., 0x21ffffff, 0x191d275a);
                c.rect(21., 19., 191., h - 41., 19., 0, 0x77dae1ff);
                c.image("prism-logo.png", 42., 43., 40., 40.);
                c.text(90., 40., 118., 46., "Codex Pulse", 16., p.fg, true, -1);
                for i in 0..7 {
                    self.nav(
                        c,
                        35.,
                        114. + 48. * i as f32 + if i == 6 { 22. } else { 0. },
                        164.,
                        44.,
                        i,
                        true,
                    );
                }
                c.line(48., 410., 186., 410., 0x77ffffff, 1.);
                c.rect(35., h - 100., 164., 63., 12., 0x22ffffff, 0x35ffffff);
                c.circle(
                    75.,
                    h - 68.,
                    4.,
                    if self.net.auto() { p.good } else { p.muted },
                    0,
                );
                c.text(
                    92.,
                    h - 87.,
                    102.,
                    22.,
                    if self.net.auto() {
                        "自动监测"
                    } else {
                        "仅被动监测"
                    },
                    13.,
                    p.fg,
                    true,
                    -1,
                );
                c.text(92., h - 67., 102., 20., "探测模式", 11., p.muted, false, -1);
                c.hit(35., h - 100., 164., 63., "auto");
                c.text(237., 25., 290., 36., NAMES[self.page], 23., p.fg, true, -1);
                let (yy, m, d, hr, mi, se) = local(now());
                let dow = ((stamp(yy, m, d, 0, 0, 0) + 28800) / 86400 + 3) % 7;
                c.text(
                    237.,
                    60.,
                    295.,
                    23.,
                    format!(
                        "{m} 月 {d} 日   星期{}     {hr:02}:{mi:02}:{se:02}",
                        ["一", "二", "三", "四", "五", "六", "日"][dow as usize]
                    ),
                    12.,
                    p.fg,
                    false,
                    -1,
                );
                self.controls(c, w, 54., false);
                (235., 101., w - 259., h - 123.)
            }
        } else {
            self.compact_bar(c, w, h);
            (1., 44., w - 2., h - 46.)
        }
    }
    fn shade(&self, c: &mut Canvas, w: f32, h: f32) {
        let a = self.opacity as i32 - 80;
        if a != 0 {
            c.rect(
                0.,
                0.,
                w,
                h,
                0.,
                ((a.unsigned_abs() * 3) << 24) | if a > 0 { c.p.bg & 0xffffff } else { 0x839eb9 },
                0,
            );
        }
    }
    fn compact_bar(&self, c: &mut Canvas, w: f32, h: f32) {
        let t = self.theme;
        let p = c.p;
        if t == Theme::Jade {
            c.image("jade.jpg", 0., 0., w, h);
            c.rect(0., 0., w, h, 0., 0xbff8faf2, 0);
        }
        if t == Theme::Classic {
            c.grad(0., 0., w, h, 0., 0xff112537, 0xff081422);
        }
        let (a, b) = match t {
            Theme::Gold => (0xff342d27, 0xff111113),
            Theme::Jade => (0xff205c50, 0xff144439),
            Theme::Classic => (0xff101a26, 0xff101a26),
            Theme::Matrix => (0xff071c15, 0xff04110e),
            Theme::Koi => (0xcc10383d, 0x99062229),
            _ => (0x440e1848, 0x33101749),
        };
        if t != Theme::Koi {
            self.shade(c, w, h);
        }
        c.grad(0., 0., w, 43., 0., a, b);
        c.line(0., 43., w, 43., p.line, 1.);
        let color = if t == Theme::Jade {
            0xffa9f4d6
        } else {
            p.accent
        };
        if t == Theme::Classic {
            c.icon("activity", 15., 6., 30., color);
        } else {
            c.circle(30., 22., 11., 0, color);
            let points = (0..29)
                .map(|i| {
                    let f = i as f32 / 28.;
                    (16. + f * 28., 22. - (f * std::f32::consts::TAU).sin() * 6.)
                })
                .collect::<Vec<_>>();
            c.chart(&points, 0., color, 1.6);
        }
        c.text(54., 3., 51., 37., "Codex", 14.5, 0xfff2f8ff, true, -1);
        c.text(100., 3., 48., 37., "Pulse", 14.5, color, true, -1);
        if !self.mini {
            c.hit(10., 6., 36., 31., "nav:0");
            let mut x = 151.;
            let width = ((w - 462.) / 6.).clamp(37., 45.);
            for i in [3, 4, 1, 2, 5, 6] {
                self.nav(c, x, 7., width - 3., 28., i, false);
                x += width;
            }
        }
        self.controls(c, w, 21., true);
    }

    fn content(&self, c: &mut Canvas, i: usize, x: f32, y: f32, w: f32, h: f32, zoom: f32) {
        if zoom <= 0. || w <= 0. || h <= 0. {
            return;
        }
        c.begin(i as i32, x, y, zoom);
        if i > 0 && c.theme.studio() {
            if matches!(self.page, 2..=5) {
                c.page_panel(w, h);
            } else {
                c.panel(0., 0., w, h);
            }
            c.rounded_clip(0., 0., w, h, 17.);
        } else if i == 0 && self.page != 6 && self.theme.studio() {
            c.clip(-9., -5., w + 18., h + 15.);
        } else {
            c.clip(0., 0., w, h);
        }
        match i {
            0 => self.net.draw(c, w, h),
            1 => self.weather.draw(c, w, h),
            2 => self.calendar.draw(c, w, h),
            3 => self.markets.draw(c, w, h),
            4 => self.portfolio.draw(c, w, h),
            5 => self.res.draw(c, w, h),
            _ => {}
        }
        c.unclip();
        c.end();
    }
    fn dashboard_tile(&self, c: &mut Canvas, x: f32, y: f32, t: design::Tile, compact: bool) {
        let (x, y) = (x + t.x, y + t.y);
        let (w, h) = (t.w / t.zoom, t.h / t.zoom);
        let first = c.hits.len();
        // Draw the frame once at workspace DPI, so all the corners,
        // outlines and gutters match regardless of the panel's text scale.
        if c.theme.studio() {
            c.panel(x, y, t.w, t.h);
        } else {
            c.rect(x, y, t.w, t.h, 13., c.p.wash, c.p.line);
        }
        c.rounded_clip(x, y, t.w, t.h, if c.theme.studio() { 17. } else { 13. });
        c.begin(t.page as i32, x, y, t.zoom);
        match t.page {
            0 => self.net.draw_wide(c, w, h),
            1 if compact => self.weather.draw_compact(c, w, h),
            2 if compact && w < 670. => self.calendar.draw_compact(c, w, h),
            3 if compact => self.markets.draw_compact(c, w, h),
            4 if compact => self.portfolio.draw_compact(c, w, h),
            5 if compact => self.res.draw_compact(c, w, h),
            1 => self.weather.draw(c, w, h),
            2 => self.calendar.draw_wide(c, w, h),
            3 => self.markets.draw(c, w, h),
            4 => self.portfolio.draw(c, w, h),
            5 => self.res.draw(c, w, h),
            _ => {}
        }
        c.end();
        c.unclip();
        for hit in &mut c.hits[first..] {
            let right = (hit.x + hit.w).min(x + t.w);
            let bottom = (hit.y + hit.h).min(y + t.h);
            hit.x = hit.x.max(x);
            hit.y = hit.y.max(y);
            hit.w = (right - hit.x).max(0.);
            hit.h = (bottom - hit.y).max(0.);
        }
    }
    pub fn draw(&self, c: &mut Canvas, w: f32, h: f32) {
        let p = c.p;
        if self.mini {
            if matches!(self.theme, Theme::Abyss | Theme::Prism) {
                c.image(
                    if self.theme == Theme::Abyss {
                        "abyss.jpg"
                    } else {
                        "prism.jpg"
                    },
                    0.,
                    0.,
                    w,
                    h,
                );
            }
            self.compact_bar(c, w, h);
            c.begin(0, 0., 0., 1.);
            self.net.mini(c, w, h);
            c.end();
        } else {
            let (x, y, rw, rh) = self.header(c, w, h);
            if self.page != 6 {
                let size = (rw
                    / if matches!(self.theme, Theme::Abyss | Theme::Koi) {
                        888.
                    } else {
                        702.
                    })
                .min(rh / 609.)
                .clamp(0.1, 1.);
                self.content(c, self.page, x, y, rw / size, rh / size, size);
            } else {
                let ids = (0..6)
                    .filter(|i| self.mask & (1 << i) > 0)
                    .collect::<Vec<_>>();
                if rw < 5. || rh < 5. {
                    return;
                }
                if let Some(tiles) = design::dashboard(&ids, rw, rh, self.fit) {
                    self.scroll_limit.set(0.);
                    for tile in tiles {
                        self.dashboard_tile(c, x, y, tile, false);
                    }
                } else if let Some(tiles) = design::overview(&ids, rw, rh, self.fit) {
                    self.scroll_limit.set(0.);
                    for tile in tiles {
                        self.dashboard_tile(c, x, y, tile, true);
                    }
                } else {
                    let l = design::grid(ids.len() as i32, rw as f64, rh as f64, 12., self.fit);
                    let th = if self.fit {
                        rh / l.rows as f32
                    } else {
                        (l.height as f32 + 9.).max(511.)
                    };
                    let board = th * l.rows as f32;
                    let limit = (board - rh).max(0.);
                    self.scroll_limit.set(limit);
                    let scroll = self.scroll.min(limit);
                    let rw = if limit > 0. {
                        c.rect(
                            x + rw - 10.,
                            y + scroll * rh / board,
                            7.,
                            rh * rh / board,
                            3.,
                            c.p.line,
                            0,
                        );
                        rw - 13.
                    } else {
                        rw
                    };
                    let first = c.hits.len();
                    c.clip(x, y, rw, rh);
                    for (n, &i) in ids.iter().enumerate() {
                        let row = n as i32 / l.columns;
                        let col = n as i32 % l.columns;
                        let tw = rw
                            / if row == l.rows - 1 {
                                l.last as f32
                            } else {
                                l.columns as f32
                            };
                        let scale = ((tw - 9.)
                            / if self.theme.studio() && i == 0 {
                                868.
                            } else {
                                706.
                            })
                        .min((th - 9.) / 609.)
                        .clamp(0.05, 1.);
                        let a = x + tw * col as f32 + 4.;
                        let b = y + th * row as f32 + 4. - scroll;
                        if b + th < y || b >= y + rh {
                            continue;
                        }
                        c.rect(a, b, tw - 8., th - 8., 10., p.wash, p.line);
                        self.content(c, i, a, b, (tw - 8.) / scale, (th - 8.) / scale, scale);
                    }
                    c.unclip();
                    for hit in &mut c.hits[first..] {
                        let bottom = (hit.y + hit.h).min(y + rh);
                        hit.y = hit.y.max(y);
                        hit.h = (bottom - hit.y).max(0.);
                    }
                }
            }
        }
        c.rect(
            0.7,
            0.7,
            w - 1.4,
            h - 1.4,
            if self.theme.studio() { 8. } else { 5. },
            0,
            if self.theme == Theme::Koi {
                p.line
            } else if self.theme.studio() {
                0x668ba3df
            } else {
                p.line
            },
        );
        if self.menu != 0 {
            c.hit(0., 0., w, h, "cancel");
            let compact = self.mini && self.menu == 1;
            let height = if self.menu == 3 {
                58.
            } else if self.menu == 2 {
                320.
            } else if compact {
                96.
            } else {
                286.
            };
            let x = if self.mini {
                6.
            } else {
                (w - if self.menu == 2 { 440. } else { 367. }).max(6.)
            };
            let y: f32 = if self.mini {
                5.
            } else if self.theme.studio() {
                61.
            } else {
                41.
            };
            let y = if self.mini { y } else { y.min(h - height - 6.) };
            let width = if self.mini { w - 12. } else { 204. };
            c.rect(x, y, width, height, 13., p.panel, p.accent);
            if self.menu == 3 {
                c.text(
                    x + 6.,
                    y + 2.,
                    width - 12.,
                    19.,
                    "背景浓度",
                    12.,
                    p.muted,
                    false,
                    0,
                );
                for i in 0..5 {
                    c.button(
                        x + 6. + (width - 10.) * i as f32 / 5.,
                        y + 23.,
                        (width - 10.) / 5. - 3.,
                        26.,
                        format!("alpha:{}", 60 + i * 10),
                        format!("{}", 60 + i * 10),
                        (if self.theme == Theme::Koi { self.koi_opacity } else { self.opacity }) == 60 + i * 10,
                    );
                }
            } else {
                for i in 0..6 {
                    let label = if self.menu == 1 {
                        THEMES[i].name()
                    } else {
                        NAMES[i]
                    };
                    let active = if self.menu == 1 {
                        THEMES[i] == self.theme
                    } else {
                        self.choice & (1 << i) != 0
                    };
                    let (a, b, bw, bh) = if compact {
                        let col = (width - 16.) / 2.;
                        (x + 8. + (i % 2) as f32 * col, y + 4. + (i / 2) as f32 * 21., col - 3., 20.)
                    } else {
                        (x + 8., y + 7. + i as f32 * 38., 188., 34.)
                    };
                    if active || c.hover(a, b, bw, bh) {
                        c.rect(
                            a,
                            b,
                            bw,
                            bh,
                            8.,
                            p.wash,
                            if active { p.accent } else { p.line },
                        );
                    }
                    if self.menu == 1 {
                        c.circle(
                            a + 18.,
                            b + bh / 2.,
                            7.,
                            [
                                0xff4dffb3, 0xffe9ba65, 0xff5198e9, 0xff8ebca6, 0xffc280fa,
                                0xff656bea,
                            ][i],
                            0x88ffffff,
                        );
                    } else {
                        c.icon(ICONS[i], a + 7., b + 7., 18., p.accent);
                    }
                    c.text(a + 34., b, bw - 39., bh, label, 13., p.fg, active, -1);
                    if active {
                        c.icon(
                            "circle-check",
                            a + bw - 24.,
                            b + bh / 2. - 8.,
                            16.,
                            p.accent,
                        );
                    }
                    c.hit(
                        a,
                        b,
                        bw,
                        bh,
                        format!("{}:{i}", if self.menu == 1 { "skin" } else { "tile" }),
                    );
                }
                if self.menu == 1 {
                    // The seventh theme has its own live scene and playback control.
                    let row = y + if compact { 71. } else { 245. };
                    let bh = if compact { 21. } else { 34. };
                    let a = x + 8.;
                    let bw = width - 16.;
                    let mid = row + bh / 2.;
                    let divider = row - if compact { 3. } else { 7. };
                    c.line(a + 4., divider, a + bw - 4., divider, p.line, 1.);
                    let active = self.theme == Theme::Koi;
                    let mut toggle = bw;
                    if let Some(paused) = crate::koi::paused() {
                        toggle -= 32.;
                        let button = a + bw - 28.;
                        if c.hover(button, row, 28., bh) {
                            c.rect(button, row, 28., bh, 8., p.wash, p.line);
                        }
                        c.icon(
                            if paused { "player-play" } else { "player-pause" },
                            button + 6., mid - 8., 16., p.accent,
                        );
                        c.hit(button, row, 28., bh, "koi-pause");
                    }
                    if c.hover(a, row, toggle, bh) || active {
                        c.rect(a, row, toggle, bh, 8., p.wash, if active { p.accent } else { p.line });
                    }
                    let cx = a + 18.;
                    let water = if active { 0xff237772 } else { 0xff296695 };
                    c.circle(cx, mid, 8., water, 0x7affffff);
                    c.chart(
                        &[(cx - 4., mid + 3.), (cx - 1., mid), (cx + 1., mid - 1.5)],
                        0.,
                        0xffeffffa,
                        2.,
                    );
                    c.circle(cx + 2., mid - 2., 2.4, 0xffffa05b, 0);
                    c.line(cx - 3., mid + 2., cx - 2., mid + 5., 0xffeffffa, 1.4);
                    c.line(cx - 3., mid + 2., cx - 6., mid + 1., 0xffeffffa, 1.4);
                    c.text(a + 34., row, 61., bh, Theme::Koi.name(), 13., p.fg, active, -1);
                    if active {
                        c.icon("circle-check", a + toggle - 24., mid - 8., 16., p.accent);
                    } else {
                        c.text(a + toggle - 62., row, 52., bh, "Ctrl+K", 11.5, p.muted, false, 1);
                    }
                    c.hit(a, row, toggle, bh, "koi");
                } else if self.menu == 2 {
                    c.button(
                        x + 8.,
                        y + 239.,
                        188.,
                        28.,
                        "fit",
                        if self.fit {
                            "适应窗口  ·  全部同屏"
                        } else {
                            "可读尺寸  ·  滚轮翻页"
                        },
                        false,
                    );
                    c.button(x + 8., y + 277., 88., 32., "single", "单页", false);
                    c.button(x + 104., y + 277., 92., 32., "apply", "应用", true);
                }
            }
        }
        if self.message_end > now() {
            let wide = w.min(540.) - 30.;
            c.rect((w - wide) / 2., h - 52., wide, 40., 11., p.panel, p.accent);
            c.text(
                (w - wide) / 2. + 5.,
                h - 52.,
                wide - 10.,
                40.,
                &self.message,
                13.,
                p.fg,
                false,
                0,
            );
        }
    }
}
