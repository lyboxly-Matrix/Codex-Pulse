use super::*;
fn tint(v: u32, a: u32) -> u32 {
    (a << 24) | (v & 0xffffff)
}
// A single warm highlight for the pond's primary action. Status grades
// retain their own good/warn/bad colors.
const POND_GOLD: u32 = 0xfff7db9e;
fn level(c: &Canvas, n: i32) -> u32 {
    match n {
        1 => c.p.bad,
        2 | 3 => c.p.warn,
        4 | 5 => c.p.accent,
        _ => c.p.muted,
    }
}
fn link(c: &mut Canvas, x: f32, y: f32, w: f32, text: &str, id: &str) {
    let p = c.p;
    let over = c.hover(x, y, w, 26.);
    if over {
        c.rect(x, y, w, 26., 7., p.wash, 0);
    }
    c.text(
        x,
        y,
        w,
        26.,
        text,
        12.,
        if over { p.accent } else { p.fg },
        false,
        0,
    );
    c.hit(x, y, w, 26., id);
}
fn wave(c: &mut Canvas, x: f32, y: f32, w: f32, amp: f32) {
    let color = match c.theme {
        Theme::Classic => 0xff7bdeff,
        Theme::Gold => 0xfff4c474,
        Theme::Jade => 0xff118674,
        Theme::Koi => c.p.accent,
        _ => 0xff49ffe9,
    };
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    let phase = if util::sample() {
        1.
    } else {
        (elapsed * 1.18 % std::f64::consts::TAU) as f32
    };
    let mut points = [(0., 0.); 43];
    for strand in -3..=3 {
        let height = (phase + strand as f32 * 0.24).sin() * 3. * amp;
        for (k, point) in points.iter_mut().enumerate() {
            let t = k as f32 / 42.;
            *point = (x + t * w, y + 6. * t * (1. - t) * (1. - 2. * t) * height);
        }
        if strand == 0 {
            c.chart(&points, 0., tint(color, 35), 4.);
        }
        c.chart(&points, 0., tint(color, 120), 0.9);
    }
}

