use crate::{calendar::calendar, ui::Canvas, util::*};
const WEEK: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];

fn today() -> i64 {
    if sample() {
        stamp(2026, 12, 31, 0, 0, 0)
    } else {
        let (y, m, d, ..) = local(now());
        stamp(y, m, d, 0, 0, 0)
    }
}
fn ordinal(y: i32, t: i64) -> usize {
    ((t - stamp(y, 1, 1, 0, 0, 0)) / 86400 + 1) as usize
}
fn day(t: i64) -> Vec<String> {
    let (y, m, d, ..) = date(t);
    calendar(y as usize, m as usize, d as usize, ordinal(y, t))
        .map(|(_, s)| s.split('\n').map(str::to_owned).collect())
        .unwrap_or_else(|| vec![String::new(); 6])
}
fn dow(t: i64) -> i64 {
    ((t + 28800).div_euclid(86400) + 3).rem_euclid(7)
}
pub struct Page {
    selected: i64,
    edit: Option<String>,
    error: bool,
}
impl Page {
    pub fn new() -> Self {
        Self {
            selected: today(),
            edit: None,
            error: false,
        }
    }
    pub fn input(&self) -> bool {
        self.edit.is_some()
    }
    pub fn tick(&mut self, _: bool) {}
    pub fn click(&mut self, id: &str) {
        let (y, m, d, ..) = date(self.selected);
        let mut t = self.selected;
        match id {
            "date" => {
                self.edit = Some(String::new());
                self.error = false;
                return;
            }
            "__esc" => {
                self.edit = None;
                self.error = false;
                return;
            }
            "__backspace" => {
                if let Some(s) = self.edit.as_mut() {
                    s.pop();
                }
                return;
            }
            "go" | "__enter" => {
                if let Some(s) = &self.edit {
                    let s = s.replace('/', "-");
                    let arr: Vec<_> = s.split('-').filter_map(|v| v.parse::<i32>().ok()).collect();
                    if let &[y, m, d] = arr.as_slice() {
                        if (1901..=2100).contains(&y)
                            && (1..=12).contains(&m)
                            && (1..=31).contains(&d)
                            && date(stamp(y, m, d, 0, 0, 0)) == (y, m, d, 0, 0, 0)
                        {
                            t = stamp(y, m, d, 0, 0, 0)
                        } else {
                            self.error = true;
                            return;
                        }
                    } else {
                        self.error = true;
                        return;
                    }
                }
            }
            "today" => t = today(),
            s if s.starts_with("__char:") => {
                if let Some(s2) = &mut self.edit {
                    let z = &s[7..];
                    if s2.len() < 10 && z.chars().all(|c| c.is_ascii_digit() || "-/".contains(c)) {
                        s2.push_str(z);
                    }
                }
                return;
            }
            s if s.starts_with("d:") => t = s[2..].parse().unwrap_or(t),
            _ => {
                let delta = match id {
                    "prev" | "__up" => -1,
                    "next" | "__down" => 1,
                    "year-" => -12,
                    "year+" => 12,
                    _ => 0,
                };
                let mm = m - 1 + delta;
                let yy = y + mm.div_euclid(12);
                let mo = mm.rem_euclid(12) + 1;
                t = stamp(yy, mo, d, 0, 0, 0);
                while date(t).1 != mo {
                    t -= 86400;
                }
            }
        }
        self.selected = t.clamp(stamp(1901, 1, 1, 0, 0, 0), stamp(2100, 12, 31, 0, 0, 0));
        self.edit = None;
        self.error = false;
    }
    fn distance(&self, current: i64) -> String {
        let offset = (self.selected - current) / 86400;
        if self.error {
            "日期无效".into()
        } else if offset == 0 {
            "今天".into()
        } else if offset > 0 {
            format!("{offset} 天后")
        } else {
            format!("{} 天前", -offset)
        }
    }
    fn date_field(&self, c: &mut Canvas, x: f32, y: f32, w: f32, radius: f32) {
        let p = c.p;
        let (year, month, day, ..) = date(self.selected);
        let fmt = format!("{year}-{month:02}-{day:02}");
        c.rect(
            x,
            y,
            w,
            28.,
            radius,
            p.wash,
            if self.error {
                p.bad
            } else if self.edit.is_some() {
                p.accent
            } else {
                p.line
            },
        );
        c.hit(x, y, w, 28., "date");
        c.text(
            x,
            y,
            w,
            28.,
            self.edit.as_deref().unwrap_or(&fmt),
            12.,
            p.fg,
            false,
            0,
        );
    }
    /// Landscape calendar for the tiled view. The date and its controls have
    /// their own column so even the sixth week has room for lunar dates.
    pub fn draw_wide(&self, c: &mut Canvas, w: f32, h: f32) {
        let p = c.p;
        let t = self.selected;
        let (y, m, d, ..) = date(t);
        let current = today();
        let a = day(t);
        let pad = 15.;
        let split = (w * 0.27).clamp(184., 238.);
        let rail = split - pad * 2.;
        let left = split + pad;
        let buttons = h - pad - 63.;
        let body = buttons - 48.;
        c.line(split, pad, split, h - pad, p.line, 1.);
        c.line(pad, 46., split - pad, 46., p.line, 1.);
        c.text(
            pad,
            12.,
            rail,
            28.,
            format!("{y} 年 {m} 月"),
            17.,
            p.fg,
            true,
            0,
        );
        c.text(
            pad,
            48.,
            rail,
            body * 0.44,
            d.to_string(),
            (body * 0.34).min(66.),
            p.accent,
            true,
            0,
        );
        let mut weekday = format!("星期{}", WEEK[dow(t) as usize]);
        if !a[4].is_empty() {
            weekday.push_str("  ·  ");
            weekday.push_str(&a[4]);
        }
        let label_size = if weekday.chars().count() > 12 {
            12.
        } else {
            14.
        };
        c.text(
            pad,
            48. + body * 0.44,
            rail,
            body * 0.15,
            weekday,
            label_size,
            p.fg,
            true,
            0,
        );
        c.text(
            pad,
            48. + body * 0.59,
            rail,
            body * 0.16,
            format!("农历  {}  {}{}", a[0], a[1], a[2]),
            12.,
            p.muted,
            false,
            0,
        );
        c.text(
            pad,
            48. + body * 0.75,
            rail,
            body * 0.16,
            format!("{}  ·  第 {} 天", self.distance(current), ordinal(y, t)),
            12.,
            if self.error { p.bad } else { p.muted },
            false,
            0,
        );
        let step = (rail - 42. - 16.) / 4.;
        let mut x = pad;
        for (id, label) in [
            ("year-", "«"),
            ("prev", "‹"),
            ("today", "今天"),
            ("next", "›"),
            ("year+", "»"),
        ] {
            let size = if id == "today" { 42. } else { step };
            c.button(x, buttons, size, 28., id, label, false);
            x += size + 4.;
        }
        self.date_field(c, pad, buttons + 35., rail - 48., 7.);
        c.button(
            split - pad - 42.,
            buttons + 35.,
            42.,
            28.,
            "go",
            "前往",
            false,
        );

        self.weeks(c, left, w - pad, 12., 50., h - pad);
    }

