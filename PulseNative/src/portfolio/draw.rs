use super::*;
use std::cmp::Ordering;
const EMPTY: &str = "—";
fn integer(n: i128) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.char_indices() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',')
        }
        out.push(ch);
    }
    out
}
fn money(x: i128) -> String {
    let n = cents(x);
    let sign = if n < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", integer(n / ONE), n.abs() % ONE / 10000)
}
fn signed(x: Option<i128>) -> String {
    match x {
        None => EMPTY.into(),
        Some(v) => format!("{}{}", if v > 0 { "+" } else { "" }, money(v)),
    }
}
fn price(v: i128) -> String {
    let mut s = format!("{:.4}", v as f64 / ONE as f64);
    while s.ends_with('0') && s.split_once('.').is_some_and(|(_, d)| d.len() > 2) {
        s.pop();
    }
    s
}
fn pct(v: Option<f64>) -> String {
    v.map(|x| format!("{}{:.2}%", if x > 0. { "+" } else { "" }, 100. * x))
        .unwrap_or_else(|| EMPTY.into())
}
fn ratio(v: Option<i128>, basis: Option<i128>) -> Option<f64> {
    let d = basis?;
    if d <= 0 {
        return None;
    }
    Some(v? as f64 / d as f64)
}
fn ink(c: &Canvas, n: Option<i128>) -> u32 {
    match n.unwrap_or(0).cmp(&0) {
        Ordering::Less => c.p.down,
        Ordering::Greater => c.p.up,
        _ => c.p.fg,
    }
}
struct Row<'a> {
    item: &'a Position,
    quote: Option<Quote>,
    days: Option<i64>,
    price: i128,
    value: i128,
    profit: Option<i128>,
    cost: Option<i128>,
    day: Option<i128>,
    change: Option<i128>,
    rate: Option<f64>,
    movement: Option<f64>,
}
impl<'a> Row<'a> {
    fn new(item: &'a Position, quote: Option<Quote>, round: bool, now: i64) -> Self {
        let days = item.opened.map(|d| (midnight(now) - d) / DAY);
        let qty = item.shares as i128;
        let price = quote.map_or(item.value / qty, |q| q.price);
        let value = if quote.is_none() {
            item.value
        } else {
            cents(price * qty)
        };
        let (cost, profit) = if round {
            (item.invested, item.flow.map(|f| value + f))
        } else {
            (
                Some(item.value - item.floating),
                Some(value - item.value + item.floating),
            )
        };
        let change = quote
            .filter(|q| midnight(q.at) == midnight(now) && q.prev > 0)
            .map(|q| q.price - q.prev);
        let movement = ratio(change, quote.map(|q| q.prev));
        let rate = ratio(profit, cost);
        let day = quote.and_then(|q| item.daily(q, now));
        Self {
            item,
            quote,
            days,
            price,
            value,
            profit,
            cost,
            day,
            change,
            rate,
            movement,
        }
    }
    fn key(&self, index: usize) -> Option<f64> {
        match index {
            1 => Some(self.item.shares as f64),
            2 => Some(self.price as f64),
            3 => self.movement,
            4 => Some(self.value as f64),
            5 => self.day.map(|n| n as f64),
            6 => self.profit.map(|n| n as f64),
            7 => self.rate,
            8 => self.days.map(|n| n as f64),
            _ => None,
        }
    }
    fn details(&self, total: i128) -> Vec<String> {
        let p = self.item;
        let mut lines = vec![
            format!(
                "本轮建仓    {}    持有 {} 天",
                p.opened.map(date).unwrap_or_else(|| EMPTY.into()),
                self.days
                    .map(|d| d.to_string())
                    .unwrap_or_else(|| EMPTY.into())
            ),
            format!(
                "持有数量    {} 股 / 份     占持仓市值 {}",
                integer(p.shares as i128),
                pct(ratio(Some(self.value), Some(total)))
            ),
            format!(
                "当前估值    {} 元     单价 {}",
                money(self.value),
                price(self.price)
            ),
            format!(
                "报价时间    {}",
                self.quote
                    .map(|q| format!("{} {}  北京时间", date(q.at), clock(q.at)))
                    .unwrap_or_else(|| "持仓文件快照".into())
            ),
            format!(
                "报价日昨收    {}      今日涨跌 {}",
                self.quote
                    .map(|q| price(q.prev))
                    .unwrap_or_else(|| EMPTY.into()),
                pct(self.movement)
            ),
            format!("今日持仓盈亏估算    {}", signed(self.day)),
            format!(
                "券商摊薄成本估算    {} 元 / 股或份",
                price((p.value - p.floating) / p.shares as i128)
            ),
            format!(
                "券商浮动盈亏估算    {} 元",
                signed(Some(self.value - p.value + p.floating))
            ),
        ];
        if let (Some(flow), Some(invested)) = (p.flow, p.invested) {
            lines.push(format!(
                "本轮含分红盈亏    {} 元      买入总支出    {} 元",
                signed(Some(self.value + flow)),
                money(invested)
            ));
        }
        if p.provisional {
            lines.push("当日加仓费用为暂估，待正式交割核准。".into());
        }
        lines
    }
}
fn button(c: &mut Canvas, x: f32, y: f32, w: f32, id: &str, text: &str, frame: bool) {
    let p = c.p;
    if frame || c.hover(x, y, w, 28.) {
        c.rect(x, y, w, 28., 7., p.wash, p.line);
    }
    c.text(
        x,
        y,
        w,
        28.,
        text,
        13.,
        if frame { p.accent } else { p.fg },
        false,
        0,
    );
    c.hit(x, y, w, 28., id);
}
impl Page {
    pub(super) fn render(&self, c: &mut Canvas, w: f32, h: f32, tile: bool) {
        let p = c.p;
        let now = util::now();
        let book = self
            .book
            .as_ref()
            .filter(|b| !self.hidden && !b.items.is_empty());
        let toolbar = if tile { 6. } else { 14. };
        c.text(
            19.,
            toolbar - 3.,
            90.,
            34.,
            "我的持仓",
            if tile { 16. } else { 18. },
            p.fg,
            true,
            -1,
        );
        button(
            c,
            w - if !tile {
                223.
            } else if self.hidden {
                70.
            } else {
                197.
            },
            toolbar,
            50.,
            "mask",
            if self.hidden { "显示" } else { "隐藏" },
            false,
        );
        if !self.hidden {
            if tile {
                button(c, w - 70., toolbar, 52., "expand", "展开", true);
            } else {
                button(c, w - 170., toolbar, 78., "sync", "同步来源", false);
            }
            button(
                c,
                w - if tile { 145. } else { 89. },
                toolbar,
                71.,
                "refresh",
                if self.busy.is_some() {
                    "更新中…"
                } else {
                    "刷新行情"
                },
                !tile,
            );
        }
        let footer = if tile { 26. } else { 50. };
        if !tile {
            c.rect(2., h - footer, w - 4., footer - 2., 0., p.wash, 0);
            button(c, w - 90., h - 40., 79., "help", "口径说明", false);
        }
        c.line(2., h - footer, w - 2., h - footer, p.line, 1.);
        if let Some(b) = book {
            c.text(
                if tile { 91. } else { 98. },
                toolbar,
                if tile { 100. } else { 40. },
                30.,
                if tile {
                    format!("{} 只  ·  估算", b.items.len())
                } else {
                    format!("{} 只", b.items.len())
                },
                12.,
                p.muted,
                false,
                -1,
            );
            if b.items.iter().any(|p| p.flow.is_some()) {
                button(
                    c,
                    if tile { 191. } else { 139. },
                    toolbar + 1.,
                    88.,
                    "basis",
                    if self.round {
                        "本轮口径 ⇄"
                    } else {
                        "券商口径 ⇄"
                    },
                    true,
                );
            }
            let mut rows: Vec<_> = b
                .items
                .iter()
                .map(|item| {
                    Row::new(
                        item,
                        self.prices.get(&item.symbol()).copied(),
                        self.round,
                        now,
                    )
                })
                .collect();
            let total = rows.iter().map(|r| r.value).sum::<i128>();
            let profit = rows.iter().map(|r| r.profit).sum::<Option<i128>>();
            let cost = rows.iter().map(|r| r.cost).sum::<Option<i128>>();
            let today = rows.iter().map(|r| r.day).sum::<Option<i128>>();
            let days = rows
                .iter()
                .filter_map(|r| r.days)
                .max()
                .map(|n| format!("{n} 天"))
                .unwrap_or_else(|| EMPTY.into());
            let val = [
                money(total),
                signed(today),
                signed(profit),
                pct(ratio(profit, cost)),
                days,
            ];
            let labels = [
                "持仓市值  ·  元",
                "今日盈亏  ·  估算",
                if self.round {
                    "本轮盈亏  ·  估算"
                } else {
                    "浮动盈亏  ·  估算"
                },
                "持仓收益率",
                "最长持有",
            ];
            let colors = [p.fg, ink(c, today), ink(c, profit), ink(c, profit), p.fg];
            if tile {
                let names = [
                    "市值",
                    "今日盈亏",
                    if self.round {
                        "本轮盈亏"
                    } else {
                        "浮动盈亏"
                    },
                ];
                let unit = (w - 32.) / 3.;
                c.rect(16., 39., w - 32., 32., 7., p.wash, 0);
                for (i, name) in names.iter().enumerate() {
                    let x = 16. + i as f32 * unit;
                    let caption = if i == 0 { 36. } else { 60. };
                    let size = unit - caption - 21.;
                    if i > 0 {
                        c.line(x, 46., x, 64., p.line, 1.);
                    }
                    c.text(x + 10., 39., caption, 32., name, 12., p.muted, false, -1);
                    c.text(
                        x + 10. + caption,
                        39.,
                        size,
                        32.,
                        &val[i],
                        (size / (val[i].len() as f32 * 0.57)).clamp(10., 15.),
                        colors[i],
                        true,
                        1,
                    );
                }
            } else {
                c.rect(16., 50., w - 32., 75., 11., p.wash, p.line);
                let width = w - 65.;
                for (j, frac) in [0., 0.236, 0.445, 0.682, 0.865].iter().enumerate() {
                    let left = 32. + frac * width;
                    let size = width * [0.23, 0.20, 0.23, 0.18, 0.135][j];
                    c.text(left, 64., size, 20., labels[j], 12., p.muted, false, -1);
                    c.text(
                        left,
                        82.,
                        size,
                        27.,
                        &val[j],
                        (size / (val[j].len() as f32 * 0.55)).clamp(12., 18.),
                        colors[j],
                        true,
                        -1,
                    );
                }
            }
            let heading = self.indices(c, w, if tile { 71. } else { 126. });
            let header_h = if tile { 23. } else { 33. };
            let mut x = 23.;
            let mut cols = [104., 62., 60., 74., 85., 87., 94., 73., 59.];
            if tile && w < 795. {
                cols = [108., 0., 64., 76., 0., 103., 111., 76., 59.];
                if w >= 715. {
                    cols[4] = 90.;
                }
            }
            let weight = cols.iter().sum::<f32>();
            let titles = [
                "证券",
                "持股",
                "现价",
                "今涨跌",
                "市值",
                "今日盈亏",
                "持仓盈亏",
                "收益率",
                "持有",
            ];
            for (i, k) in cols.iter().enumerate() {
                if *k == 0. {
                    continue;
                }
                let width = (w - 42.) * k / weight;
                let active = self.sort == i;
                let arrow = if !active {
                    ""
                } else if self.descending {
                    " ↓"
                } else {
                    " ↑"
                };
                c.text(
                    x,
                    heading,
                    width - 5.,
                    header_h,
                    format!("{}{arrow}", titles[i]),
                    12.,
                    if active { p.accent } else { p.muted },
                    false,
                    if i == 0 { -1 } else { 1 },
                );
                c.hit(x, heading, width, header_h, format!("sort:{i}"));
                x += width;
            }
            rows.sort_by(|a, b| {
                let order = if self.sort == 0 {
                    a.item.code.cmp(&b.item.code)
                } else {
                    match (a.key(self.sort), b.key(self.sort)) {
                        (None, Some(_)) => return Ordering::Greater,
                        (Some(_), None) => return Ordering::Less,
                        (Some(a), Some(b)) => a.total_cmp(&b),
                        _ => Ordering::Equal,
                    }
                };
                if self.descending {
                    order.reverse()
                } else {
                    order
                }
            });
            let top = heading + header_h + 1.;
            let available = (h - footer - 2. - top).max(34.);
            let (count, rh) = if tile {
                let count = rows.len().min((available / 21.).floor() as usize).max(1);
                (count, (available / count as f32).min(34.))
            } else {
                let rh = (available / rows.len() as f32).floor().clamp(34., 42.);
                ((available / rh).floor() as usize, rh)
            };
            let max = rows.len().saturating_sub(count);
            self.max_scroll.set(max);
            let offset = self.offset.min(max);
            for (idx, r) in rows.iter().skip(offset).take(count).enumerate() {
                let y = top + idx as f32 * rh;
                let hover = c.hover(19., y, w - 38., rh);
                if hover || (idx + offset) % 2 == 0 {
                    c.rect(
                        19.,
                        y + 1.,
                        w - 38.,
                        rh - 2.,
                        6.,
                        if hover { p.line } else { p.wash },
                        0,
                    );
                }
                c.hit(19., y, w - 38., rh, format!("row:{}", r.item.code));
                let vals = [
                    r.item.name.clone(),
                    integer(r.item.shares as i128),
                    price(r.price),
                    pct(r.movement),
                    money(r.value),
                    signed(r.day),
                    signed(r.profit),
                    pct(r.rate),
                    r.days
                        .map(|v| format!("{v} 天"))
                        .unwrap_or_else(|| EMPTY.into()),
                ];
                let mut left = 23.;
                for (i, k) in cols.iter().enumerate() {
                    if *k == 0. {
                        continue;
                    }
                    let width = (w - 42.) * k / weight;
                    let col = match i {
                        2 if tile && r.quote.is_some_and(|q| midnight(q.at) != midnight(now)) => {
                            p.warn
                        }
                        2 if r.quote.is_none() => p.warn,
                        3 => ink(c, r.change),
                        5 => ink(c, r.day),
                        6 | 7 => ink(c, r.profit),
                        _ => p.fg,
                    };
                    let pair = !tile && (i == 0 || i == 3 && r.change.is_some());
                    let align = if i == 0 { -1 } else { 1 };
                    let font = if i == 0 {
                        13.
                    } else {
                        ((width - 5.) / (vals[i].len().max(1) as f32 * 0.56)).clamp(10., 13.)
                    };
                    c.text(
                        left,
                        y - if pair { 6. } else { 0. },
                        width - 5.,
                        rh,
                        &vals[i],
                        font,
                        col,
                        false,
                        align,
                    );
                    if pair {
                        let sub = if i == 0 {
                            format!(
                                "{}{}",
                                r.item.code,
                                if r.quote.is_none() { "  快照" } else { "" }
                            )
                        } else {
                            let v = r.change.unwrap();
                            format!("{}{}", if v > 0 { "+" } else { "" }, price(v))
                        };
                        c.text(
                            left,
                            y + 8.,
                            width - 5.,
                            rh,
                            sub,
                            10.7,
                            if i == 3 {
                                col
                            } else if r.quote.is_none() {
                                p.warn
                            } else {
                                p.muted
                            },
                            false,
                            align,
                        );
                    }
                    left += width;
                }
            }
            if max > 0 {
                let bar = (available * count as f32 / rows.len() as f32).max(12.);
                c.rect(
                    w - 13.,
                    top + (available - bar) * offset as f32 / max as f32,
                    5.,
                    bar,
                    2.5,
                    p.line,
                    0,
                );
            }
            let times: Vec<_> = rows.iter().filter_map(|r| r.quote.map(|q| q.at)).collect();
            let age = times
                .iter()
                .min()
                .map(|&t| format!("{} {}", &date(t)[5..].replace('-', "/"), clock(t)))
                .unwrap_or_default();
            let stale = tile
                && times
                    .iter()
                    .any(|&t| midnight(t) != midnight(now) || (in_session(now) && now - t > 300));
            let status = if !self.warning.is_empty() {
                format!("{}  ·  已暂停估值，保留上次持仓快照", self.warning)
            } else if tile {
                let source = if self.sample {
                    "模拟持仓"
                } else {
                    "腾讯行情"
                };
                let state = if times.len() < rows.len() {
                    "含快照"
                } else if stale {
                    "报价较早"
                } else if in_session(now) {
                    "盘中轮询"
                } else {
                    "非即时"
                };
                format!(
                    "{source}  ·  {}/{} 只报价  {age}    {state}  {}     持仓  {}",
                    times.len(),
                    rows.len(),
                    self.error,
                    b.asof
                )
            } else {
                format!(
                    "腾讯行情  ·  {}/{} 只报价    {}   {}    {}",
                    times.len(),
                    rows.len(),
                    age,
                    if in_session(now) {
                        "盘中轮询"
                    } else {
                        "非即时  ·  盘外降频"
                    },
                    self.error
                )
            };
            c.text(
                19.,
                h - footer + if tile { 2. } else { 4. },
                w - if tile { 38. } else { 125. },
                20.,
                status,
                12.,
                if !self.warning.is_empty()
                    || !self.error.is_empty()
                    || !in_session(now)
                    || stale
                    || (tile && times.len() < rows.len())
                {
                    p.warn
                } else {
                    p.accent
                },
                false,
                -1,
            );
            if !tile {
                c.text(
                    19.,
                    h - 27.,
                    w - 125.,
                    20.,
                    format!(
                        "持仓  ·  {}  {}    仅跟踪本地文件，成交后请更新来源",
                        b.asof, b.kind
                    ),
                    11.8,
                    p.muted,
                    false,
                    -1,
                );
            }
            if let Some(r) = rows
                .iter()
                .find(|r| Some(&r.item.code) == self.detail.as_ref())
            {
                dialog(
                    c,
                    w,
                    h,
                    &format!("{}    {}", r.item.name, r.item.code),
                    r.details(total),
                    false,
                );
            }
        } else {
            let note = if self.hidden {
                "持仓已隐藏"
            } else if self.busy.is_some() {
                "正在核对持仓…"
            } else if !self.warning.is_empty() {
                &self.warning
            } else if self.book.is_some() {
                "当前空仓  ·  继续跟踪来源文件"
            } else {
                "关联本机复盘或完整资金股份表"
            };
            c.text(
                20.,
                h / 2. - 44.,
                w - 40.,
                34.,
                note,
                15.,
                p.muted,
                false,
                0,
            );
            if self.busy.is_none() {
                button(
                    c,
                    w / 2. - 65.,
                    h / 2. + 4.,
                    130.,
                    if self.hidden { "mask" } else { "sync" },
                    if self.hidden {
                        "显示持仓"
                    } else {
                        "选择持仓来源"
                    },
                    true,
                );
            }
        }
        // A background import may finish after the user hides the page.
        if self.hidden {
            return;
        }
        if let Some(b) = &self.candidate {
            dialog(
                c,
                w,
                h,
                "切换持仓来源",
                vec![
                    format!("识别到 {} 只证券    {}  {}", b.items.len(), b.kind, b.asof),
                    b.path.clone(),
                    "确认后跟踪该文件，查询腾讯行情时只发送证券代码。".into(),
                ],
                true,
            );
        } else if let Some(msg) = self.detail.as_deref() {
            if let Some(err) = msg.strip_prefix('!') {
                dialog(c, w, h, "未切换持仓来源", vec![err.into()], false);
            }
            if msg == "help" {
                dialog(c,w,h,"持仓与报价",[
                    "大盘指数按报价日相对昨收计算，指数不计入持仓估值。",
                    "今涨跌上行是相对昨收的涨跌幅，下行是每股或每份涨跌额。",
                    "今日盈亏按昨持股与已知成交净额估算，不含已清仓品种。",
                    "缺少业务日期、昨收或成交依据时，不汇总部分数据。",
                    "成交后请覆盖原文件，来源异常时暂停估值。",
                    "腾讯行情按北京时间在交易时段每 15 秒尝试更新，报价可能延迟。",
                    "券商口径以导出浮盈亏加上市值变动估算，本轮口径包含买卖及红利等净现金流。",
                    "持有天数按本轮首次买入至今的自然日差计算，点击列名排序或点击证券查看明细。"
                ].iter().map(|s|s.to_string()).collect(),false);
            }
        }
    }
    fn indices(&self, c: &mut Canvas, w: f32, y: f32) -> f32 {
        let p = c.p;
        let width = (w - 120.) / 4.;
        let mut hover = None;
        let compact = w < 940.;
        let height = if compact { 48. } else { 40. };
        for i in 0..4 {
            let x = 18. + width * i as f32;
            let q = self.prices.get(INDEX[i]);
            let color = ink(c, q.map(|v| v.price - v.prev));
            let value = q.map(|q| money(q.price)).unwrap_or_else(|| EMPTY.into());
            let percentage = pct(q.and_then(|q| ratio(Some(q.price - q.prev), Some(q.prev))));
            if compact {
                c.text(x, y + 7., width, 16., NAME[i], 12., p.muted, false, 0);
                c.text(
                    x,
                    y + 22.,
                    width,
                    19.,
                    format!("{value}  {percentage}"),
                    12.,
                    color,
                    false,
                    0,
                );
            } else {
                let l = x + (width - 210.) / 2.;
                c.text(l, y + 2., 65., 38., NAME[i], 12.5, p.muted, false, 1);
                c.text(l + 69., y + 2., 77., 38., value, 14.5, color, true, 0);
                c.text(
                    l + 149.,
                    y + 3.,
                    67.,
                    38.,
                    percentage,
                    12.,
                    color,
                    false,
                    -1,
                );
            }
            c.line(x + width, y + 8., x + width, y + height - 5., p.line, 1.);
            if c.hover_x(x, y, width, height) {
                hover = Some((i, q));
            }
        }
        let oldest = INDEX
            .iter()
            .filter_map(|s| self.prices.get(*s).map(|v| v.at))
            .min();
        c.text(
            w - 99.,
            y + 4.,
            80.,
            17.,
            oldest
                .map(|t| format!("{} 指数", date(t)[5..].replace('-', "/")))
                .unwrap_or_else(|| "大盘指数".into()),
            11.,
            p.muted,
            false,
            1,
        );
        c.text(
            w - 99.,
            y + 20.,
            80.,
            17.,
            oldest.map(clock).unwrap_or_else(|| "暂无报价".into()),
            11.,
            p.muted,
            false,
            1,
        );
        c.line(18., y + height, w - 18., y + height, p.line, 0.7);
        if let Some((i, Some(q))) = hover {
            let text = format!(
                "{}    {} {}    昨收 {}    涨跌 {} 点",
                NAME[i],
                date(q.at),
                clock(q.at),
                money(q.prev),
                signed(Some(q.price - q.prev))
            );
            let l = (c.mx - 200.).clamp(10., (w - 445.).max(10.));
            c.rect(l, y - 32., 435., 32., 7., p.bg, p.line);
            c.text(l, y - 32., 435., 32., text, 12., p.fg, false, 0);
        }
        y + height
    }
}
fn dialog(c: &mut Canvas, w: f32, h: f32, title: &str, lines: Vec<String>, confirm: bool) {
    c.rect(0., 0., w, h, 12., 0x8c030916, 0);
    c.hit(0., 0., w, h, "modal");
    let width = (w - 64.).min(606.);
    let height = (118. + lines.len() as f32 * 28.).min(h - 30.);
    let x = (w - width) / 2.;
    let y = (h - height) / 2.;
    c.rect(x, y, width, height, 13., c.p.bg, c.p.line);
    c.panel(x, y, width, height);
    c.text(
        x + 23.,
        y + 13.,
        width - 46.,
        31.,
        title,
        17.,
        c.p.fg,
        true,
        -1,
    );
    // Ten detail lines and the close button fit even on a 330-unit tile.
    let pitch = ((height - 100.) / lines.len().max(1) as f32).min(28.);
    for (n, text) in lines.iter().enumerate() {
        c.text(
            x + 23.,
            y + 51. + n as f32 * pitch,
            width - 46.,
            pitch.min(26.),
            text,
            13.,
            c.p.fg,
            false,
            -1,
        );
    }
    if confirm {
        button(
            c,
            x + width - 210.,
            y + height - 47.,
            100.,
            "confirm",
            "确认切换",
            true,
        );
    }
    button(
        c,
        x + width - 95.,
        y + height - 47.,
        75.,
        "dismiss",
        if confirm { "取消" } else { "关闭" },
        !confirm,
    );
}