// The span parameter is integral at the eight nodes. Every strand converges
// there, and a failing hop interrupts only the sections touching that node.
fn lift(t: f32, f: f32, phase: f32, classic: bool) -> f32 {
    let q = t * std::f32::consts::PI;
    let height = if classic { 27. } else { 19. };
    height
        * q.sin()
        * (0.60 * (t * 2.03 + phase * 0.88 + f * 2.1).sin()
            + 0.66 * f * (q * 0.85 - phase * 0.72).cos()
            + 0.32 * (q * 1.56 - phase * 0.81 + f * 1.8).sin())
}
fn haze(c: &mut Canvas, x: f32, y: f32, r: f32, col: u32) {
    for (factor, alpha) in [
        (1., 9),
        (0.88, 13),
        (0.76, 20),
        (0.64, 29),
        (0.51, 46),
        (0.32, 70),
    ] {
        c.circle(x, y, r * factor, tint(col, alpha), 0);
    }
}
fn ribbons(c: &mut Canvas, w: f32, y: f32, lamps: [u32; 8]) -> f32 {
    let classic = c.theme == Theme::Classic;
    let phase = if util::sample() {
        0.
    } else {
        let elapsed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        (elapsed * 0.67 % (std::f64::consts::TAU * 100.)) as f32
    };
    let (mist, cols) = match c.theme {
        Theme::Koi => (
            c.p.accent,
            [0xff71cec6, 0xff80e4cf, 0xffb5eddd, 0xff80e4cf, 0xff71cec6],
        ),
        Theme::Gold => (
            0xffce984a,
            [0xffeeb057, 0xfff9ce88, 0xffffeac0, 0xfff5c376, 0xfff9ce7b],
        ),
        Theme::Jade => (
            0xff217f66,
            [0xff13604f, 0xff14745d, 0xff0e493d, 0xff0b614b, 0xff105e51],
        ),
        Theme::Classic => (
            0xff36a7db,
            [0xff78dbff, 0xff11ecff, 0xff359fff, 0xff778bff, 0xff81bbff],
        ),
        _ => (
            0xff23efa0,
            [0xff00eaff, 0xff50ffbf, 0xffc4ff69, 0xff52ff94, 0xff00ffe0],
        ),
    };
    let alpha = if classic {
        20
    } else if c.theme == Theme::Gold {
        30
    } else {
        57
    };
    let edge = if classic { 14. } else { 0. };
    c.grad(
        edge,
        y - 50.,
        w - 2. * edge,
        51.,
        0.,
        tint(mist, 0),
        tint(mist, alpha),
    );
    c.grad(
        edge,
        y + 1.,
        w - 2. * edge,
        40.,
        0.,
        tint(mist, alpha),
        tint(mist, 0),
    );
    let step = (w - 28.) / 8.;
    let x = 14. + step / 2.;
    c.clip(edge, y - 40., w - 2. * edge, 80.);
    let mut pts = [(0., 0.); 145];
    let mut links = [true; 9];
    for i in 0usize..9 {
        let a = lamps[i.saturating_sub(1)];
        let b = lamps[i.min(7)];
        links[i] = a == c.p.good && b == c.p.good;
        if !links[i] {
            let color = if a == c.p.bad || b == c.p.bad {
                c.p.bad
            } else {
                c.p.muted
            };
            let left = x + (i as f32 - 1.) * step;
            c.line(left, y, left + step, y, tint(color, 130), 1.2);
        }
    }
    for k in -8i32..=8 {
        if !classic && k % 2 != 0 && k % 3 != 0 {
            continue;
        }
        let f = k as f32 / 8.;
        for (j, point) in pts.iter_mut().enumerate() {
            let t = j as f32 / 16. - 1.;
            *point = (x + step * t, y + lift(t, f, phase, classic));
        }
        let mut i = 0;
        while i < 9 {
            if !links[i] {
                i += 1;
                continue;
            }
            let first = i;
            let color = cols[i / 2];
            i += 1;
            while i < 9 && i / 2 == first / 2 && links[i] {
                i += 1;
            }
            let line = &pts[first * 16..=i * 16];
            if k % 8 == 0 && !classic {
                c.chart(line, 0., tint(color, 23), 6.);
            }
            c.chart(
                line,
                0.,
                tint(
                    color,
                    if k == 0 {
                        210
                    } else if classic {
                        72
                    } else {
                        114
                    },
                ),
                if k == 0 { 1.35 } else { 0.77 },
            );
        }
    }
    for i in 0..7 {
        if !links[i + 1] {
            continue;
        }
        let t = i as f32 + (phase * 0.51 + i as f32 * 0.327).fract();
        let (a, b) = (
            x + t * step,
            if classic {
                y
            } else {
                y + lift(t, 0., phase, false)
            },
        );
        haze(c, a, b, 9., cols[(i + 1) / 2]);
        c.circle(a, b, 1.55, c.p.fg, 0);
    }
    c.unclip();
    phase
}
fn rain(c: &mut Canvas, w: f32) {
    // Group the rain into horizontal runs to avoid a draw call per glyph.
    let rows=[
        "  ケ   7      マ     ラ        イ   ソ   セ     ツ    6   ケ      ネ     マ       ム         ホ      ャ",
        "  ヨ   9      シ     7        フ   0   ミ     ク    ャ   カ      エ     チ       ス         カ      9",
        "  マ   1      ハ     タ        レ   メ   マ     8    タ   ヨ      ト     4       ム         メ      ラ",
        "  ム   ユ      ツ     ナ        ハ   カ   7     ト    エ   タ      ソ     ワ       キ         ヨ      ソ",
    ];
    for j in 0..15 {
        let row = rows[j % 4];
        c.text(
            0.,
            j as f32 * 11.7 - 1.,
            w,
            12.,
            row,
            10.,
            tint(0xff40f586, if j % 5 == 0 { 44 } else { 22 }),
            false,
            -1,
        );
    }
}
fn curve(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, v: &[&Hit], max: f64, col: u32) {
    if v.is_empty() {
        return;
    }
    let sx = w / (v.len().saturating_sub(1).max(1)) as f32;
    let pts: Vec<_> = v
        .iter()
        .enumerate()
        .map(|(i, e)| (x + sx * i as f32, y + h - h * (e.ev.duration / max) as f32))
        .collect();
    let mut line = Vec::new();
    for i in 0..pts.len() - 1 {
        let (a, b, d, e) = (
            pts[i.saturating_sub(1)].1,
            pts[i].1,
            pts[i + 1].1,
            pts[(i + 2).min(pts.len() - 1)].1,
        );
        for j in 0..6 {
            let t = j as f32 / 6.;
            let v = b + 0.5
                * t
                * ((d - a) + t * ((2. * a - 5. * b + 4. * d - e) + t * (-a + 3. * b - 3. * d + e)));
            line.push((pts[i].0 + t * sx, v.clamp(y, y + h)));
        }
    }
    let last = *pts.last().unwrap();
    line.push(last);
    c.chart(&line, y + h, col, if h > 60. { 2.6 } else { 1.6 });
    c.circle(last.0, last.1, 2.5, c.p.fg, 0);
    if c.hover_x(x, y, w, h) {
        let cursor = (((c.mx - x) / sx).round() as usize).min(v.len() - 1);
        let (cx, cy) = pts[cursor];
        c.line(cx, y, cx, y + h, c.p.line, 1.);
        c.circle(cx, cy, 3., c.p.panel, c.p.accent);
        let tx = (cx - 65.).clamp(x, (x + w - 130.).max(x));
        c.rect(tx, y - 18., 130., 20., 5., c.p.panel, c.p.line);
        c.text(
            tx,
            y - 18.,
            130.,
            20.,
            format!(
                "{} · {}",
                time(v[cursor].time / T),
                ms(v[cursor].ev.duration)
            ),
            11.,
            c.p.fg,
            false,
            0,
        );
    }
}
impl Page {
    pub fn mini(&self, c: &mut Canvas, w: f32, h: f32) {
        let p = c.p;
        c.text(
            13.,
            55.,
            54.,
            21.,
            LABELS[self.grade.score as usize],
            14.,
            level(c, self.grade.score),
            true,
            -1,
        );
        c.text(
            if self.grade.score == 0 { 65. } else { 49. },
            55.,
            w - 161.,
            21.,
            self.activity(),
            14.,
            p.fg,
            true,
            -1,
        );
        c.text(
            13.,
            76.,
            w - 110.,
            17.,
            format!(
                "稳定性 {}  ·  {}",
                LABELS[self.grade.stability as usize],
                self.basis()
            ),
            11.,
            p.muted,
            false,
            -1,
        );
        wave(c, w - 86., 74., 73., 5.);
        c.hit(0., 44., w, h - 44., "restore");
    }
    fn lamp(&self, c: &Canvas, i: usize) -> u32 {
        let p = c.p;
        if i == 1 && self.machine.offline || i == self.check.failed() && i > 0 {
            return p.bad;
        }
        if i == 0 && self.machine.count == 0 || self.checked == 0 {
            return p.muted;
        }
        if i >= 6 {
            let v = self.value(i);
            if v.starts_with("HTTP") || ["正在重连", "回退 HTTP", "连接失败"].contains(&v.as_str())
            {
                return p.bad;
            }
            if !["通信正常", "有输出"].contains(&v.as_str()) {
                return p.muted;
            }
        }
        if matches!(i, 2..=5) && ["未测", "未观测"].contains(&self.value(i).as_str()) {
            return p.muted;
        }
        p.good
    }
    fn optimize(&self, c: &mut Canvas, x: f32, y: f32, w: f32, h: f32) {
        let p = c.p;
        let text = if self.busy == 2 {
            "取消优化"
        } else {
            "一键优化"
        };
        let color = match c.theme {
            Theme::Matrix | Theme::Gold | Theme::Classic => p.bg,
            Theme::Jade => 0xffffffff,
            Theme::Koi => POND_GOLD,
            _ => p.fg,
        };
        let r = if c.theme == Theme::Classic {
            5.
        } else if c.theme == Theme::Prism {
            11.
        } else {
            h / 2.
        };
        match c.theme {
            Theme::Koi => {
                c.rect(x, y + 2., w, h, r, 0x50051b1b, 0);
                c.grad(x, y, w, h, r, 0xff254947, 0xff102f32);
                c.grad(x + 1., y + 1., w - 2., h - 2., r - 1., 0x1af9e6b8, 0x00f9e6b8);
                c.rect(x, y, w, h, r, 0, tint(POND_GOLD, 205));
            }
            Theme::Abyss => {
                c.hgrad(
                    x - 4.,
                    y - 4.,
                    w + 8.,
                    h + 8.,
                    r + 4.,
                    0x784a85ca,
                    0x59374778,
                );
                c.hgrad(x, y, w, h, r, 0xff4cbcff, 0xffffacaa);
                c.hgrad(
                    x + 1.6,
                    y + 1.6,
                    w - 3.2,
                    h - 3.2,
                    r - 1.,
                    0xff20306b,
                    0xff35255f,
                );
                c.grad(
                    x + 2.,
                    y + 2.,
                    w - 4.,
                    h - 4.,
                    r - 2.,
                    0x225a98e0,
                    0x00000000,
                );
            }
            Theme::Gold => {
                c.rect(x, y + 3., w, h, r, 0x8a000000, 0);
                c.hgrad(x, y, w, h, r, 0xffb98541, 0xfff8d794);
                c.grad(x, y, w, h, r, 0x2f3a1c04, 0x4dffebc6);
                c.rounded_clip(x, y, w, h, r);
                for (d, width, alpha) in
                    [(26., 32., 66), (23., 18., 79), (21., 8., 94), (86., 8., 49)]
                {
                    c.line(
                        x + d - 25.,
                        y + h + 6.,
                        x + d + 25.,
                        y - 6.,
                        tint(0xffffffe4, alpha),
                        width,
                    );
                }
                for j in 1..17 {
                    let b = y + j as f32 * 2.;
                    c.line(x, b, x + w, b, 0x10946723, 1.);
                }
                c.unclip();
                c.rect(x, y, w, h, r, 0, 0xbbfff0c9);
            }
            Theme::Prism => c.rect(x, y, w, h, r, 0x636e49bc, p.accent),
            Theme::Matrix => {
                for d in [2., 5., 8.] {
                    c.rect(x - d, y - d, w + 2. * d, h + 2. * d, r + d, 0x0a6affa7, 0);
                }
                c.hgrad(x, y, w, h, r, 0xffa5ffc3, 0xff36d7b2);
                c.rect(x, y, w, h, r, 0, 0x8effffff);
            }
            _ => c.rect(x, y, w, h, r, p.accent, p.line),
        }
        if c.hover(x, y, w, h) {
            let edge = if c.theme == Theme::Koi { POND_GOLD } else { p.accent };
            c.rect(x, y, w, h, r, 0x19ffffff, edge);
        }
        c.icon("bolt", x + w / 2. - 38., y + h / 2. - 8., 16., color);
        c.text(x + w / 2. - 20., y, 62., h, text, 13., color, true, -1);
        c.hit(x, y, w, h, "optimize");
    }
    fn deep(&self, c: &mut Canvas, x: f32, y: f32, w: f32, h: f32) {
        let p = c.p;
        let r = if c.theme == Theme::Classic {
            5.
        } else {
            h / 2.
        };
        let col = if c.theme.studio() { p.fg } else { p.accent };
        if c.theme == Theme::Gold {
            c.rect(x, y + 3., w, h, r, 0x8a000000, 0);
            c.grad(x, y, w, h, r, 0xff3c3834, 0xff100c09);
        }
        let hot = c.hover(x, y, w, h);
        c.rect(
            x,
            y,
            w,
            h,
            r,
            if hot { tint(p.accent, 60) } else { p.wash },
            tint(col, 98),
        );
        if c.theme.studio() {
            c.icon("radar", x + 13., y + h / 2. - 8., 16., col);
        } else {
            let a = x + 20.;
            let b = y + h * 0.5;
            c.rect(a - 5.5, b - 5.5, 11., 11., 0., 0, col);
            c.chart(
                &[
                    (a - 5., b + 2.),
                    (a - 3., b + 2.),
                    (a - 1., b - 3.),
                    (a + 1., b + 3.),
                    (a + 3., b),
                    (a + 5., b),
                ],
                0.,
                col,
                1.,
            );
        }
        c.text(
            x + 30.,
            y,
            w - 33.,
            h,
            if self.busy == 1 {
                "检测中…"
            } else {
                "深度检测"
            },
            13.,
            col,
            false,
            0,
        );
        c.hit(x, y, w, h, "test");
    }
    fn studio(&self, c: &mut Canvas, w: f32, prism: bool) {
        let p = c.p;
        let pond = c.theme == Theme::Koi;
        let meta = self.rows().next_back().map_or(String::new(), |e| {
            format!(
                "#{}   {}",
                self.data.names[e.id as usize],
                age(self.now - e.time / T)
            )
        });
        let first = self
            .values(5)
            .last()
            .map(|e| (ms(e.ev.duration), age(self.now - e.time / T)))
            .unwrap_or(("—".into(), "暂无记录".into()));
        let n = self.day.w.total;
        let cards = [
            (
                "网络质量",
                LABELS[self.grade.score as usize].to_string(),
                self.basis(),
                "wifi",
                0xff7ac8ff,
                "tab:1",
            ),
            (
                "会话稳定性",
                LABELS[self.grade.stability as usize].to_string(),
                self.activity(),
                "shield-check",
                0xffffac8b,
                "tab:2",
            ),
            (
                "首个输出",
                first.0,
                first.1,
                "activity",
                0xff90edff,
                "tab:4",
            ),
            (
                "24 小时重连",
                format!("{} 轮", n.rounds),
                format!("{} 次尝试", n.attempts),
                "history",
                0xfff490ff,
                "tab:0",
            ),
        ];
        if prism {
            let width = (w - 48.) / 4.;
            for (i, (name, value, desc, icon, _, id)) in cards.iter().enumerate() {
                let x = i as f32 * (width + 16.);
                c.panel(x, 0., width, 120.);
                c.grad(
                    x + 16.,
                    37.,
                    45.,
                    45.,
                    22.5,
                    [0xffbe6cff, 0xff8aafff, 0xff56cde3, 0xffeda8f2][i],
                    [0xff994bc8, 0xff6567f4, 0xff1087ab, 0xff538be8][i],
                );
                c.circle(x + 38.5, 59.5, 22.5, 0, 0x71ffffff);
                c.icon(icon, x + 26., 47., 25., p.fg);
                c.text(
                    x + 74.,
                    22.,
                    width - 80.,
                    20.,
                    format!("{name}  ›"),
                    13.,
                    p.fg,
                    false,
                    -1,
                );
                c.text(x + 74., 44., width - 80., 33., value, 23., p.fg, true, -1);
                c.text(
                    x + 74.,
                    79.,
                    width - 80.,
                    20.,
                    desc,
                    11.,
                    p.muted,
                    false,
                    -1,
                );
                if c.hover(x, 0., width, 120.) {
                    c.rect(x, 0., width, 120., 17., p.wash, p.accent);
                }
                c.hit(x, 0., width, 120., id);
            }
        } else {
            let a = (w * 0.216).clamp(195., 254.);
            c.panel(0., 0., a, 100.);
            c.panel(a + 16., 0., w - a - 16., 100.);
            let (top, base, rim) = if pond {
                (0xd23b8c84, 0xe10c4949, 0x8499e1d1)
            } else {
                (0xff54bdca, 0xff07799f, 0x79bdcdff)
            };
            c.grad(14., 24., 53., 53., 26.5, top, base);
            c.circle(40.5, 50.5, 26.5, 0, rim);
            c.icon("terminal-2", 25., 35., 31., p.fg);
            c.text(
                79.,
                17.,
                a - 84.,
                20.,
                "Codex 会话  ›",
                12.,
                p.muted,
                false,
                -1,
            );
            c.text(
                79.,
                37.,
                a - 84.,
                25.,
                self.activity(),
                if a < 220. { 15. } else { 18. },
                p.fg,
                true,
                -1,
            );
            c.text(79., 65., a - 85., 17., meta, 11., p.fg, false, -1);
            c.hit(0., 0., a, 100., "tab:2");
            let opt = (w * 0.14).clamp(108., 166.);
            let width = (w - a - opt - 96.) / 3.;
            for (i, &idx) in [0, 1, 3].iter().enumerate() {
                let (name, value, _, icon, color, id) = &cards[idx];
                let x = a + 31. + i as f32 * (width + 13.);
                let hot = c.hover(x, 14., width, 72.);
                let ink = if pond {
                    c.grad(x, 14., width, 72., 16., 0x94235758, 0x990d353a);
                    c.rect(x, 14., width, 72., 16., 0, if hot { p.accent } else { p.line });
                    c.rect(x + 14., 31., 38., 38., 10., tint(p.bg, 140), p.line);
                    p.accent
                } else {
                    c.rect(x, 14., width, 72., 16., 0xff25396d, if hot { p.accent } else { 0x30494e78 });
                    c.rect(x + 14., 31., 38., 38., 10., 0xff192b5f, 0);
                    *color
                };
                c.icon(icon, x + 22., 39., 22., ink);
                c.text(
                    x + 65.,
                    27.,
                    width - 68.,
                    19.,
                    format!("{name}  ›"),
                    12.,
                    p.muted,
                    false,
                    -1,
                );
                c.text(x + 65., 47., width - 68., 25., value, 18., p.fg, true, -1);
                c.hit(x, 14., width, 72., id);
            }
            self.optimize(c, w - opt - 22., 23., opt, 54.);
        }
    }
    fn ring(&self, c: &mut Canvas, x: f32, n: i32, icon: &str) {
        let color = level(c, n);
        let p = c.p;
        if c.theme == Theme::Gold {
            c.circle(x, 40., 22., 0xff201b14, 0xff734f29);
            c.arc(x, 40., 18., 141., 264., 0xffc38c42, 0.8);
            c.arc(x, 40., 19., 150., 110., 0xfffff3dc, 1.2);
        }
        for i in 0..5 {
            let angle = 125. + i as f32 * 60.;
            c.arc(
                x,
                40.,
                21.,
                angle,
                50.,
                if i < n { color } else { p.line },
                2.7,
            );
        }
        if n > 0 {
            let t = (115. + n as f32 * 60.).to_radians();
            let (a, b) = (x + 21. * t.cos(), 40. + 21. * t.sin());
            haze(c, a, b, 6., color);
            c.circle(a, b, 1.6, p.fg, 0);
        }
        c.circle(x, 40., 16., p.wash, p.line);
        if icon == "" {
            for i in 0..5 {
                let h = 3. + i as f32 * 2.7;
                c.rect(
                    x - 12. + 5. * i as f32,
                    47. - h,
                    2.6,
                    h,
                    1.3,
                    if i < n { color } else { p.line },
                    0,
                );
            }
        } else {
            c.icon(icon, x - 12., 28., 24., color);
        }
    }
    fn compact(&self, c: &mut Canvas, w: f32) {
        if c.theme == Theme::Matrix {
            rain(c, w);
        }
        let p = c.p;
        let g = &self.grade;
        let classic = c.theme == Theme::Classic;
        let meta = self.rows().next_back().map_or(String::new(), |e| {
            format!(
                "#{}  {}",
                self.data.names[e.id as usize],
                age(self.now - e.time / T)
            )
        });
        if classic {
            c.rect(22., 24., 106., 25., 5., p.wash, p.line);
            for i in 0..5 {
                let h = 3. + 3. * i as f32;
                c.rect(32. + i as f32 * 5., 44. - h, 2.6, h, 0., p.accent, 0);
            }
            c.text(
                51.,
                24.,
                76.,
                25.,
                format!("网络 {}", LABELS[g.score as usize]),
                13.,
                level(c, g.score),
                true,
                0,
            );
            c.text(
                138.,
                21.,
                w - 470.,
                29.,
                self.activity(),
                17.,
                p.fg,
                true,
                -1,
            );
            c.text(
                22.,
                54.,
                w - 280.,
                21.,
                format!("{}   ·   {meta}", self.basis()),
                12.,
                p.muted,
                false,
                -1,
            );
            c.text(
                w - 339.,
                25.,
                96.,
                24.,
                format!("稳定性  {}", LABELS[g.stability as usize]),
                13.,
                level(c, g.stability),
                true,
                1,
            );
        } else {
            for (i, (title, n, info)) in [
                ("网络质量", g.score, self.basis()),
                (
                    "会话稳定性",
                    g.stability,
                    format!("2 分钟内异常 {} 次", g.issues),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let x = 23. + i as f32 * 141.;
                self.ring(c, x + 22., n, if i == 0 { "" } else { "shield-check" });
                c.text(x + 55., 16., 90., 20., title, 12., p.muted, false, -1);
                c.text(
                    x + 55.,
                    37.,
                    86.,
                    25.,
                    LABELS[n as usize],
                    19.,
                    level(c, n),
                    true,
                    -1,
                );
                c.text(x, 69., 141., 19., info, 11.5, p.muted, false, -1);
                c.hit(x, 12., 135., 80., if i == 0 { "tab:1" } else { "tab:2" });
            }
            let start = if w >= 700. { 327. } else { 305. };
            c.line(start - 14., 20., start - 14., 84., p.line, 1.);
            c.circle(start + 3., 27., 3., p.good, 0);
            c.text(
                start + 13.,
                16.,
                96.,
                21.,
                "Codex 会话",
                12.,
                p.muted,
                false,
                -1,
            );
            c.text(
                start,
                36.,
                w - start - 231.,
                26.,
                self.activity(),
                if w >= 700. { 18. } else { 14. },
                p.fg,
                true,
                -1,
            );
            c.text(
                start,
                69.,
                w - start - 220.,
                20.,
                meta,
                11.,
                p.muted,
                false,
                -1,
            );
        }
        self.deep(c, w - 232., 32., 101., 35.);
        self.optimize(c, w - 121., 32., 101., 35.);
        let y = if classic { 127. } else { 131. };
        let lamps = std::array::from_fn(|i| self.lamp(c, i));
        let phase = ribbons(c, w, y, lamps);
        let focus = self.selected.unwrap_or_else(|| {
            if self.check.error != 0 {
                self.check.failed()
            } else {
                7
            }
        });
        let sw = (w - 28.) / 8.;
        for i in 0..8 {
            let cx = 14. + sw * (i as f32 + 0.5);
            let active = i == focus;
            let hover = c.hover(cx - sw / 2., 101., sw, 110.);
            let col = if active { p.accent } else { p.fg };
            if active || hover {
                c.rect(
                    cx - sw / 2. + 3.,
                    if classic { 85. } else { 101. },
                    sw - 6.,
                    if classic { 136. } else { 110. },
                    if classic { 4. } else { 16. },
                    p.wash,
                    p.line,
                );
            }
            let lamp = lamps[i];
            haze(
                c,
                cx,
                y,
                if active {
                    42.
                } else if classic {
                    21.
                } else {
                    34.
                },
                lamp,
            );
            if classic {
                c.line(cx, y - 36., cx, y + 36., tint(p.accent, 32), 0.8);
                c.circle(cx, y, 7., p.bg, p.accent);
                c.circle(cx, y, 2.7, p.accent, 0);
                if active {
                    c.circle(cx, y, 13., 0, p.accent);
                }
            } else {
                if active {
                    c.circle(cx, y, 26., 0, tint(lamp, 110));
                    let theta = phase * 0.91;
                    let a = cx + 26. * theta.cos();
                    let b = y + 26. * theta.sin();
                    haze(c, a, b, 9., lamp);
                    c.circle(a, b, 1.8, p.fg, 0);
                    c.rect(cx - 10., 211., 20., 2., 1., p.accent, 0);
                }
                let gold = c.theme == Theme::Gold;
                let (top, bottom) = match c.theme {
                    Theme::Gold => (0xff38312b, 0xff100c0a),
                    Theme::Jade => (0xffbdcfc4, 0xfffffff8),
                    _ => (0xff154339, 0xff03130f),
                };
                c.grad(cx - 20., y - 20., 40., 40., 20., top, bottom);
                c.circle(cx, y, 20., 0, tint(lamp, 130));
                if gold {
                    c.arc(cx, y, 21., 135., 100., 0xff9a6124, 3.);
                    c.arc(cx, y, 21., 145., 73., 0xffffd28c, 1.3);
                    c.arc(cx, y, 21., 38., 86., 0xff271c12, 3.);
                    c.arc(cx, y, 18.5, 147., 221., 0xffffcd78, 0.7);
                    c.arc(cx, y, 17.5, 180., 59., 0xfffff3d8, 0.9);
                } else {
                    c.arc(cx, y, 19., 213., 70., tint(p.fg, 70), 1.2);
                }
                let ink = if gold { 0xffffefcc } else { p.fg };
                if i == 0 {
                    c.chart(
                        &[(cx - 8., y - 7.), (cx - 2., y), (cx - 8., y + 7.)],
                        0.,
                        ink,
                        1.6,
                    );
                    c.line(cx, y + 7., cx + 8., y + 7., ink, 1.6);
                } else if i == 4 {
                    for d in [-1., 1.] {
                        c.chart(
                            &[
                                (cx + d * 4., y - 8.),
                                (cx + d * 8., y - 8.),
                                (cx + d * 8., y + 8.),
                                (cx + d * 4., y + 8.),
                            ],
                            0.,
                            ink,
                            1.5,
                        );
                    }
                    c.line(cx - 4., y, cx + 4., y, ink, 1.4);
                    c.chart(&[(cx, y - 4.), (cx + 4., y), (cx, y + 4.)], 0., ink, 1.4);
                } else {
                    c.icon(
                        [
                            "terminal-2",
                            "wifi",
                            "world",
                            "switch-horizontal",
                            "route",
                            "lock",
                            "link",
                            "activity",
                        ][i],
                        cx - 11.,
                        y - 11.,
                        22.,
                        ink,
                    );
                }
            }
            let top = if classic { 174. } else { 160. };
            c.text(
                cx - sw / 2.,
                top,
                sw,
                19.,
                NODES[i],
                12.,
                if active { col } else { p.muted },
                active,
                0,
            );
            c.text(
                cx - sw / 2.,
                top + 20.,
                sw,
                20.,
                self.value(i),
                12.5,
                if self.lamp(c, i) == p.bad {
                    p.bad
                } else {
                    p.accent
                },
                false,
                0,
            );
            c.hit(cx - sw / 2., 101., sw, 111., format!("node:{i}"));
        }
        if !classic {
            for (x, b, title) in [
                (14., 2., "本机环境"),
                (14. + sw * 2., 4., "独立探测"),
                (14. + sw * 6., 2., "会话日志"),
            ] {
                let mid = x + sw * b / 2.;
                c.line(x + 11., 227., mid - 34., 227., p.line, 1.);
                c.line(mid + 34., 227., x + sw * b - 11., 227., p.line, 1.);
                c.text(mid - 33., 217., 66., 20., title, 11., p.muted, false, 0);
            }
        }
        let y = if classic { 231. } else { 243. };
        if classic {
            c.line(0., y, w, y, p.line, 1.);
            c.line(0., y + 95., w, y + 95., p.line, 1.);
        } else {
            if c.theme == Theme::Jade {
                c.rect(14., y, w - 28., 96., 17., 0x24188160, 0x65188160);
            } else {
                c.panel(14., y, w - 28., 96.);
                if c.theme == Theme::Gold {
                    c.rect(14., y, w - 28., 96., 17., 0, 0x8cffc967);
                    for j in 0..29 {
                        let dy = y + 6. + j as f32 * 3.;
                        c.line(25., dy, w - 25., dy, 0x07fff9dd, 0.7);
                    }
                }
            }
        }
        let left = if classic { 22. } else { 32. };
        let dx = if classic {
            (w * 0.215).min(165.)
        } else {
            (w * 0.17).min(130.)
        };
        let output = self.values(5);
        let ws = self.values(4);
        for (i, list) in [&ws, &output].into_iter().enumerate() {
            let x = left + i as f32 * dx;
            c.text(
                x,
                y + if classic { 21. } else { 12. },
                dx - 8.,
                20.,
                if i == 0 {
                    "最近握手"
                } else {
                    "首个输出间隔"
                },
                12.,
                p.muted,
                false,
                -1,
            );
            let v = list.last().map_or("—".into(), |e| ms(e.ev.duration));
            c.text(
                x,
                y + 33.,
                dx - 9.,
                32.,
                v,
                if classic { 21. } else { 23. },
                if i == 0 { p.fg } else { p.accent },
                false,
                -1,
            );
            if !classic {
                c.text(
                    x,
                    y + 65.,
                    dx - 12.,
                    17.,
                    list.last().map_or("—".into(), |e| time(e.time / T)),
                    11.,
                    p.muted,
                    false,
                    -1,
                );
                c.line(x + dx - 16., y + 18., x + dx - 16., y + 78., p.line, 1.);
            }
        }
        let x = left + 2. * dx;
        c.text(x, y + 13., 88., 20., "24 h 重连  ›", 12., p.muted, false, 0);
        c.text(
            x,
            y + 34.,
            88.,
            29.,
            format!("{} 轮", self.day.w.total.rounds),
            21.,
            p.fg,
            false,
            0,
        );
        c.text(
            x,
            y + 63.,
            88.,
            20.,
            format!("{} 次尝试", self.day.w.total.attempts),
            11.,
            p.muted,
            false,
            0,
        );
        c.hit(x, y + 9., 88., 79., "tab:0");
        let x = x + 112.;
        let sw = w - x - 32.;
        let stats = network::stats(&output.iter().map(|e| e.ev.duration).collect::<Vec<_>>());
        let peak = output.iter().map(|e| e.ev.duration).fold(0., f64::max);
        c.text(
            x,
            y + 9.,
            sw - 72.,
            21.,
            "首个输出间隔 · 含推理",
            12.,
            p.fg,
            false,
            -1,
        );
        c.text(
            x + sw - 80.,
            y + 9.,
            80.,
            21.,
            format!("最近 {} 次", output.len()),
            11.,
            p.muted,
            false,
            1,
        );
        for j in 0..3 {
            c.line(
                x,
                y + 34. + j as f32 * 16.,
                x + sw,
                y + 34. + j as f32 * 16.,
                p.line,
                1.,
            );
        }
        if !output.is_empty() {
            curve(
                c,
                x + 2.,
                y + 35.,
                sw - 5.,
                31.,
                &output,
                peak.max(1.),
                p.accent,
            );
            c.text(
                x,
                y + 68.,
                sw / 2.,
                18.,
                format!("中位 {}", ms(stats.median)),
                11.,
                p.muted,
                false,
                -1,
            );
            c.text(
                x + sw / 2.,
                y + 68.,
                sw / 2.,
                18.,
                format!("峰值 {}", ms(peak)),
                11.,
                p.good,
                false,
                1,
            );
        } else {
            c.text(
                x,
                y + 34.,
                sw,
                32.,
                "等待可配对的输出事件",
                11.,
                p.muted,
                false,
                0,
            );
        }
    }

    fn wide_header(&self, c: &mut Canvas, w: f32) {
        let p = c.p;
        let first = (w * 0.246).clamp(180., 232.);
        let slot = (w - first - 148.) / 3.;
        let score = self.grade.score as usize;
        let stability = self.grade.stability as usize;
        let metrics = [
            ("Codex 会话", self.activity(), "terminal-2", p.good, "tab:2"),
            ("网络质量", LABELS[score].into(), "wifi", p.accent, "tab:1"),
            (
                "会话稳定性",
                LABELS[stability].into(),
                "shield-check",
                p.warn,
                "tab:2",
            ),
            (
                "24 小时重连",
                format!("{} 轮", self.day.w.total.rounds),
                "history",
                p.accent,
                "tab:0",
            ),
        ];
        let mut x = 11.;
        for (i, (title, value, icon, color, id)) in metrics.into_iter().enumerate() {
            let width = if i == 0 { first } else { slot };
            let color = if c.theme == Theme::Koi {
                p.accent
            } else if c.theme.studio() {
                [0xff74e3dc, 0xff86caff, 0xffffb996, 0xffe8afff][i]
            } else {
                color
            };
            if c.hover(x, 6., width, 58.) {
                c.rect(x, 6., width - 1., 58., 10., p.wash, 0);
            }
            c.hit(x, 6., width, 58., id);
            c.circle(x + 26., 35., 17., tint(color, 28), 0);
            c.icon(icon, x + 16., 25., 20., color);
            c.text(
                x + 52.,
                13.,
                width - 55.,
                19.,
                title,
                12.,
                p.muted,
                false,
                -1,
            );
            let size = if i == 0 && value.chars().count() > 7 {
                13.
            } else if i == 0 {
                16.
            } else {
                18.
            };
            c.text(x + 52., 31., width - 55., 26., value, size, p.fg, true, -1);
            x += width;
        }
        self.optimize(c, w - 125., 17., 104., 36.);
        c.line(20., 68., w - 20., 68., p.line, 1.);
    }

    pub fn draw_wide(&self, c: &mut Canvas, w: f32, h: f32) {
        self.draw_layout(c, w, h, true);
    }

    pub fn draw(&self, c: &mut Canvas, w: f32, h: f32) {
        self.draw_layout(c, w, h, false);
    }

    fn draw_layout(&self, c: &mut Canvas, w: f32, h: f32, wide: bool) {
        let p = c.p;
        let studio = c.theme.studio();
        let prism = c.theme == Theme::Prism;
        let classic = c.theme == Theme::Classic;
        let nav = if wide {
            68.
        } else if prism {
            132.
        } else if studio {
            113.
        } else if classic {
            327.
        } else {
            340.
        };
        let y = nav + if studio && !wide { 59. } else { 46. };
        let bottom = h - if wide {
            92.
        } else if studio {
            138.
        } else {
            33.
        };
        if wide {
            self.wide_header(c, w);
        } else if studio {
            self.studio(c, w, prism);
            c.panel(0., nav, w, 46.);
            if self.tab != 4 {
                c.panel(0., y, w, h - y);
            }
        } else {
            self.compact(c, w);
        }
        for (i, (title, icon)) in [
            ("重连趋势", "refresh"),
            ("链路诊断", "heart-rate-monitor"),
            ("事件回放", "history"),
            ("性能统计", "chart-area-line"),
            ("实时图表", "activity"),
        ]
        .into_iter()
        .enumerate()
        {
            if i == 4 && !studio {
                break;
            }
            let x = 12. + i as f32 * 93.;
            let on = self.tab == i;
            let color = if on { p.accent } else { p.muted };
            if c.hover(x, nav, 92., 46.) || on && classic {
                c.rect(x, nav + 8., 91., 30., 6., p.wash, 0);
            }
            if on && !classic {
                c.line(x + 8., nav + 45., x + 80., nav + 45., color, 2.5);
            }
            c.icon(icon, x + 7., nav + 16., 15., color);
            c.text(x + 26., nav + 3., 67., 41., title, 13., color, on, -1);
            c.hit(x, nav, 92., 46., format!("tab:{i}"));
        }
        c.line(20., nav + 46., w - 20., nav + 46., p.line, 1.);
        link(
            c,
            w - 110.,
            nav + 10.,
            102.,
            &format!("{}  ▾", self.session(self.scope)),
            "scope",
        );
        if self.tab == 4 && studio && !wide {
            self.live(c, w, y, h - y, false);
        } else {
            match self.tab {
                1 => self.details(c, w, y, bottom),
                2 => self.replay_view(c, w, y, bottom),
                3 => self.stats(c, w, y, bottom),
                4 if studio => self.live(c, w, y, bottom - y, true),
                _ => self.trends(c, w, y, bottom),
            }
            c.line(0., bottom, w, bottom, p.line, 1.);
            c.rect(
                0.,
                bottom,
                w,
                33.,
                0.,
                if prism { 0x92243367 } else { tint(p.panel, 80) },
                0,
            );
            c.circle(
                26.,
                bottom + 17.,
                2.8,
                if self.warning.is_empty() {
                    p.good
                } else {
                    p.warn
                },
                0,
            );
            let source = if !self.warning.is_empty() {
                self.warning.as_str()
            } else if util::sample() {
                "模拟数据"
            } else {
                "本地日志"
            };
            let msg = if self.note.starts_with("已导出") || self.note.starts_with("导出失败")
            {
                self.note.clone()
            } else {
                format!(
                    "日志 {}    ·    {}    ·    对照 {}",
                    time(self.checked),
                    source,
                    time(self.check.at)
                )
            };
            let mode_x = w - if wide { 241. } else { 135. };
            c.text(
                38.,
                bottom + 1.,
                mode_x - 50.,
                32.,
                msg,
                12.,
                p.muted,
                false,
                -1,
            );
            link(c, mode_x, bottom + 4., 122., self.mode(), "auto");
            if wide {
                self.deep(c, w - 114., bottom + 3., 96., 27.);
            } else if studio {
                c.text(20., bottom + 42., 70., 28., "链路状态", 13., p.fg, true, -1);
                c.text(
                    92.,
                    bottom + 42.,
                    w - 332.,
                    28.,
                    if prism { self.activity() } else { self.basis() },
                    12.,
                    p.muted,
                    false,
                    -1,
                );
                self.deep(
                    c,
                    w - if prism { 233. } else { 117. },
                    bottom + 42.,
                    101.,
                    30.,
                );
                if prism {
                    self.optimize(c, w - 122., bottom + 42., 105., 30.);
                }
            }
            if studio || wide {
                let row = bottom + if wide { 35. } else { 79. };
                let width = (w - 32.) / 8.;
                for i in 0..8 {
                    self.node(c, i, 16. + width * i as f32, row, width);
                }
            }
        }
        if self.scope_menu {
            c.hit(0., 0., w, h, "dismiss");
            let x = w - 180.;
            let mut ids = Vec::new();
            for hit in self.data.hits.iter().rev() {
                if !ids.contains(&hit.id) {
                    ids.push(hit.id);
                }
                if ids.len() > self.scope_start + 8 {
                    break;
                }
            }
            let choices = std::iter::once(-1)
                .chain(ids.into_iter().skip(self.scope_start).take(5))
                .collect::<Vec<_>>();
            let sh = 10. + choices.len() as f32 * 29.;
            c.rect(x, nav + 43., 166., sh, 12., p.panel, p.line);
            for (i, id) in choices.into_iter().enumerate() {
                let yy = nav + 48. + i as f32 * 29.;
                c.button(
                    x + 6.,
                    yy,
                    154.,
                    27.,
                    format!("pick:{}", id + 1),
                    self.session(id),
                    self.scope == id,
                );
            }
        }
    }
    fn mode(&self) -> &'static str {
        if !self.auto {
            "仅被动监测  ○"
        } else if self.now * T < self.schedule.blocked_until {
            "探测退避  ●"
        } else if self.flags() & policy::ACTIVE != 0 {
            "自适应探测  ●"
        } else {
            "空闲低频  ●"
        }
    }
    fn node(&self, c: &mut Canvas, i: usize, x: f32, y: f32, w: f32) {
        let p = c.p;
        if c.hover(x, y, w, 53.) || self.selected == Some(i) && self.tab == 1 {
            c.rect(x, y, w - 2., 53., 9., p.wash, p.line);
        }
        let title = NODES[i];
        let tw = title.chars().count() as f32 * if title.is_ascii() { 6.5 } else { 11.4 };
        c.circle(x + w / 2. - tw / 2. - 7., y + 16., 2.7, self.lamp(c, i), 0);
        c.text(x + 5., y + 5., w - 6., 21., title, 12., p.muted, false, 0);
        c.text(x, y + 26., w, 21., self.value(i), 13., p.fg, true, 0);
        c.hit(x, y, w, 53., format!("node:{i}"));
    }
    fn trends(&self, c: &mut Canvas, w: f32, y: f32, b: f32) {
        let p = c.p;
        let t = &self.trend;
        let d = &t.w;
        let n = d.total;
        let a = 23.;
        let right = w - 272.;
        let x = right + 28.;
        let line = if matches!(c.theme, Theme::Abyss | Theme::Prism) { 0x754e71ab } else { p.line };
        let label = if t.cmp.kind >= 2 {
            format!("{} 轮/小时", num(t.cmp.frequency))
        } else {
            "部分记录".to_string()
        };
        c.text(
            a,
            y + 10.,
            107.,
            32.,
            format!("{} 轮重连", n.rounds),
            15.,
            p.fg,
            true,
            -1,
        );
        let start = a + if n.rounds >= 1000 {
            102.
        } else if n.rounds >= 100 {
            92.
        } else {
            83.
        };
        c.text(
            start,
            y + 10.,
            w - start - 239.,
            32.,
            format!("{} 次尝试   ·   {label}", n.attempts),
            12.,
            p.muted,
            false,
            -1,
        );
        for (i, &period) in HOURS.iter().enumerate() {
            let xx = w - 229. + i as f32 * 52.;
            let picked = self.hours == period;
            if picked || c.hover(xx, y + 14., 53., 24.) {
                c.rect(
                    xx,
                    y + 14.,
                    56.,
                    24.,
                    if c.theme == Theme::Classic { 5. } else { 12. },
                    p.wash,
                    tint(p.accent, 91),
                );
            }
            c.text(
                xx,
                y + 14.,
                56.,
                24.,
                if period == 168 {
                    "7 天".to_string()
                } else {
                    format!("{period} 小时")
                },
                12.,
                if picked { p.accent } else { p.muted },
                false,
                0,
            );
            c.hit(xx, y + 11., 53., 30., format!("period:{i}"));
        }
        let top = y + 64.;
        let base = b - 60.;
        let h = (base - top).max(5.);
        let middle = (right + a) / 2.;
        c.line(right + 15., top - 16., right + 15., b - 34., line, 1.);
        for j in 0..3 {
            let yy = top + h * j as f32 / 2.;
            c.line(a, yy, right, yy, line, 1.);
        }
        c.line(middle, top - 9., middle, base + 3., tint(p.accent, 102), 1.);
        let width = (right - a) / t.bars.len() as f32;
        let bw = (width * 0.6).clamp(3., 27.);
        let peak = t.bars.iter().map(|v| v.rounds).max().unwrap_or(1).max(1) as f32;
        let mut cursor = None;
        for (i, col) in t.bars.iter().enumerate() {
            let xx = a + width * (i as f32 + 0.5);
            let prev = i < t.bars.len() / 2;
            let (start, end) = match (c.theme, prev) {
                (Theme::Abyss | Theme::Prism, true) => (0xffc2cff5, 0x733d528d),
                (Theme::Abyss | Theme::Prism, false) => (0xffa8ddff, 0x774854ad),
                (Theme::Classic, true) => (0xff98ade5, 0x62445279),
                _ => {
                    let col = if prev { p.muted } else { p.accent };
                    (col, tint(col, 46))
                }
            };
            let hover = c.hover(xx - width / 2., top - 15., width, h + 22.);
            if hover {
                c.rect(xx - width / 2., top - 13., width, h + 14., 4., p.wash, 0);
                cursor = Some((i, col));
            }
            if col.rounds == 0 {
                if col.requests + col.attempts + col.fallbacks > 0 {
                    c.line(xx - bw / 2., base, xx + bw / 2., base, start, 1.8);
                } else {
                    c.circle(xx, base, 1.5, p.line, 0);
                }
                continue;
            }
            let height = (col.rounds as f32 * h / peak).max(3.);
            c.grad(xx - bw / 2., base - height, bw, height, 2., start, end);
            c.line(
                xx - bw / 2. + 1.,
                base - height,
                xx + bw / 2. - 1.,
                base - height,
                start,
                1.7,
            );
            if width > 14. || hover || col.rounds as f32 == peak {
                c.text(
                    xx - 20.,
                    base - height - 16.,
                    40.,
                    15.,
                    col.rounds.to_string(),
                    11.,
                    if prev { p.muted } else { p.accent },
                    false,
                    0,
                );
            }
        }
        for (xx, tick, align) in [
            (a, d.from, -1),
            (middle - 56., (d.from + d.to) / 2, 0),
            (right - 112., d.to, 1),
        ] {
            c.text(
                xx,
                base + 5.,
                112.,
                20.,
                date(tick / T),
                11.,
                p.muted,
                false,
                align,
            );
        }
        let ym = (base + top) / 2. - 8.;
        let half = match self.hours {
            1 => "30 分钟",
            6 => "3 h",
            24 => "12 h",
            _ => "3.5 天",
        };
        c.text(
            x,
            ym - 30.,
            164.,
            24.,
            t.comparison(),
            15.,
            if t.cmp.kind < 4 {
                p.muted
            } else if t.cmp.change > 0. {
                p.warn
            } else {
                p.accent
            },
            true,
            -1,
        );
        c.text(
            w - 98.,
            ym - 30.,
            75.,
            23.,
            "每百请求",
            12.,
            p.muted,
            false,
            1,
        );
        for (i, r) in [&d.earlier, &d.later].into_iter().enumerate() {
            let yy = ym - 6. + i as f32 * 23.;
            let col = if i == 0 { p.muted } else { p.accent };
            c.text(
                x,
                yy,
                176.,
                22.,
                format!(
                    "{} {half}   {} 轮 / {} 请求",
                    if i == 0 { "前" } else { "后" },
                    r.rounds,
                    r.requests
                ),
                12.,
                col,
                false,
                -1,
            );
            c.text(w - 74., yy, 51., 22., rate(r), 13., col, true, 1);
        }
        c.text(
            x,
            ym + 38.,
            218.,
            22.,
            match t.cmp.kind {
                0 | 1 => "仅展示可读记录",
                2 => "前后各需至少 10 条请求",
                _ => "按每百条请求的重连轮数比较",
            },
            11.,
            p.muted,
            false,
            -1,
        );
        let detail = if let Some((j, col)) = cursor {
            let step = (d.to - d.from) / t.bars.len() as i64;
            format!(
                "{} – {}   {} 轮重连   {} 次尝试   {} 请求    每百请求 {}",
                date((d.from + j as i64 * step) / T),
                date((d.from + (j + 1) as i64 * step) / T),
                col.rounds,
                col.attempts,
                col.requests,
                rate(col)
            )
        } else {
            let unit = match self.hours {
                1 => "5 分钟",
                6 => "15 分钟",
                24 => "1 小时",
                _ => "12 小时",
            };
            format!("每柱 {unit}    上次重试 {}    此后 {} 条请求记录    传输 {}  ·  HTTP {}  ·  未明 {}",time(d.last_retry/T),d.requests_since,n.transport,n.rounds-n.transport-n.unknown,n.unknown)
        };
        c.text(a, b - 31., w - 127., 25., detail, 12., p.muted, false, -1);
        link(c, w - 93., b - 31., 72., "导出 CSV", "export");
    }
    fn details(&self, c: &mut Canvas, w: f32, y: f32, b: f32) {
        let p = c.p;
        let split = w * 0.483;
        let x = split + 18.;
        let left = 23.;
        let i = self.selected.unwrap_or_else(|| {
            if self.check.error != 0 {
                self.check.failed()
            } else {
                7
            }
        });
        c.line(split, y + 15., split, b - 49., p.line, 1.);
        c.circle(left + 3., y + 24., 3.2, p.accent, 0);
        c.text(
            left + 15.,
            y + 9.,
            split - 158.,
            29.,
            format!("{}  ·  {}", NODES[i], self.value(i)),
            13.,
            p.accent,
            true,
            -1,
        );
        link(
            c,
            split - 97.,
            y + 10.,
            86.,
            if self.selected.is_some() {
                "继续跟随"
            } else {
                "自动跟随  ●"
            },
            "follow",
        );
        let hit = self
            .rows()
            .rev()
            .find(|h| h.ev.layer == i as i32 || (i == 6 && h.ev.flags & 16 != 0 && h.ev.kind == 5));
        let text = if i >= 6 {
            hit.map_or_else(
                || "尚无匹配的会话记录".into(),
                |e| {
                    format!(
                        "{}  ·  #{}    {}   {}",
                        time(e.time / T),
                        self.data.names[e.id as usize],
                        e.label(false),
                        e.detail()
                    )
                },
            )
        } else if i < 2 {
            format!("{}  ·  {}", NODES[i], self.value(i))
        } else {
            format!(
                "独立对照 {}   {}   {}",
                time(self.check.at),
                self.value(i),
                self.check.read()
            )
        };
        c.rect(left, y + 43., split - left - 17., 34., 8., p.wash, 0);
        c.line(left, y + 49., left, y + 73., p.accent, 1.5);
        c.text(
            left + 12.,
            y + 43.,
            split - left - 36.,
            34.,
            text,
            12.,
            p.fg,
            false,
            -1,
        );
        let hint = [
            "进程数包含桌面客户端和命令行实例。",
            "可用接口不代表外网可达，可查看入口 TCP 与 TLS 检测结果。",
            "WinHTTP 名称解析，代理远端解析时可能没有本地 DNS 计时。",
            "入口 TCP 建连时间，代理连接与实际会话分别判断。",
            "代理隧道没有计时不代表代理失效。",
            "TLS 握手时间由 Windows 请求计时器提供。",
            "握手成功或配对的 WSS 输出作为成功证据。",
            "输出事件来自 Codex 日志。事件间隔受推理和工具执行影响，不等于网络延迟。",
        ][i];
        let per = ((split - left - 20.) / 12.) as usize;
        let chars = hint.chars().collect::<Vec<_>>();
        for (j, line) in chars.chunks(per.max(1)).take(3).enumerate() {
            c.text(
                left,
                y + 86. + 19. * j as f32,
                split - left - 9.,
                21.,
                line.iter().collect::<String>(),
                12.,
                p.muted,
                false,
                -1,
            );
        }
        c.text(x, y + 9., 120., 28., "最近事件", 12., p.fg, true, -1);
        link(c, w - 103., y + 10., 87., "查看全部  ›", "tab:2");
        let count = (((b - y - 95.) / 26.).floor() as usize).min(7);
        for (j, e) in self
            .rows()
            .rev()
            .filter(|e| !matches!(e.ev.kind, 3 | 7))
            .take(count)
            .enumerate()
        {
            let yy = y + 53. + j as f32 * 26.5;
            let col = if e.ev.level >= 2 { p.warn } else { p.accent };
            if j > 0 {
                c.line(x + 5., yy - 25., x + 5., yy, col, 0.8);
            }
            c.circle(
                x + 5.,
                yy,
                if j == 0 { 3.5 } else { 2.5 },
                if j == 0 { col } else { p.panel },
                col,
            );
            c.text(
                x + 17.,
                yy - 10.,
                69.,
                20.,
                time(e.time / T),
                11.5,
                p.muted,
                false,
                -1,
            );
            c.text(
                x + 80.,
                yy - 10.,
                w - x - 240.,
                20.,
                e.label(true),
                12.,
                p.fg,
                false,
                -1,
            );
            if w - x > 410. && e.ev.duration >= 0. {
                c.line(w - 178., yy, w - 145., yy, p.line, 2.);
                c.line(
                    w - 178.,
                    yy,
                    w - 178. + (e.ev.duration / 80.).min(33.) as f32,
                    yy,
                    p.good,
                    2.,
                );
            }
            c.text(w - 144., yy - 10., 66., 20., e.detail(), 12., col, false, 1);
            c.text(
                w - 73.,
                yy - 10.,
                52.,
                20.,
                format!("#{}", self.data.names[e.id as usize]),
                11.,
                p.muted,
                false,
                1,
            );
        }
        c.line(23., b - 41., w - 23., b - 41., p.line, 1.);
        c.icon("info-circle", 22., b - 27., 14., p.muted);
        c.text(
            43.,
            b - 36.,
            w - 221.,
            31.,
            self.message(),
            12.,
            p.good,
            false,
            -1,
        );
        link(c, w - 169., b - 34., 72., "撤销优化", "undo");
        link(c, w - 91., b - 34., 75., "复制诊断", "copy");
    }
    fn replay_view(&self, c: &mut Canvas, w: f32, y: f32, b: f32) {
        let p = c.p;
        let count = self.visible().count();
        let per = (((b - y - 87.) / 26.).floor() as usize).max(1);
        self.capacity.set(per);
        let pages = count.div_ceil(per).max(1);
        let page = self.replay.min(pages - 1);
        c.text(
            23.,
            y + 10.,
            w - 158.,
            28.,
            format!("24 小时内可读事件  ·  {} 条", count),
            12.,
            p.muted,
            false,
            -1,
        );
        link(
            c,
            w - 110.,
            y + 10.,
            94.,
            if self.anomalies {
                "显示全部"
            } else {
                "只看异常"
            },
            "filter",
        );
        for (j, e) in self.visible().skip(page * per).take(per).enumerate() {
            let yy = y + 42. + j as f32 * 26.5;
            let col = if e.ev.level >= 2 { p.warn } else { p.accent };
            let t = e.time / T;
            let (_, mo, d, _, _, _) = util::date(t);
            c.text(
                23.,
                yy,
                114.,
                23.,
                format!("{mo:02}-{d:02} {}", time(t)),
                11.,
                p.muted,
                false,
                -1,
            );
            c.circle(144., yy + 12., 2.4, col, 0);
            c.text(
                156.,
                yy,
                w - 362.,
                23.,
                e.label(false),
                12.,
                p.fg,
                false,
                -1,
            );
            c.text(w - 210., yy, 115., 23., e.detail(), 12., col, false, 1);
            c.text(
                w - 88.,
                yy,
                65.,
                23.,
                format!("#{}", self.data.names[e.id as usize]),
                11.,
                p.muted,
                false,
                1,
            );
        }
        if count == 0 {
            c.text(
                0.,
                (y + b) / 2. - 15.,
                w,
                30.,
                "暂无匹配事件",
                13.,
                p.muted,
                false,
                0,
            );
        }
        link(c, w - 274., b - 35., 78., "回到最新", "latest");
        link(c, w - 195., b - 35., 62., "上一页", "prev");
        c.text(
            w - 135.,
            b - 35.,
            55.,
            26.,
            format!("{} / {pages}", page + 1),
            12.,
            p.muted,
            false,
            0,
        );
        link(c, w - 80., b - 35., 62., "下一页", "next");
    }
    fn stats(&self, c: &mut Canvas, w: f32, y: f32, b: f32) {
        let p = c.p;
        let data = |k| {
            self.rows()
                .filter(|e| e.ev.kind == k && e.ev.duration >= 0.)
                .map(|e| e.ev.duration)
                .collect::<Vec<_>>()
        };
        let row = |k| {
            let stats = network::stats(&data(k));
            if stats.count == 0 {
                "暂无样本".into()
            } else {
                format!(
                    "{} 次       P50   {}      P95   {}",
                    stats.count,
                    ms(stats.median),
                    ms(stats.p95)
                )
            }
        };
        let count = |k| self.rows().filter(|e| e.ev.kind == k).count();
        c.text(
            23.,
            y + 10.,
            w - 44.,
            24.,
            "近 24 小时可读日志   /   当前会话范围",
            12.,
            p.muted,
            false,
            -1,
        );
        for (i, (name, v)) in [
            ("成功握手耗时", row(4)),
            ("请求至首个输出事件", row(5)),
            (
                "WebSocket 明确结果",
                format!("成功 {} 次      失败 {} 次", count(4), count(6)),
            ),
            (
                "重试与回退",
                format!("重试 {} 次      转 HTTP {} 次", count(1), count(2)),
            ),
            (
                "最近独立对照",
                format!(
                    "入口至 TLS 合计 {}      {}",
                    self.check.total().map_or("—".into(), |v| ms(v as f64)),
                    self.check.read()
                ),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let yy = y + 34. + i as f32 * 28.;
            c.text(23., yy, 172., 24., name, 12., p.muted, false, -1);
            c.text(200., yy, w - 220., 24., v, 13., p.fg, false, -1);
        }
        c.text(
            23.,
            b - 32.,
            w - 46.,
            24.,
            "P50 为中位数，95% 的样本不超过 P95。输出间隔包含推理时间。",
            12.,
            p.muted,
            false,
            -1,
        );
    }

    fn live(&self, c: &mut Canvas, w: f32, y: f32, h: f32, wide: bool) {
        let p = c.p;
        let sw = (w - 18.) / 2.;
        let x = sw + 18.;
        // In the horizontal tile the link nodes already span the footer,
        // leaving room for a pair of side-by-side charts with full-height plots.
        let sh = if wide { h } else { (h - 16.) / 2. };
        for (i, kind) in [5, 4].into_iter().enumerate() {
            let (left, y) = if wide {
                (i as f32 * x, y)
            } else {
                (0., y + i as f32 * (sh + 16.))
            };
            let v = self.values(kind);
            let peak = v.iter().map(|e| e.ev.duration).fold(1., f64::max);
            let stats = network::stats(&v.iter().map(|e| e.ev.duration).collect::<Vec<_>>());
            if !wide {
                let highlight = i == 0 && c.theme != Theme::Koi;
                if highlight {
                    c.hgrad(-1.5, y - 1.5, sw + 3., sh + 3., 21., 0xff3494ec, 0xffed9c95);
                }
                c.panel(0., y, sw, sh);
                if highlight {
                    c.grad(0., y, sw, sh, 18., 0x404288ea, 0x10243571);
                }
            }
            c.text(
                left + 18.,
                y + 9.,
                160.,
                26.,
                if i == 0 {
                    "首个输出间隔"
                } else {
                    "WebSocket 握手"
                },
                13.,
                p.fg,
                true,
                -1,
            );
            c.text(
                left + 18.,
                y + 30.,
                160.,
                32.,
                v.last().map_or("—".into(), |e| ms(e.ev.duration)),
                20.,
                p.muted,
                false,
                -1,
            );
            if !v.is_empty() {
                c.text(
                    left + sw - 210.,
                    y + 26.,
                    190.,
                    25.,
                    format!("最近 {} 次   ·   P95  {}", v.len(), ms(stats.p95)),
                    12.,
                    p.muted,
                    false,
                    1,
                );
            }
            let step = if peak > 1000. {
                (peak / 3000.).ceil() * 1000.
            } else {
                (peak / 300.).ceil() * 100.
            };
            let max = step * 3.;
            let a = if peak > 1000. { 46. } else { 68. };
            let width = sw - a - 24.;
            for k in 0..4 {
                let yy = y + sh - 36. - k as f32 * (sh - 112.) / 3.;
                c.line(left + a, yy, left + a + width, yy, p.line, 0.9);
                c.text(
                    left + 17.,
                    yy - 10.,
                    a - 14.,
                    20.,
                    if k == 0 {
                        "0".into()
                    } else if peak > 1000. {
                        format!("{} s", step * k as f64 / 1000.)
                    } else {
                        format!("{} ms", step * k as f64)
                    },
                    11.,
                    p.muted,
                    false,
                    -1,
                );
            }
            if v.is_empty() {
                c.text(
                    left,
                    y + sh / 2.,
                    sw,
                    26.,
                    "等待会话样本",
                    13.,
                    p.muted,
                    false,
                    0,
                );
                continue;
            }
            let intervals = if wide { 4 } else { 6 };
            for k in 0..=intervals {
                let e = v[(v.len() - 1) * k / intervals];
                c.text(
                    left + a + width * k as f32 / intervals as f32 - 30.,
                    y + sh - 31.,
                    60.,
                    20.,
                    time(e.time / T),
                    10.5,
                    p.muted,
                    false,
                    0,
                );
            }
            curve(
                c,
                left + a,
                y + 76.,
                width,
                sh - 112.,
                &v,
                max,
                match (c.theme, i) {
                    (Theme::Koi, 0) => p.accent,
                    (Theme::Koi, _) => p.muted,
                    (_, 0) => 0xffc677ef,
                    _ => 0xff856cff,
                },
            );
        }
        if wide {
            c.line(w * 0.5, y + 14., w * 0.5, y + h - 14., p.line, 1.);
            return;
        }
        c.panel(x, y, sw, h);
        c.text(x + 20., y + 12., 165., 27., "链路诊断", 14., p.fg, true, -1);
        self.deep(c, w - 118., y + 12., 101., 29.);
        let rh = (h - 98.) / 3.;
        for (i, (first, count, title, icon)) in [
            (0, 3, "本机环境", "device-desktop"),
            (3, 3, "安全连接", "lock"),
            (6, 2, "模型会话", "message-circle"),
        ]
        .into_iter()
        .enumerate()
        {
            let yy = y + 49. + i as f32 * (rh + 13.);
            let col = if c.theme == Theme::Koi {
                p.accent
            } else {
                [0xff87c7ff, 0xfffeb58b, 0xffeb9fea][i]
            };
            c.rect(x + 14., yy, sw - 28., rh, 16., p.wash, p.line);
            c.rect(x + 33., yy + 17., 32., 32., 8., p.panel, 0);
            c.icon(icon, x + 40., yy + 24., 18., col);
            c.text(x + 75., yy + 19., 130., 28., title, 13., p.fg, true, -1);
            let good = (first..first + count)
                .filter(|j| self.lamp(c, *j) == p.good)
                .count();
            c.text(
                w - 158.,
                yy + 19.,
                118.,
                28.,
                format!("正常   {good} / {count}"),
                13.,
                p.muted,
                false,
                1,
            );
            c.hgrad(x + 33., yy + rh - 63., sw - 66., 2., 1., col, p.accent);
            let cw = (sw - 66.) / count as f32;
            for j in 0..count {
                self.node(c, j + first, x + 33. + cw * j as f32, yy + rh - 53., cw);
            }
        }
        c.text(
            x + 20.,
            y + h - 35.,
            sw - 164.,
            27.,
            self.basis(),
            12.,
            p.muted,
            false,
            -1,
        );
        link(c, w - 141., y + h - 35., 130., self.mode(), "auto");
    }
}
