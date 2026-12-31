//! Market monitor. Prices and chart gaps use Beijing wall time; daily rows
//! share the latest session date, including the preceding Friday's gold trade.
use crate::{ui::Canvas, util};
use std::{sync::mpsc, thread};
mod feed;
pub(crate) use feed::{checked_time, date_parts};
const DAY: i64 = 86_400;
pub(crate) fn midnight(t: i64) -> i64 {
    (t + 28800).div_euclid(DAY) * DAY - 28800
}
pub(crate) fn date(t: i64) -> String {
    let (y, m, d, ..) = util::date(t);
    format!("{y:04}-{m:02}-{d:02}")
}
pub(crate) fn clock(t: i64) -> String {
    let (_, _, _, h, m, s) = util::date(t);
    format!("{h:02}:{m:02}:{s:02}")
}
fn label(t: i64) -> String {
    date(t)[5..].to_owned()
}
fn hm(t: i64) -> String {
    clock(t)[..5].to_owned()
}
fn age(t: i64) -> String {
    let n = (util::now() - t).max(0) / 60;
    match n {
        0 => "不足 1 分钟".into(),
        1..=59 => format!("{n} 分钟"),
        60..=1439 => format!("{} 时 {} 分", n / 60, n % 60),
        _ => format!("{} 天 {} 时", n / 1440, n % 1440 / 60),
    }
}
#[derive(Clone, Copy)]
struct Point {
    t: i64,
    x: f64,
    east: bool,
    wscn: bool,
}
#[derive(Default)]
struct Feed {
    bars: Vec<Point>,
    days: Vec<Point>,
    failed: bool,
    hist_failed: bool,
    cached: bool,
    history_due: i64,
    sge: Option<i64>,
    east: Option<i64>,
    wscn: Option<i64>,
}
impl Feed {
    fn latest(&self, i: usize) -> Option<(Point, i64, bool)> {
        let quote = self.bars.last().map(|p| (*p, feed::session(i, p.t), false));
        if let Some(p) = self.days.last() {
            if quote.is_none_or(|q| q.1 < p.t) {
                return Some((*p, p.t, true));
            }
        }
        quote
    }
}
struct Axis {
    start: i64,
    end: i64,
    intra: bool,
    year: bool,
}
impl Axis {
    fn new(mut end: i64, period: usize) -> Self {
        let intra = period <= 1;
        if !intra {
            end = midnight(end);
        }
        let start = match period {
            0 => end - 10800,
            1 => end - DAY,
            2 => end - 7 * DAY,
            _ => {
                let (mut y, mut m, d, ..) = util::date(end);
                if period == 4 {
                    y -= 1
                } else if m == 1 {
                    y -= 1;
                    m = 12
                } else {
                    m -= 1
                }
                (1..=d)
                    .rev()
                    .find_map(|d| checked_time(y, m, d, 0, 0, 0))
                    .unwrap_or(end - 30 * DAY)
            }
        };
        Self {
            start,
            end,
            intra,
            year: period == 4,
        }
    }
    fn at(&self, f: f32) -> i64 {
        self.start + ((self.end - self.start) as f64 * f as f64).round() as i64
    }
    fn frac(&self, t: i64) -> f32 {
        (t - self.start) as f32 / (self.end - self.start) as f32
    }
}
struct Update {
    index: usize,
    daily: bool,
    rows: Vec<Point>,
    east: Vec<Point>,
}
pub struct Page {
    feeds: [Feed; 4],
    updates: Option<mpsc::Receiver<Update>>,
    next: i64,
    period: usize,
    sample: bool,
}
impl Page {
    pub fn new() -> Self {
        let mut s = Self {
            feeds: Default::default(),
            updates: None,
            next: 0,
            period: 1,
            sample: util::sample(),
        };
        if s.sample {
            let t = midnight(util::now()) + 36000;
            for (i, f) in s.feeds.iter_mut().enumerate() {
                let base = [820.4, 3521.5, 100.72, 4.13][i];
                f.bars = (0..289)
                    .map(|n| {
                        let k = n as f64;
                        let a = i as f64;
                        Point {
                            t: t + (n - 288) * 300,
                            x: base
                                * (1.0
                                    + 0.005 * (k / 19.0 + a).sin()
                                    + 0.0015 * (k / 6.0 + a * 2.0).sin()
                                    + 0.0006 * (k / 1.8 + a).sin()),
                            east: false,
                            wscn: false,
                        }
                    })
                    .collect();
                f.days = (1..=270)
                    .rev()
                    .map(|n| Point {
                        t: midnight(t) - n * DAY,
                        x: if n < 6 {
                            base
                        } else {
                            base * (1.0 + 0.02 * (n as f64 / 11.0).sin())
                        },
                        east: false,
                        wscn: false,
                    })
                    .collect();
            }
        }
        s
    }
    pub fn click(&mut self, id: &str) {
        if let Some(i) = id
            .strip_prefix("period:")
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|&n| n < 5)
        {
            self.period = i;
        }
        if id == "refresh" && self.updates.is_none() {
            self.next = 0;
            for f in &mut self.feeds {
                f.history_due = 0;
            }
        }
    }
    pub fn tick(&mut self, active: bool) {
        if self.sample {
            return;
        }
        let now = util::now();
        if let Some(rx) = &self.updates {
            let mut done = false;
            loop {
                match rx.try_recv() {
                    Ok(a) => {
                        let f = &mut self.feeds[a.index];
                        if a.index == 0 && !a.daily {
                            f.gold(a.rows, a.east)
                        } else {
                            f.apply(a.rows, a.daily)
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        done = true;
                        break;
                    }
                    _ => break,
                }
            }
            if done {
                self.updates = None;
                self.next = now + 60;
            }
        }
        if active && self.updates.is_none() && now >= self.next {
            let (tx, rx) = mpsc::channel();
            self.updates = Some(rx);
            for i in 0..4 {
                for daily in [false, true] {
                    if daily && self.feeds[i].history_due > now {
                        continue;
                    }
                    let tx = tx.clone();
                    thread::spawn(move || {
                        let east = if i == 0 && !daily {
                            Some(thread::spawn(|| feed::fetch(0, false, true)))
                        } else {
                            None
                        };
                        let rows = feed::fetch(i, daily, false)
                            .or_else(|| {
                                if i == 0 {
                                    feed::fetch(4, daily, false)
                                } else {
                                    None
                                }
                            })
                            .unwrap_or_default();
                        let east = east
                            .and_then(|v| v.join().ok())
                            .flatten()
                            .unwrap_or_default();
                        let _ = tx.send(Update {
                            index: i,
                            daily,
                            rows,
                            east,
                        });
                    });
                }
            }
        }
    }
    pub fn draw(&self, c: &mut Canvas, w: f32, h: f32) {
        self.draw_layout(c, w, h, false);
    }
    pub fn draw_compact(&self, c: &mut Canvas, w: f32, h: f32) {
        self.draw_layout(c, w, h, true);
    }
    fn draw_layout(&self, c: &mut Canvas, w: f32, h: f32, compact: bool) {
        let p = c.p;
        let end = self
            .feeds
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                if self.period <= 1 {
                    f.bars.last().map(|v| v.t)
                } else {
                    f.latest(i).map(|v| v.1)
                }
            })
            .max()
            .unwrap_or_else(util::now);
        let axis = Axis::new(end, self.period);
        c.text(20., 12., 84., 32., "市场行情", 18., p.fg, true, -1);
        let title = if self.period == 1 {
            format!("{} 至 {}", label(axis.start), label(axis.end))
        } else {
            ["近 3 小时", "", "近一周", "近一个月", "近一年"][self.period].to_owned()
        };
        if !compact || w >= 565. {
            c.text(106., 14., w - 460., 30., title, 13., p.fg, false, -1);
        }
        c.rect(w - 322., 11., 232., 34., 8., p.wash, p.line);
        for (i, name) in ["3h", "24h", "周", "月", "年"].iter().enumerate() {
            let x = w - 319. + i as f32 * 45.;
            let chosen = i == self.period;
            let hot = c.hover(x, 15., 43., 26.);
            c.rect(
                x,
                15.,
                43.,
                26.,
                5.,
                if chosen {
                    p.accent
                } else if hot {
                    p.wash
                } else {
                    0
                },
                0,
            );
            c.text(
                x,
                15.,
                43.,
                26.,
                name,
                13.,
                if chosen { p.bg } else { p.fg },
                false,
                0,
            );
            c.hit(x, 13., 43., 30., format!("period:{i}"));
        }
        c.button(
            w - 78.,
            14.,
            56.,
            29.,
            "refresh",
            if self.updates.is_some() {
                "更新中"
            } else {
                "↻ 刷新"
            },
            false,
        );
        let row = (h - 88.) / 4.;
        // In a dashboard, title/time and quote/change sit side by side.
        // All four charts still use the same scale in time and hover guide.
        let x = if compact { 284. } else { 211. };
        let span = w - x - if compact && w < 570. { 21. } else { 80. };
        let area = PlotArea {
            w,
            x,
            span,
            compact,
            cursor: c
                .hover_x(x, 54., span, 4. * row)
                .then(|| axis.at((c.mx - x) / span)),
        };
        for (i, f) in self.feeds.iter().enumerate() {
            let y = 54. + row * i as f32;
            c.line(20., y, w - 21., y, p.line, 0.8);
            draw_row(c, i, f, &axis, &area, y, row);
        }
        c.line(20., h - 34., w - 21., h - 34., p.line, 0.8);
        c.text(
            20.,
            h - 32.,
            if compact { w - 245. } else { w - 330. },
            29.,
            if compact {
                "北京时间 · 行情可能延迟"
            } else {
                "上金所 · 东方财富 · 华尔街见闻     北京时间，行情可能延迟"
            },
            12.,
            p.muted,
            false,
            -1,
        );
        let warn = self
            .feeds
            .iter()
            .any(|f| f.failed || f.hist_failed || f.cached);
        let gold = &self.feeds[0];
        let status = if self.sample {
            "模拟行情".into()
        } else if self.updates.is_some() {
            "正在更新…".into()
        } else if warn {
            "部分数据未更新 · 稍后自动重试".into()
        } else if gold.east.is_some() != gold.sge.or(gold.wscn).is_some() {
            "国内黄金单源报价 · 稍后重试".into()
        } else if gold.wscn.is_some() || gold.days.last().is_some_and(|q| q.wscn) {
            "国内黄金备用源  ·  华尔街见闻".into()
        } else {
            format!("每分钟检查  ·  {}", clock(self.next - 60))
        };
        c.text(
            w - 300.,
            h - 32.,
            278.,
            29.,
            status,
            12.,
            if warn { p.warn } else { p.muted },
            false,
            1,
        );
        if compact && gold.latest(0).is_some() && c.hover(18., 54., 257., row) {
            gold_sources(c, gold, 54.);
        }
    }
}
struct PlotArea {
    w: f32,
    x: f32,
    span: f32,
    compact: bool,
    cursor: Option<i64>,
}
fn draw_row(c: &mut Canvas, i: usize, f: &Feed, a: &Axis, area: &PlotArea, y: f32, h: f32) {
    let p = c.p;
    let decimals = [2, 2, 4, 3][i];
    let num = |x: f64| format!("{x:.decimals$}");
    let titles = ["国内黄金", "国际现货黄金", "美元指数", "10 年期美债"];
    let sub = ["Au99.99", "XAU/USD", "DXY", "收益率"][i];
    let unit = ["元/克", "美元/盎司", "点", "%"][i];
    let compact = area.compact;
    let top = y + (h - if compact { 44. } else { 104. }) / 2.;
    c.text(
        23.,
        top,
        166.,
        if compact { 24. } else { 20. },
        titles[i],
        14.,
        p.accent,
        true,
        -1,
    );
    let Some((last, trade, close)) = f.latest(i) else {
        let (x, dy) = if compact { (140., 0.) } else { (23., 23.) };
        c.text(x, top + dy, 150., 28., "—", 24., p.fg, true, -1);
        c.text(
            23.,
            top + if compact { 21. } else { 55. },
            160.,
            28.,
            if f.failed {
                "获取失败"
            } else {
                "正在读取…"
            },
            13.,
            p.muted,
            false,
            -1,
        );
        plot(c, &[], a, area, y, h, decimals, i, unit);
        return;
    };
    let price = num(last.x);
    if compact {
        c.text(140., top - 1., 125., 25., &price, 18.5, p.fg, true, -1);
        let u = 143. + price.len() as f32 * 10.5;
        c.text(u, top + 2., 282. - u, 23., unit, 12., p.muted, false, -1);
    } else {
        let mut source = sub.to_owned();
        if i == 0 {
            source.push_str(if f.cached {
                "   缓存报价"
            } else if last.east {
                "   东方财富"
            } else if last.wscn {
                "   华尔街见闻"
            } else {
                "   上金所"
            });
        }
        c.text(
            [89., 116., 89., 106.][i],
            top + 1.,
            110.,
            20.,
            source,
            11.5,
            p.muted,
            false,
            -1,
        );
        c.text(23., top + 18., 170., 34., &price, 25., p.fg, true, -1);
        c.text(
            36. + (price.len() as f32 - 1.) * 13.75,
            top + 23.,
            68.,
            30.,
            unit,
            12.,
            p.fg,
            false,
            -1,
        );
    }
    let prev: Vec<_> = f.days.iter().filter(|p| p.t < trade).copied().collect();
    let reference = if a.intra {
        prev.last()
    } else {
        prev.iter()
            .rev()
            .find(|p| p.t <= a.start && p.t >= a.start - 12 * DAY && trade > a.start)
    };
    let (delta, baseline, col) = if let Some(b) = reference {
        let k = 10.0_f64.powi(decimals as i32);
        let d = ((last.x - b.x) * k).round() / k;
        let change = if i == 3 {
            format!("{:+.1} 基点", d * 100.)
        } else {
            format!("{d:+.decimals$}   {:+.2}%", 100. * d / b.x)
        };
        let name = if a.intra {
            "前收".to_owned()
        } else {
            date(b.t)[2..].to_owned()
        };
        (
            change,
            format!("{name}  {}{}", num(b.x), if i == 3 { "%" } else { "" }),
            if d > 0. {
                p.up
            } else if d < 0. {
                p.down
            } else {
                p.muted
            },
        )
    } else {
        (
            "涨跌暂缺".into(),
            if a.intra {
                "缺少前收盘"
            } else {
                "区间历史不足"
            }
            .into(),
            p.muted,
        )
    };
    if compact {
        c.text(140., top + 24., 139., 19., delta, 13., col, false, -1);
    } else {
        c.text(23., top + 52., 184., 19., delta, 13., col, false, -1);
        c.text(
            23.,
            top + 72.,
            184.,
            16.,
            baseline,
            11.5,
            p.muted,
            false,
            -1,
        );
    }
    let now = util::now();
    let stale = now - last.t >= if i == 0 { 300 } else { 900 };
    let mut asof = format!(
        "{} {}",
        label(last.t),
        if close { "收盘".into() } else { hm(last.t) }
    );
    if compact {
        let cached = if close {
            f.hist_failed
        } else {
            f.cached || f.failed
        };
        if cached {
            asof.push_str("  缓存");
        } else if i == 0 && !close && !feed::gold_open(now) {
            asof.push_str("  休市");
        }
    } else if close {
        asof.push_str("  ·  分时暂缺")
    } else if f.failed {
        asof.push_str("  ·  分时未更新")
    } else if i == 0 && !feed::gold_open(now) {
        asof.push_str("  ·  休市")
    } else if stale || i == 0 {
        asof += &format!("  ·  {}前", age(last.t));
    }
    c.text(
        23.,
        top + if compact { 24. } else { 88. },
        if compact { 112. } else { 185. },
        if compact { 19. } else { 16. },
        asof,
        11.5,
        if f.failed || compact && f.cached || close || stale && (i > 0 || feed::gold_open(now)) {
            p.warn
        } else {
            p.muted
        },
        false,
        -1,
    );
    let mut series = if a.intra { f.bars.clone() } else { prev };
    if !a.intra {
        series.push(Point { t: trade, ..last });
    }
    series.retain(|p| p.t >= a.start && p.t <= a.end);
    plot(c, &series, a, area, y, h, decimals, i, unit);
    if !compact && i == 0 && c.hover(18., y, 183., h) {
        gold_sources(c, f, y);
    }
}
fn gold_sources(c: &mut Canvas, f: &Feed, y: f32) {
    let p = c.p;
    c.rect(200., y + 19., 210., 90., 8., p.bg, p.line);
    for (n, (name, time)) in [
        ("上金所", f.sge),
        ("东方财富", f.east),
        ("华尔街见闻", f.wscn),
    ]
    .iter()
    .enumerate()
    {
        let s = time
            .map(|v| format!("{} {}", label(v), hm(v)))
            .unwrap_or("未取到".to_owned());
        c.text(
            212.,
            y + 27. + n as f32 * 24.,
            186.,
            24.,
            format!("{name}   {s}"),
            12.,
            p.fg,
            false,
            -1,
        );
    }
}
#[allow(clippy::too_many_arguments)]
fn plot(
    c: &mut Canvas,
    values: &[Point],
    a: &Axis,
    area: &PlotArea,
    y: f32,
    h: f32,
    dec: usize,
    i: usize,
    unit: &str,
) {
    let p = c.p;
    let PlotArea {
        w,
        x,
        span,
        cursor,
        compact,
    } = *area;
    let top = y + if compact { 11. } else { 17. };
    let bottom = y + h - if compact { 11. } else { 28. };
    if span < 70. {
        return;
    }
    for j in 0..=4 {
        let raw = a.at(j as f32 / 4.);
        let t = if a.intra { raw } else { midnight(raw + 43200) };
        let xx = x + span * a.frac(t);
        c.line(xx, top, xx, bottom, p.line, 0.75);
        if compact {
            continue;
        }
        let s = if a.intra {
            if (j == 0 || j == 4) && span >= 360. {
                format!("{} {}", label(t), hm(t))
            } else {
                hm(t)
            }
        } else if a.year {
            date(t)[2..].to_owned()
        } else {
            label(t)
        };
        let align = if j == 0 {
            -1
        } else if j == 4 {
            1
        } else {
            0
        };
        c.text(
            xx - (align + 1) as f32 * 41.,
            bottom + 4.,
            82.,
            18.,
            s,
            11.,
            p.muted,
            false,
            align,
        );
    }
    if values.is_empty() {
        c.text(
            x,
            top,
            span,
            bottom - top,
            "本时段暂无报价",
            12.,
            p.muted,
            false,
            0,
        );
        return;
    }
    let mut low = values.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let mut high = values.iter().map(|p| p.x).fold(0., f64::max);
    if high == low {
        let unit = 10f64.powi(-(dec as i32));
        high += unit;
        low -= unit;
    }
    for j in 0..3 {
        let yy = top + (bottom - top) * j as f32 / 2.;
        c.line(x, yy, x + span, yy, p.line, 0.75);
        if compact && (w < 570. || j == 1) {
            continue;
        }
        let z = high - (high - low) * j as f64 / 2.;
        c.text(
            w - 79.,
            yy - 10.,
            58.,
            20.,
            format!("{z:.dec$}"),
            11.5,
            p.muted,
            false,
            1,
        );
    }
    let v: Vec<_> = values
        .iter()
        .map(|q| {
            (
                x + span * a.frac(q.t),
                top + (bottom - top) * ((high - q.x) / (high - low)) as f32,
            )
        })
        .collect();
    let mut start = 0;
    for n in 1..=values.len() {
        if n < values.len() && (!a.intra || values[n].t - values[n - 1].t <= 300) {
            continue;
        }
        if n > start + 1 {
            c.chart(&v[start..n], bottom, p.accent, 1.6);
        }
        if n == start + 1 || v.len() <= 10 {
            for &(xx, yy) in &v[start..n] {
                c.circle(xx, yy, 2.3, p.accent, 0);
            }
        }
        start = n;
    }
    let k = if let Some(t) = cursor {
        let guide = x + span * a.frac(t);
        c.line(
            guide,
            top,
            guide,
            bottom,
            (p.accent & 0xffffff) | 0xa0000000,
            1.,
        );
        let nearest = values
            .iter()
            .enumerate()
            .rev()
            .min_by_key(|(_, p)| (p.t - t).abs())
            .filter(|(_, p)| (p.t - t).abs() <= if a.intra { 150 } else { 43200 });
        let closed = i == 0 && a.intra && !feed::gold_open(t);
        let msg = if closed {
            "休市".to_owned()
        } else if let Some((_, pt)) = nearest {
            format!("{:.dec$} {unit}", pt.x)
        } else {
            "暂无报价".into()
        };
        let text = format!("{}  {msg}", if a.intra { hm(t) } else { label(t) });
        let mut l = if guide + 185. < x + span {
            guide + 7.
        } else {
            guide - 182.
        };
        if compact {
            l = l.max(x);
        }
        c.rect(l, top + 2., 175., 24., 5., p.bg, p.line);
        c.text(l + 3., top + 2., 169., 24., text, 12., p.fg, false, 0);
        nearest.filter(|_| !closed).map(|(k, _)| k)
    } else {
        Some(v.len() - 1)
    };
    if let Some(k) = k {
        let (xx, yy) = v[k];
        c.circle(xx, yy, 6., (p.accent & 0xffffff) | 0x34000000, 0);
        c.circle(xx, yy, 3., p.accent, 0);
    }
}
