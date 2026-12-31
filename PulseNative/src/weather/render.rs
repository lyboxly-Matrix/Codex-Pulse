use super::*;

pub(super) fn alpha(color: u32, a: u32) -> u32 {
    (color & 0xffffff) | (a << 24)
}
fn blend(left: u32, right: u32, t: f32) -> u32 {
    let component = |shift: u32| {
        let l = ((left >> shift) & 255) as f32;
        let r = ((right >> shift) & 255) as f32;
        ((l + (r - l) * t).round() as u32) << shift
    };
    component(24) | component(16) | component(8) | component(0)
}
pub(super) fn hot(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, id: &str) {
    if c.hover(x, y, w, h) {
        c.rect(x, y, w, h, 8., c.p.wash, c.p.line);
    }
    c.hit(x, y, w, h, id);
}
fn sky_color(c: &Canvas, code: i32) -> u32 {
    match c.theme {
        Theme::Gold => {
            if code >= 51 {
                0xffe3d7be
            } else {
                0xffffedc5
            }
        }
        Theme::Jade => {
            if code <= 1 {
                0xffaf6815
            } else {
                0xff18523e
            }
        }
        _ if code <= 1 => 0xffffdf86,
        Theme::Abyss | Theme::Prism => {
            if code >= 51 {
                0xffb3deff
            } else {
                0xffdcdcff
            }
        }
        Theme::Classic => {
            if code >= 51 {
                0xff99daff
            } else {
                0xffd3f4ff
            }
        }
        _ => match code {
            51 | 53 | 55 => 0xff83ede1,
            51.. => 0xff93d7ff,
            _ => 0xffd2fff5,
        },
    }
}
fn grade_ink(c: &Canvas, m: Option<Match>) -> u32 {
    match m.map(|m| m.rank) {
        Some(0) => c.p.good,
        Some(1) if c.theme.studio() => 0xffb5c7ff,
        Some(1) => c.p.warn,
        Some(2) => c.p.bad,
        _ => c.p.muted,
    }
}
fn slot_label(m: Option<Match>) -> String {
    match m {
        Some(g) if g.rank < 2 => format!("{} {:02}:00", grade(m), g.start % 24),
        Some(_) => grade(m).into(),
        None => "—".into(),
    }
}
fn badge(c: &mut Canvas, x: f32, y: f32, symbol: &str, title: &str) {
    c.icon(symbol, x, y - 9., 18., c.p.fg);
    c.text(x + 24., y - 12., 180., 24., title, 14., c.p.fg, true, -1);
}
fn weather_colors(t: Theme) -> (u32, u32, u32) {
    // Low, high and unfilled portions of the temperature scales.
    match t {
        Theme::Koi => (0xff8eb9f9, 0xffa4fcee, 0x637397cf),
        Theme::Abyss => (0xff9288f9, 0xffa4fcee, 0xff435e97),
        Theme::Prism => (0xff99b7ff, 0xffa5fcec, 0x5588b1e4),
        Theme::Classic => (0xff49aef4, 0xffaeecff, 0xff28475f),
        Theme::Jade => (0xff217a60, 0xff437242, 0xffbfd4c5),
        Theme::Gold => (0xffb98740, 0xffffdf93, 0xff39352f),
        Theme::Matrix => (0xff36c7bb, 0xffb1ff86, 0xff234440),
    }
}
fn heading_bg(c: &mut Canvas, x: f32, w: f32, h: f32, file: &str, art: bool) {
    if art {
        // Preserve a round sun in the Jade scene as the window gets wider.
        let iw = (h * 3.).min(w);
        c.rect(x, x, w, h, 0., 0xffe7f3e9, 0);
        c.image("jade.jpg", x + w - iw, x, iw, h);
        c.hgrad(x + w - iw, x, iw * 0.32, h, 0., 0xffe7f3e9, 0x00e7f3e9);
        return;
    }
    c.image(file, x, x, w, h);
    let (tint, left, mid, bottom) = match c.theme {
        Theme::Koi => (0x20142150, 0xea16214d, 0xb3142845, 0xf6131f45),
        Theme::Abyss | Theme::Prism => (0x20142150, 0xfa16214d, 0xdd142845, 0xff131f45),
        Theme::Matrix => (0x20051817, 0xdd031614, 0xa6041b1c, 0xf7051817),
        Theme::Gold => (0x331f160d, 0xe21d1a19, 0xb823211e, 0xfa100e0d),
        Theme::Jade => (0x0af2f9f1, 0xf2f2f9f1, 0xd2f2f9f1, 0x0af2f9f1),
        Theme::Classic => (0x20142431, 0xea0b1c2e, 0xbd0d2434, 0xf7071421),
    };
    c.rect(x, x, w, h, 0., tint, 0);
    let pivot = (w * 0.36).round();
    c.hgrad(x, x, pivot, h, 0., left, mid);
    c.hgrad(x + pivot, x, w * 0.36, h, 0., mid, alpha(mid, 0));
    c.grad(x, x + h * 0.64, w, h * 0.36, 0., alpha(bottom, 0), bottom);
}