    // On the narrow fifth tile the date rail would consume half the width.
    // Keep all seven day columns together and move navigation above the grid.
    pub fn draw_compact(&self, c: &mut Canvas, w: f32, h: f32) {
        let p = c.p;
        let (y, m, _, ..) = date(self.selected);
        let a = day(self.selected);
        let pad = 12.;
        c.text(
            pad + 3.,
            8.,
            w - 210.,
            30.,
            format!("{y} 年 {m} 月"),
            16.,
            p.fg,
            true,
            -1,
        );
        let mut x = w - pad - 180.;
        for (id, label) in [
            ("year-", "«"),
            ("prev", "‹"),
            ("today", "今天"),
            ("next", "›"),
            ("year+", "»"),
        ] {
            let size = if id == "today" { 44. } else { 30. };
            c.button(x, 10., size, 27., id, label, false);
            x += size + 4.;
        }
        self.weeks(c, pad, w - pad, 39., 71., h - 49.);
        c.line(pad, h - 46., w - pad, h - 46., p.line, 1.);
        self.date_field(c, pad, h - 37., 99., 6.);
        c.button(pad + 104., h - 37., 40., 28., "go", "前往", false);
        let details = if self.error {
            "日期无效".to_owned()
        } else {
            format!(
                "{}  ·  农历 {} {}{}",
                self.distance(today()),
                a[0],
                a[1],
                a[2]
            )
        };
        c.text(
            pad + 150.,
            h - 37.,
            w - 2. * pad - 151.,
            28.,
            details,
            12.,
            if self.error { p.bad } else { p.muted },
            false,
            1,
        );
    }