impl Page {
    pub fn draw(&self, c: &mut Canvas, w: f32, h: f32) {
        self.draw_layout(c, w, h, false);
    }
    pub fn draw_compact(&self, c: &mut Canvas, w: f32, h: f32) {
        self.draw_layout(c, w, h, h < 609.);
    }
    fn draw_layout(&self, c: &mut Canvas, w: f32, h: f32, compact: bool) {
        let jade = c.theme == Theme::Jade;
        if self.jade.replace(jade) != jade {
            self.art.set(jade);
        }
        let x = if c.theme.studio() { 2. } else { 0. };
        let view = self.view();
        let v = view.as_ref();
        let inner = w - 2. * x;
        // Original WPF star rows are .85 : 1.2 after the fixed 290px rows.
        let room = h - 2. * x - 290.;
        let hero = if compact {
            // A horizontal week leaves the hour-by-hour plot at full resolution.
            room - (66. + (room - 161.) * 0.23).round().clamp(66., 88.)
        } else {
            (room * 0.85 / 2.05)
                .round()
                .max(114.)
                .min((room - 182.).max(95.))
        };
        if c.theme.studio() {
            c.rounded_clip(x, x, inner, h - 2. * x, 13.)
        }
        self.header(c, v, x, inner, hero);
        self.kick(c, v, x, inner, x + hero);
        let y = x + hero + 68.;
        self.hours(c, v, x, inner, y);
        if compact {
            self.week_strip(c, v, x, inner, y + 198., h - x - 24.);
        } else {
            self.days(c, v, x, inner, y + 198., h - x - 24.);
        }
        self.footer(c, v, x, inner, h - x - 24.);
        if self.dialog != Dialog::None {
            self.popup(c, v, w, h);
        }
        if c.theme.studio() {
            c.unclip();
        }
    }
    fn header(&self, c: &mut Canvas, v: Option<&View<'_>>, x: f32, w: f32, h: f32) {
        let p = c.p;
        let wuxi = self.city.is_wuxi();
        let art = self.jade.get() && (self.art.get() || !wuxi);
        let file = if wuxi {
            PHOTOS[self.photo]
        } else if self.city.name.starts_with("上海") {
            "Skyline.jpg"
        } else {
            "Taihu.jpg"
        };
        heading_bg(c, x, w, h, file, art);
        let top = x + (h - 141.).max(0.) / 2.;
        let bottom = x + h - (h - 141.).max(0.) / 2.;
        let anchor = x + 22.;
        let city_width = (self
            .city
            .name
            .chars()
            .map(|ch| if ch.is_ascii() { 12. } else { 20.5 })
            .sum::<f32>())
        .min(239.);
        if self.worker.is_none() {
            hot(c, anchor, top, city_width + 52., 31., "city")
        }
        c.icon("map-pin", anchor + 3., top + 3., 24., p.fg);
        c.text(
            anchor + 33.,
            top,
            city_width + 9.,
            30.,
            &self.city.name,
            20.,
            p.fg,
            false,
            -1,
        );
        c.icon(
            "chevron-down",
            anchor + 33. + city_width,
            top + 7.,
            16.,
            p.accent,
        );
        let button = match c.theme {
            Theme::Abyss | Theme::Prism => 0xcb213869,
            Theme::Jade => 0xedf9f9f1,
            Theme::Classic => 0xcc102d43,
            Theme::Gold => 0xc6211d19,
            _ => 0xcd051b19,
        };
        let reload = v.map_or_else(
            || "刷新".to_owned(),
            |v| format!("{} 更新", clock(v.f.local(v.f.timestamp))),
        );
        let rw = if v.is_some() { 98. } else { 65. };
        let rx = x + w - rw - if self.jade.get() { 8. } else { 18. };
        let ry = x + if self.jade.get() { 7. } else { 15. };
        c.rect(rx, ry, rw, 26., 9., button, 0);
        if self.worker.is_none() {
            hot(c, rx, ry, rw, 26., "reload");
        }
        c.icon("refresh", rx + 9., ry + 5., 16., p.fg);
        c.text(rx + 29., ry, rw - 34., 26., reload, 12., p.fg, false, 0);
        if wuxi {
            let title = if art {
                "青白玉镯"
            } else {
                TITLES[self.photo]
            };
            let label_width = title.chars().count() as f32 * 12. + 5.;
            let gw = label_width + if art { 48. } else { 76. };
            let gx = x + w - gw - if self.jade.get() { 8. } else { 18. };
            let gy = x + h - if self.jade.get() { 33. } else { 35. };
            c.rect(gx, gy, gw, 26., 13., button, 0);
            for (pos, key, id) in [
                (gx, "chevron-left", "photo-prev"),
                (gx + 24. + label_width, "chevron-right", "photo-next"),
            ] {
                hot(c, pos, gy, 24., 26., id);
                c.icon(key, pos + 4., gy + 5., 16., p.fg);
            }
            c.text(gx + 24., gy, label_width, 26., title, 12., p.fg, false, 0);
            if !art {
                hot(c, gx + gw - 27., gy, 26., 26., "pause");
                c.icon(
                    if self.paused {
                        "player-play"
                    } else {
                        "player-pause"
                    },
                    gx + gw - 21.,
                    gy + 6.,
                    14.,
                    p.fg,
                );
            }
        }
        let Some(view) = v else {
            c.text(anchor, top + 32., 200., h - 55., "—", 52., p.fg, false, -1);
            return;
        };
        let d = view.f;
        let current = d.current;
        let ts = d.local(d.timestamp);
        let (_, month, day, ..) = util::date(ts);
        c.text(
            anchor + city_width + 65.,
            top + 2.,
            162.,
            30.,
            format!("{month}月{day}日 {}", weekday(ts)),
            13.,
            p.fg,
            false,
            -1,
        );
        let short = h < 114.;
        let middle = (top + bottom) * 0.5 + if short { 1. } else { 3. };
        let size = ((bottom - top - 48.) * 0.72).clamp(36., 64.);
        let degrees = num(current.temperature, "°C");
        let degree_width = (1.03 + 0.52 * (degrees.chars().count() as f32 - 2.)) * size;
        c.text(
            anchor - 1.,
            middle - size * 0.64 - 2.,
            degree_width + 38.,
            size * 1.28,
            &degrees,
            size,
            p.fg,
            false,
            -1,
        );
        let symbol = anchor + degree_width + 16.;
        let icon_size = if short { 33. } else { 48. };
        c.icon(
            icon(current.code, current.daylight == 0),
            symbol,
            middle - if short { 16. } else { 21. },
            icon_size,
            sky_color(c, current.code),
        );
        let desc = condition(current.code);
        let tx = symbol + icon_size + 9.;
        let range = if short {
            tx + 15. + desc.chars().count() as f32 * 18.
        } else {
            tx
        };
        c.text(
            tx,
            middle - if short { 15.5 } else { 29. },
            170.,
            31.,
            desc,
            if short { 18. } else { 22. },
            p.fg,
            false,
            -1,
        );
        let high = num(d.days[0].high, "°");
        let low = num(d.days[0].low, "°");
        c.text(
            range,
            middle + if short { -11. } else { 5. },
            212.,
            22.,
            format!("最高 {high}    最低 {low}"),
            14.,
            p.fg,
            false,
            -1,
        );
        let line = bottom - 26.;
        c.text(
            anchor,
            line,
            66.,
            26.,
            format!("体感 {}", num(current.apparent, "°")),
            14.,
            p.fg,
            false,
            -1,
        );
        let shift = if current.apparent <= -10. { 9. } else { 0. };
        for dx in [69., 197.] {
            c.line(
                anchor + dx + shift,
                line + 6.,
                anchor + dx + shift,
                line + 19.,
                p.fg,
                1.,
            );
        }
        c.icon("droplet", anchor + 90. + shift, line + 4., 18., p.fg);
        c.text(
            anchor + 114. + shift,
            line,
            82.,
            26.,
            format!("湿度 {}", num(d.humidity, "%")),
            14.,
            p.fg,
            true,
            -1,
        );
        c.icon("wind", anchor + 218. + shift, line + 4., 18., p.fg);
        c.text(
            anchor + 242. + shift,
            line,
            148.,
            26.,
            wind(current.wind, current.direction, false),
            14.,
            p.fg,
            true,
            -1,
        );
    }
    fn kick(&self, c: &mut Canvas, v: Option<&View<'_>>, x: f32, w: f32, y: f32) {
        let p = c.p;
        let (fill, edge, button) = match c.theme {
            Theme::Koi => (0x7d122752, 0x9aa4d9ff, 0x67284972),
            Theme::Abyss => (0xcf1a2a59, 0xff809ad9, 0x99354e83),
            Theme::Prism => (0x85253969, 0x99dfefff, 0xba213665),
            Theme::Classic => (0x9a122941, 0xff366b95, 0xff173349),
            Theme::Matrix => (0x8d0c2b27, 0xff235047, 0xff143f36),
            Theme::Jade => (0xffd6e5d9, 0xff8cb7a1, 0xfff6f9f2),
            Theme::Gold => (0x3f221d16, 0xffa37a36, 0x242f2821),
        };
        let a = x + 17.;
        let b = w - 34.;
        if c.theme == Theme::Gold {
            c.grad(a, y + 2., b, 63., 15., 0xff353230, 0xff151417);
            for i in 0..20 {
                let yy = y + 7. + i as f32 * 2.8;
                c.line(a + 9., yy, a + b - 9., yy, 0x0afadc9f, 0.45);
            }
        }
        c.rect(a, y + 2., b, 63., 15., fill, edge);
        let main = x + 147.;
        let left = x + 31.;
        c.icon("ball-football", left, y + 12., 16., p.fg);
        c.text(
            left + 22.,
            y + 9.,
            91.,
            21.,
            "踢球 · 90 分钟",
            12.,
            p.fg,
            false,
            -1,
        );
        let game = v.and_then(|v| v.game);
        c.text(
            left,
            y + 27.,
            111.,
            30.,
            grade(game),
            20.,
            grade_ink(c, game),
            false,
            -1,
        );
        let wide = w >= 920.;
        let (title, summary) = v.map(strip).unwrap_or_else(|| {
            (
                if self.worker.is_some() {
                    "正在读取预报"
                } else {
                    "等待有效预报"
                }
                .into(),
                String::new(),
            )
        });
        let (advice, _) = v.map(View::advice).unwrap_or(("查看运动前注意事项", ""));
        let rx = x + w - 98.;
        let hw = advice.chars().count() as f32 * 12. + 48.;
        let divider = rx - hw;
        let text_width = if wide {
            divider - main - 8.
        } else {
            rx - main - 7.
        };
        c.text(
            main,
            y + if wide { 9. } else { 1. },
            text_width,
            23.,
            title,
            15.,
            p.fg,
            true,
            -1,
        );
        c.text(
            main,
            y + if wide { 38. } else { 25. },
            text_width,
            18.,
            summary,
            12.,
            p.muted,
            false,
            -1,
        );
        let hx = if wide { divider + 19. } else { main };
        let hy = if wide { y + 12. } else { y + 42. };
        let tint = match game.map(|m| m.advice) {
            Some(Advice::Normal) => p.good,
            Some(Advice::Cool | Advice::Warm) => {
                if c.theme.studio() {
                    p.accent
                } else {
                    p.warn
                }
            }
            Some(Advice::Missing) | None => p.muted,
            _ => p.bad,
        };
        if wide {
            c.line(divider, y + 12., divider, y + 54., 0x6678fad1, 1.);
        }
        hot(
            c,
            hx - 4.,
            hy - 1.,
            if wide {
                hw - 28.
            } else {
                (hw + 85.).min(text_width)
            },
            if wide { 44. } else { 23. },
            "heart",
        );
        c.icon("heartbeat", hx, hy + 2., 17., tint);
        c.text(
            hx + 22.,
            hy,
            if wide { 82. } else { 72. },
            20.,
            "心血管提示",
            if wide { 14. } else { 12. },
            tint,
            true,
            -1,
        );
        c.icon(
            "chevron-right",
            hx + if wide { 92. } else { 84. },
            hy + 4.,
            13.,
            tint,
        );
        c.text(
            if wide { hx } else { hx + 101. },
            if wide { hy + 23. } else { hy },
            if wide { hw - 23. } else { text_width - 102. },
            20.,
            advice,
            12.,
            p.fg,
            false,
            -1,
        );
        c.rect(
            rx,
            y + 19.,
            67.,
            30.,
            9.,
            button,
            if matches!(c.theme, Theme::Jade | Theme::Gold) {
                edge
            } else {
                0
            },
        );
        hot(c, rx, y + 19., 67., 30., "compare");
        let compare = v.map_or_else(|| "三家对照".into(), |v| format!("{} 家对照", v.r.count()));
        c.text(rx, y + 19., 67., 30., compare, 13., p.accent, false, 0);
    }