    fn weeks(&self, c: &mut Canvas, left: f32, right: f32, header: f32, top: f32, bottom: f32) {
        let p = c.p;
        let t = self.selected;
        let current = today();
        let (y, m, ..) = date(t);
        let cw = (right - left) / 7.;
        let first = stamp(y, m, 1, 0, 0, 0);
        let start = first - dow(first) * 86400;
        let weeks = if date(start + 35 * 86400).1 == m {
            6
        } else {
            5
        };
        let ch = (bottom - top) / weeks as f32;
        let large = ch >= 44.;
        for (i, name) in WEEK.iter().enumerate() {
            c.text(
                left + i as f32 * cw,
                header,
                cw,
                28.,
                format!("周{name}"),
                13.,
                if i >= 5 { p.accent } else { p.muted },
                false,
                0,
            );
        }
        c.line(left, top - 4., right, top - 4., p.line, 1.);
        for i in 0..weeks * 7 {
            let time = start + i * 86400;
            let (_, month, day_num, ..) = date(time);
            let n = day(time);
            let x = left + (i % 7) as f32 * cw;
            let y = top + (i / 7) as f32 * ch;
            let mid = y + ch * 0.5;
            let selected = time == t;
            let fg = if selected {
                p.bg
            } else if month != m {
                (p.muted & 0xffffff) | 0xa3000000
            } else if i % 7 >= 5 {
                p.accent
            } else {
                p.fg
            };
            let fill = if selected {
                p.accent
            } else if c.hover(x, y, cw, ch) {
                p.line
            } else if i % 7 >= 5 && month == m {
                p.wash
            } else {
                0
            };
            if fill != 0 || time == current {
                c.rect(
                    x + 2.,
                    y + 1.5,
                    cw - 4.,
                    ch - 3.,
                    8.,
                    fill,
                    if time == current { p.accent } else { 0 },
                );
            }
            c.hit(x, y, cw, ch, format!("d:{time}"));
            c.text(
                x,
                mid - if large { 18. } else { 16. },
                cw,
                18.,
                day_num.to_string(),
                if large { 16. } else { 14. },
                fg,
                true,
                0,
            );
            let lunar = if selected || month != m {
                fg
            } else if n[4].is_empty() {
                p.muted
            } else {
                p.accent
            };
            c.text(
                x,
                mid + 0.5,
                cw,
                15.,
                &n[5],
                if large { 12. } else { 11. },
                lunar,
                false,
                0,
            );
            if time == current {
                c.circle(x + cw - 10., y + 9., 2., fg, 0);
            }
        }
    }
    pub fn draw(&self, c: &mut Canvas, w: f32, h: f32) {
        let p = c.p;
        let t = self.selected;
        let (y, m, d, ..) = date(t);
        let a = day(t);
        let pad = if w > 850. { 21. } else { 16. };
        c.text(
            pad,
            18.,
            220.,
            40.,
            format!("{y} 年 {m} 月"),
            20.,
            p.fg,
            true,
            -1,
        );
        let mut x = w - pad - 327.;
        self.date_field(c, x, 24., 101., 1.);
        x += 106.;
        for (id, s, b) in [
            ("go", "前往", 38.),
            ("today", "今天", 38.),
            ("year-", "«", 28.),
            ("prev", "‹", 28.),
            ("next", "›", 28.),
            ("year+", "»", 28.),
        ] {
            c.button(x, 24., b, 28., id, s, false);
            x += b + 6.;
        }
        let g = w - 2. * pad;
        c.rect(pad, 69., g, 86., 15., p.wash, p.line);
        c.text(
            pad + 12.,
            69.,
            68.,
            86.,
            d.to_string(),
            43.,
            p.accent,
            true,
            0,
        );
        c.text(
            pad + 83.,
            86.,
            g - 220.,
            26.,
            format!("农历  {}  {}{}", a[0], a[1], a[2]),
            16.,
            p.fg,
            true,
            -1,
        );
        c.text(
            pad + 83.,
            113.,
            g - 202.,
            24.,
            format!(
                "星期{}    {y} 年 {m} 月 {d} 日   {}",
                WEEK[dow(t) as usize],
                a[4]
            ),
            13.,
            p.muted,
            false,
            -1,
        );
        let current = today();
        c.text(
            w - pad - 174.,
            88.,
            150.,
            25.,
            self.distance(current),
            15.,
            p.accent,
            true,
            1,
        );
        c.text(
            w - pad - 174.,
            113.,
            150.,
            22.,
            format!("全年第 {} 天", ordinal(y, t)),
            12.,
            p.muted,
            false,
            1,
        );
        let first = stamp(y, m, 1, 0, 0, 0);
        let cw = g / 7.;
        let ch = (h - 213.) / 6.;
        for i in 0..7 {
            c.text(
                pad + cw * i as f32,
                164.,
                cw,
                32.,
                format!("周{}", WEEK[i]),
                13.,
                if i >= 5 { p.accent } else { p.muted },
                false,
                0,
            );
        }
        for i in 0..42 {
            let time = first + (i - dow(first)) * 86400;
            let (_, month, d, ..) = date(time);
            let n = day(time);
            let x = pad + (i % 7) as f32 * cw;
            let yy = 198. + (i / 7) as f32 * ch;
            let selected = t == time;
            let today = time == current;
            let fg = if selected {
                p.bg
            } else if month != m {
                (p.muted & 0xffffff) | 0xa3000000
            } else if i % 7 >= 5 {
                p.accent
            } else {
                p.fg
            };
            let fill = if selected {
                p.accent
            } else if c.hover(x, yy, cw, ch) {
                p.line
            } else if month != m {
                p.wash & 0x07ffffff
            } else if i % 7 >= 5 {
                p.wash
            } else {
                p.wash & 0x0fffffff
            };
            c.rect(
                x + 4.,
                yy + 4.,
                cw - 8.,
                ch - 8.,
                16.,
                fill,
                if today { p.accent } else { 0 },
            );
            c.hit(x + 2., yy + 2., cw - 4., ch - 4., format!("d:{time}"));
            c.text(
                x,
                yy + ch * 0.5 - 21.,
                cw,
                23.,
                d.to_string(),
                17.,
                fg,
                true,
                0,
            );
            c.text(
                x,
                yy + ch * 0.5 + 2.,
                cw,
                19.,
                &n[5],
                12.,
                if selected || month != m {
                    fg
                } else if n[4].is_empty() {
                    p.muted
                } else {
                    p.accent
                },
                false,
                0,
            );
            if today {
                c.circle(x + cw * 0.5 + 25., yy + ch * 0.5 - 15., 2.3, fg, 0);
            }
        }
    }
}