    fn hours(&self, c: &mut Canvas, v: Option<&View<'_>>, x: f32, w: f32, y: f32) {
        let p = c.p;
        badge(c, x + 24., y + 16., "clock", "12 小时预报");
        let Some(v) = v else { return };
        let first = v.first;
        let end = first + 11;
        let cross = if first / 24 != end / 24 {
            "次日 "
        } else {
            ""
        };
        let label = format!(
            "{} {:02}:00 – {cross}{:02}:00",
            v.label(first / 24),
            first % 24,
            end % 24
        );
        let width = if cross.is_empty() { 114. } else { 145. };
        let edge = x + w - 45.;
        for (pos, id, key, enabled) in [
            (edge - width - 30., "prev", "chevron-left", first > 0),
            (edge, "next", "chevron-right", end + 1 < v.f.hours.len()),
        ] {
            if enabled {
                hot(c, pos, y + 3., 29., 26., id);
            }
            c.icon(
                key,
                pos + 5.,
                y + 7.,
                18.,
                if enabled { p.fg } else { alpha(p.muted, 110) },
            );
        }
        hot(c, edge - width, y + 3., width, 26., "follow");
        c.text(edge - width, y + 3., width, 26., label, 12., p.fg, false, 0);
        let y = y + 32.;
        let rain_ink = match c.theme {
            Theme::Matrix => 0xff99d4e8,
            Theme::Gold => p.muted,
            Theme::Jade => 0xff176151,
            _ => p.muted,
        };
        for (i, (top, heading)) in [
            (0., "时间"),
            (43., "天气"),
            (77., "气温"),
            (95., "体感"),
            (112., "风力"),
            (130., "降水"),
            (147., "毫米"),
        ]
        .into_iter()
        .enumerate()
        {
            c.text(
                x + 16.,
                y + top,
                46.,
                18.,
                heading,
                12.,
                if i >= 5 { rain_ink } else { p.muted },
                false,
                0,
            );
        }
        let step = (w - 77.) / 12.;
        let left = x + 62.;
        let f = &v.f;
        let hours = &f.hours[first..first + 12];
        for (col, h) in hours.iter().enumerate() {
            let i = first + col;
            let xx = left + step * col as f32;
            let active = v.chosen == Some(i);
            if v.eligible(i) {
                if active || c.hover(xx, y, step, 166.) {
                    c.rect(
                        xx + 1.,
                        y + 1.,
                        step - 2.,
                        164.,
                        9.,
                        if active { alpha(p.accent, 35) } else { p.wash },
                        0,
                    );
                }
                c.hit(xx, y, step, 166., format!("hour:{i}"));
            }
            let center = xx + step / 2.;
            let key = h.code;
            let ink = sky_color(c, key);
            let rain = f.hours.get(i + 1);
            let chance = rain.map_or(f64::NAN, |h| h.chance);
            let mm = rain.map_or(f64::NAN, |h| h.rain);
            let desc = condition(key);
            c.text(
                xx,
                y,
                step,
                20.,
                format!("{:02}:00", i % 24),
                12.,
                if i % 24 == 0 || active {
                    p.accent
                } else {
                    p.fg
                },
                true,
                0,
            );
            c.icon(icon(key, h.daylight == 0), center - 11., y + 21., 22., ink);
            c.text(
                xx,
                y + 43.,
                step,
                16.,
                desc,
                if desc.chars().count() > 3 { 11. } else { 12. },
                if key >= 95 {
                    p.warn
                } else if key >= 51 {
                    ink
                } else {
                    p.muted
                },
                false,
                0,
            );
            c.text(
                xx,
                y + 77.,
                step,
                18.,
                num(h.temperature, "°"),
                13.,
                p.fg,
                true,
                0,
            );
            c.text(
                xx,
                y + 95.,
                step,
                17.,
                num(h.apparent, "°"),
                12.,
                p.muted,
                false,
                0,
            );
            c.text(
                xx,
                y + 112.,
                step,
                18.,
                wind(h.wind, h.direction, true),
                11.,
                if h.wind >= 6. { p.warn } else { p.fg },
                false,
                0,
            );
            c.text(
                xx,
                y + 130.,
                step,
                17.,
                num(chance, "%"),
                12.,
                if chance >= 60. { p.accent } else { rain_ink },
                chance >= 60. || c.theme != Theme::Gold,
                0,
            );
            c.text(
                xx,
                y + 147.,
                step,
                17.,
                decimal(mm, 2),
                11.,
                if mm > 0. { p.fg } else { alpha(p.muted, 180) },
                false,
                0,
            );
        }
        if hours.iter().all(|h| h.temperature.is_finite()) {
            let lo = hours
                .iter()
                .map(|v| v.temperature)
                .fold(f64::INFINITY, f64::min);
            let hi = hours
                .iter()
                .map(|v| v.temperature)
                .fold(f64::NEG_INFINITY, f64::max);
            let mut dots = [(0., 0.); 12];
            for (i, h) in hours.iter().enumerate() {
                dots[i] = (
                    left + step * (i as f32 + 0.5),
                    y + 69. - ((h.temperature - (hi + lo) * 0.5) * 11. / (hi - lo).max(4.)) as f32,
                );
            }
            let (a, b, _) = weather_colors(c.theme);
            // Sample the same horizontal-tangent cubic segments as the WPF line.
            for (i, ab) in dots.windows(2).enumerate() {
                let ((x0, y0), (x1, y1)) = (ab[0], ab[1]);
                let path: [(f32, f32); 9] = std::array::from_fn(|k| {
                    let t = k as f32 / 8.;
                    let s = 1. - t;
                    (
                        x0 + (x1 - x0)
                            * (t * t * t + 3. * t * t * s * 0.55 + 3. * t * s * s * 0.45),
                        y0 + (y1 - y0) * (3. - 2. * t) * t * t,
                    )
                });
                let col = blend(a, b, (i as f32 + 0.5) / 11.);
                c.chart(&path, 0., alpha(col, 36), 6.);
                c.chart(&path, 0., col, 1.65);
            }
            let dot = match c.theme {
                Theme::Jade => a,
                Theme::Classic => p.accent,
                _ => b,
            };
            for (xx, yy) in dots {
                c.circle(xx, yy, 2.65, dot, alpha(dot, 200));
            }
        }
    }
    fn week_strip(&self, c: &mut Canvas, v: Option<&View<'_>>, x: f32, w: f32, y: f32, end: f32) {
        let p = c.p;
        let left = x + 62.;
        let height = end - y;
        let row = (height - 6.) / 3.;
        let y = y + 3.;
        c.line(x + 18., y - 3., x + w - 18., y - 3., p.line, 0.8);
        let cached = v.is_some_and(|v| v.f.days.len() == 5);
        for (n, heading) in [
            if cached {
                "五天缓存"
            } else {
                "未来七天"
            },
            "气温 降水",
            "踢球",
        ]
        .iter()
        .enumerate()
        {
            c.text(
                x + 7.,
                y + n as f32 * row,
                58.,
                row,
                heading,
                12.,
                p.muted,
                false,
                0,
            );
        }
        let Some(v) = v else { return };
        let width = (w - 77.) / v.f.days.len() as f32;
        for (i, day) in v.f.days.iter().enumerate() {
            let xx = left + i as f32 * width;
            let selected = i == v.day;
            let hover = c.hover(xx, y, width, height - 6.);
            if selected || hover {
                c.rect(
                    xx + 1.,
                    y - 1.,
                    width - 2.,
                    height - 4.,
                    8.,
                    if hover { alpha(p.accent, 39) } else { p.wash },
                    0,
                );
            }
            c.hit(xx, y, width, height - 6., format!("day:{i}"));
            let center = xx + width * 0.5;
            let desc = condition(day.code);
            let date = v.label(i);
            let font = if desc.chars().count() > 3 { 11. } else { 12. };
            let date_w = if v.ok { 26. } else { 32. };
            let desc_w = desc.chars().count() as f32 * font + 2.;
            let start = center - (date_w + desc_w + 20.) * 0.5;
            c.text(
                start,
                y,
                date_w,
                row,
                date,
                if v.ok { 12. } else { 11. },
                p.fg,
                selected,
                0,
            );
            c.icon(
                icon(day.code, false),
                start + date_w + 2.,
                y + row * 0.5 - 8.,
                16.,
                sky_color(c, day.code),
            );
            c.text(
                start + date_w + 20.,
                y,
                desc_w,
                row,
                desc,
                font,
                p.fg,
                false,
                0,
            );
            let range = format!("{}~{}", num(day.low, ""), num(day.high, "°"));
            c.text(
                center - 45.,
                y + row,
                53.,
                row,
                range,
                12.,
                p.muted,
                false,
                0,
            );
            c.text(
                center + 8.,
                y + row,
                37.,
                row,
                num(day.chance, "%"),
                12.,
                p.accent,
                false,
                0,
            );
            let game = v.best[i];
            c.text(
                xx,
                y + 2. * row,
                width,
                row,
                slot_label(game),
                12.,
                grade_ink(c, game),
                true,
                0,
            );
        }
    }
    fn days(&self, c: &mut Canvas, v: Option<&View<'_>>, x: f32, w: f32, y: f32, end: f32) {
        let p = c.p;
        let cached = v.is_some_and(|v| v.f.days.len() == 5);
        badge(
            c,
            x + 26.,
            y + 13.,
            "calendar",
            if cached {
                "五天缓存"
            } else {
                "未来七天"
            },
        );
        c.text(
            x + w - 222.,
            y,
            86.,
            26.,
            "降水概率",
            12.,
            p.muted,
            false,
            0,
        );
        c.text(
            x + w - 136.,
            y,
            118.,
            26.,
            "踢球时段",
            12.,
            p.muted,
            false,
            0,
        );
        let Some(v) = v else { return };
        let f = v.f;
        let y = y + 26.;
        let height = (end - y) / f.days.len() as f32;
        let lo = f.days.iter().map(|d| d.low).fold(f64::INFINITY, f64::min) - 1.;
        let hi = f
            .days
            .iter()
            .map(|d| d.high)
            .fold(f64::NEG_INFINITY, f64::max)
            + 1.;
        let (a, b, base) = weather_colors(c.theme);
        let left = x + 21.;
        let track = (w - 532.).max(100.);
        let right = x + w - 21.;
        for (i, d) in f.days.iter().enumerate() {
            let top = y + i as f32 * height;
            let center = top + height / 2.;
            let selected = i == v.day;
            let hover = c.hover(x + 20., top, w - 40., height);
            if selected || hover {
                c.rect(
                    x + 20.,
                    top + 1.,
                    w - 40.,
                    height - 2.,
                    8.,
                    if hover { alpha(p.accent, 39) } else { p.wash },
                    0,
                );
            }
            c.hit(x + 20., top, w - 40., height, format!("day:{i}"));
            c.text(left, top, 65., height, v.label(i), 13., p.fg, selected, 0);
            c.icon(
                icon(d.code, false),
                left + 73.,
                center - 9.5,
                19.,
                sky_color(c, d.code),
            );
            c.text(
                left + 100.,
                top,
                71.,
                height,
                condition(d.code),
                13.,
                p.fg,
                false,
                0,
            );
            c.text(
                left + 171.,
                top,
                45.,
                height,
                num(d.low, "°"),
                13.,
                p.fg,
                false,
                0,
            );
            let origin = left + 228.5;
            let from = origin + track * ((d.low - lo) / (hi - lo)) as f32;
            let to = origin + track * ((d.high - lo) / (hi - lo)) as f32;
            c.rect(origin, center - 2.5, track, 5., 2.5, base, 0);
            if to > from {
                c.hgrad(from, center - 2.5, to - from, 5., 2.5, a, b);
            }
            c.text(
                right - 249.,
                top,
                45.,
                height,
                num(d.high, "°"),
                13.,
                p.fg,
                false,
                0,
            );
            c.text(
                right - 204.,
                top,
                86.,
                height,
                num(d.chance, "%"),
                13.,
                if c.theme == Theme::Gold {
                    p.fg
                } else {
                    p.accent
                },
                false,
                0,
            );
            let m = v.best[i];
            c.text(
                right - 118.,
                top,
                118.,
                height,
                slot_label(m),
                12.,
                grade_ink(c, m),
                true,
                0,
            );
        }
    }
    fn footer(&self, c: &mut Canvas, v: Option<&View<'_>>, x: f32, w: f32, y: f32) {
        let mut status = self.status.clone();
        let mut tint = c.p.muted;
        if self.worker.is_none() {
            if let Some(v) = v {
                if !status.is_empty() {
                    status.push_str("  ·  ");
                }
                if v.ok {
                    status.push_str(&format!(
                        "{}  ·  当地 {}  ·  降水为随后一小时  ·  点日期看推荐，点整点查开球",
                        LABELS[v.r.primary],
                        clock(v.f.local(v.now))
                    ));
                } else {
                    tint = c.p.warn;
                    status.push_str("预报已过期或离线，暂停踢球建议");
                }
            } else {
                tint = c.p.warn;
            }
        }
        c.text(x + 18., y, w - 132., 24., status, 12., tint, false, -1);
        hot(c, x + w - 100., y, 88., 24., "source");
        c.text(
            x + w - 100.,
            y,
            88.,
            24.,
            "Open-Meteo ↗",
            11.,
            c.p.muted,
            false,
            0,
        );
    }
}
