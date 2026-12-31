//! Locally verified holdings and exchange-qualified Tencent quotes. Money
//! stays in millionths of a yuan through valuation; round to cents at output.
use crate::{
    finance::{checked_time, clock, date, date_parts, midnight},
    ui::Canvas,
    util,
};
use std::{collections::HashMap, sync::mpsc, thread};
mod draw;
mod files;
const ONE: i128 = 1_000_000;
const DAY: i64 = 86400;
const INDEX: [&str; 4] = ["sh000001", "sz399001", "sz399006", "sh000300"];
const NAME: [&str; 4] = ["上证指数", "深证成指", "创业板指", "沪深300"];
fn valid_code(s: &str) -> bool {
    s.len() == 6
        && s != "000000"
        && b"01356".contains(&s.as_bytes()[0])
        && s.bytes().all(|b| b.is_ascii_digit())
}
fn amount(s: &str) -> Option<i128> {
    let s = s.trim();
    let sign = if s.starts_with('-') { -1 } else { 1 };
    let body = s.strip_prefix(['-', '+']).unwrap_or(s);
    let (whole, fract) = body.split_once('.').unwrap_or((body, ""));
    if whole.is_empty() || !fract.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if whole.contains(',')
        && whole.split(',').enumerate().any(|(i, p)| {
            if i == 0 {
                p.is_empty() || p.len() > 3
            } else {
                p.len() != 3
            }
        })
    {
        return None;
    }
    let raw = whole.replace(',', "");
    if !raw.bytes().all(|b| b.is_ascii_digit()) || raw.len() > 18 {
        return None;
    }
    let units = raw.parse::<i128>().ok()? * ONE;
    let decimals = format!("{:0<6}", &fract[..fract.len().min(6)])
        .parse::<i128>()
        .ok()?;
    Some(
        sign * (units
            + decimals
            + if fract.as_bytes().get(6).is_some_and(|b| *b >= b'5') {
                1
            } else {
                0
            }),
    )
}
fn ymd(raw: &str) -> Option<i64> {
    let s = raw.trim().trim_matches(['\'', '"', '=']);
    let mut nums = date_parts(s);
    if s.as_bytes()
        .get(..8)
        .is_some_and(|bytes| bytes.iter().all(u8::is_ascii_digit))
    {
        nums = vec![
            s[..4].parse().ok()?,
            s[4..6].parse().ok()?,
            s[6..8].parse().ok()?,
        ];
    }
    if nums.len() < 3 {
        return None;
    }
    let t = checked_time(nums[0], nums[1], nums[2], 0, 0, 0)?;
    (t <= midnight(util::now())).then_some(t)
}
fn cents(n: i128) -> i128 {
    n.signum() * ((n.abs() + 5000) / 10000) * 10000
}
#[derive(Default, Clone)]
struct Position {
    code: String,
    name: String,
    shares: i64,
    value: i128,
    floating: i128,
    opened: Option<i64>,
    session: Option<i64>,
    invested: Option<i128>,
    flow: Option<i128>,
    opening: Option<i64>,
    cash: i128,
    export: Option<i128>,
    last: String,
    provisional: bool,
}
impl Position {
    fn symbol(&self) -> String {
        format!(
            "{}{}",
            if self.code.starts_with(['5', '6']) {
                "sh"
            } else {
                "sz"
            },
            self.code
        )
    }
    fn daily(&self, q: Quote, now: i64) -> Option<i128> {
        let today = midnight(now);
        if q.prev <= 0 || midnight(q.at) != today {
            return None;
        }
        let day = self.session?;
        let qty = self.shares as i128;
        let delta = if today > day {
            (q.price - q.prev) * qty
        } else if today < day || clock(q.at) < self.last {
            return None;
        } else if let Some(export) = self.export {
            export + q.price * qty - self.value
        } else {
            q.price * qty - q.prev * self.opening? as i128 + self.cash
        };
        Some(cents(delta))
    }
}
#[derive(Default, Clone)]
struct Book {
    items: Vec<Position>,
    path: String,
    kind: String,
    asof: String,
    revision: (u64, u64),
    business: Option<i64>,
}
impl Book {
    fn valid(&self) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.items.len() <= 300
            && self.items.iter().all(|p| {
                valid_code(&p.code)
                    && seen.insert(&p.code)
                    && p.shares > 0
                    && p.value >= 0
                    && !p.name.is_empty()
                    && p.name.chars().count() <= 40
                    && p.opened.is_none_or(|t| t <= midnight(util::now()))
            })
    }
    fn same(&self, f: (u64, u64)) -> bool {
        self.revision.0 == f.0 && (self.revision.1 == 0 || self.revision.1 == f.1)
    }
}
#[derive(Clone, Copy)]
struct Quote {
    price: i128,
    prev: i128,
    at: i64,
}
type Prices = HashMap<String, Quote>;
fn parse_tick(row: &str, now: i64) -> Option<(&str, Quote)> {
    let (symbol, rest) = row.trim().strip_prefix("v_")?.split_once("=\"")?;
    let parts: Vec<_> = rest.strip_suffix('"')?.split('~').collect();
    if parts.len() < 31
        || symbol.len() != 8
        || !(symbol.starts_with("sh") || symbol.starts_with("sz"))
        || parts[2] != &symbol[2..]
    {
        return None;
    }
    let price = amount(parts[3])?;
    let prev = amount(parts[4])?;
    let t = parts[30];
    if t.len() != 14
        || !t.bytes().all(|b| b.is_ascii_digit())
        || price <= 0
        || prev < 0
        || price > ONE * 10_000_000
        || prev > ONE * 10_000_000
    {
        return None;
    }
    let at = checked_time(
        t[..4].parse().ok()?,
        t[4..6].parse().ok()?,
        t[6..8].parse().ok()?,
        t[8..10].parse().ok()?,
        t[10..12].parse().ok()?,
        t[12..].parse().ok()?,
    )?;
    if at > now + 300 {
        return None;
    }
    Some((symbol, Quote { price, prev, at }))
}
fn query(book: &Book) -> Result<Prices, String> {
    if !book.valid() {
        return Err("持仓数据不可用".into());
    }
    let mut symbols: Vec<_> = book.items.iter().map(Position::symbol).collect();
    symbols.extend(INDEX.iter().map(|s| s.to_string()));
    let mut prices = Prices::new();
    for batch in symbols.chunks(60) {
        let bytes = util::http(&format!("https://qt.gtimg.cn/q={}", batch.join(",")))
            .map_err(|_| "行情连接失败")?;
        if bytes.len() > 262144 {
            return Err("行情响应异常".into());
        }
        // All fields used below are ASCII. Ignore GBK display-name fields.
        for row in String::from_utf8_lossy(&bytes).split(';') {
            if let Some((code, q)) = parse_tick(row, util::now()) {
                if batch.iter().any(|s| s == code) {
                    prices.insert(code.to_owned(), q);
                }
            }
        }
    }
    Ok(prices)
}
fn in_session(now: i64) -> bool {
    let t = now + 28800;
    let day = (t.div_euclid(DAY) + 3).rem_euclid(7);
    day < 5 && matches!(t.rem_euclid(DAY)/60,555..=691|780..=901)
}
enum Event {
    Loaded(Result<Option<Book>, String>),
    Candidate(Result<Option<Book>, String>),
    Saved(Result<Book, String>),
    Poll(Result<Poll, String>),
}
enum Poll {
    Pending((u64, u64)),
    Updated(Option<Book>, Option<Result<Prices, String>>),
}
fn poll(old: &Book, mut refresh: bool, pending: Option<(u64, u64)>) -> Result<Poll, String> {
    let revision = files::version(&old.path)?;
    if revision.0 < old.revision.0 {
        return Err("文件版本较早".into());
    }
    let mut new = None;
    if !old.same(revision) {
        if util::now() - (revision.0 / 10_000_000) as i64 + 62_135_596_800 < 2 {
            return Err("等待文件写入完成".into());
        }
        let fresh = files::read(&old.path, Some(old))?;
        if fresh.business.is_some() && fresh.business < old.business {
            return Err("业务日期较早".into());
        }
        if fresh.items.len() < old.items.len() && pending != Some(fresh.revision) {
            return Ok(Poll::Pending(fresh.revision));
        }
        new = Some(fresh);
        refresh = true;
    }
    let book = new.as_ref().unwrap_or(old);
    let data = if refresh && !book.items.is_empty() {
        let result = query(book);
        if !book.same(files::version(&book.path)?) {
            return Err("持仓来源已变化".into());
        }
        Some(result)
    } else {
        None
    };
    Ok(Poll::Updated(new, data))
}
pub struct Page {
    book: Option<Book>,
    candidate: Option<Book>,
    pending: Option<(u64, u64)>,
    prices: Prices,
    busy: Option<mpsc::Receiver<Event>>,
    loaded: bool,
    hidden: bool,
    round: bool,
    offset: usize,
    max_scroll: std::cell::Cell<usize>,
    sort: usize,
    descending: bool,
    detail: Option<String>,
    warning: String,
    error: String,
    next: i64,
    check: i64,
    sample: bool,
    last_session: bool,
}
impl Page {
    pub fn new() -> Self {
        let mut page = Self {
            book: None,
            candidate: None,
            pending: None,
            prices: Prices::new(),
            busy: None,
            loaded: false,
            hidden: false,
            round: false,
            offset: 0,
            max_scroll: Default::default(),
            sort: 6,
            descending: false,
            detail: None,
            warning: String::new(),
            error: String::new(),
            next: 0,
            check: 0,
            sample: util::sample(),
            last_session: false,
        };
        if page.sample {
            page.fixture();
        }
        page
    }
    fn fixture(&mut self) {
        let today = midnight(util::now());
        let at = today + 36000;
        let mut book = Book {
            kind: "模拟持仓".into(),
            asof: format!("{} 10:00", date(today)),
            business: Some(today),
            ..Default::default()
        };
        for n in 0..7 {
            let price = (15 + n as i128) * ONE;
            let prev = price + [-3, 19, -29, 6, 8, -15, -4][n] * ONE / 100;
            let shares = (n as i64 + 3) * 100;
            let item = Position {
                code: format!("{:06}", 9100 + n),
                name: format!("模拟证券{}", n + 1),
                shares,
                value: shares as i128 * price,
                floating: [188, -307, -92, 121, 78, -168, 98][n] * ONE,
                opened: Some(today - (8 * n as i64 + 2) * DAY),
                session: Some(today - DAY),
                ..Default::default()
            };
            self.prices.insert(item.symbol(), Quote { price, prev, at });
            book.items.push(item);
        }
        for (j, s) in INDEX.iter().enumerate() {
            self.prices.insert(
                s.to_string(),
                Quote {
                    price: [372022, 1205723, 322015, 415419][j] * 10000,
                    prev: [371888, 1212313, 322322, 412822][j] * 10000,
                    at,
                },
            );
        }
        self.book = Some(book);
        self.loaded = true;
    }
    fn run(&mut self, f: impl FnOnce() -> Event + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.busy = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(f());
        });
    }
    fn set_book(&mut self, book: Book) {
        if !book.items.iter().any(|p| p.flow.is_some()) {
            self.round = false;
        }
        self.book = Some(book);
        self.prices.clear();
        self.offset = 0;
        self.detail = None;
        self.next = 0;
        self.error.clear();
        self.warning.clear();
        self.pending = None;
    }
    fn freeze(&mut self, s: String) {
        self.prices.clear();
        self.warning = s;
        self.next = 0;
        self.detail = None;
    }
    fn update(&mut self, response: Result<Prices, String>) {
        let now = util::now();
        self.last_session = in_session(now);
        let mut accepted = 0;
        let mut indices = 0;
        let book = self.book.as_ref().unwrap();
        let earliest = book.business.or_else(|| ymd(&book.asof)).unwrap_or(0);
        match response {
            Err(e) => self.error = e,
            Ok(quotes) => {
                for (s, q) in quotes {
                    if self.prices.get(&s).is_some_and(|old| old.at > q.at) {
                        continue;
                    }
                    if INDEX.contains(&s.as_str()) {
                        if q.prev <= 0 {
                            continue;
                        }
                        indices += 1;
                    } else {
                        if q.at < earliest {
                            continue;
                        }
                        accepted += 1;
                    }
                    self.prices.insert(s, q);
                }
                if let Some(latest) = INDEX
                    .iter()
                    .filter_map(|s| self.prices.get(*s))
                    .map(|q| midnight(q.at))
                    .max()
                {
                    self.prices
                        .retain(|k, q| !INDEX.contains(&k.as_str()) || q.at >= latest);
                }
                self.error = if accepted == 0 {
                    "未获得更新的报价"
                } else if accepted < book.items.len() {
                    "部分报价缺失"
                } else if indices < 4 {
                    "指数报价不全"
                } else {
                    ""
                }
                .into();
            }
        }
        self.next = now
            + if accepted < book.items.len() {
                60
            } else if self.last_session {
                15
            } else if indices < 4 {
                60
            } else if (11..13).contains(&util::date(now).3) {
                90
            } else {
                900
            };
    }
    pub fn tick(&mut self, active: bool) {
        let now = util::now();
        if let Some(rx) = &self.busy {
            let event = match rx.try_recv() {
                Ok(e) => e,
                Err(mpsc::TryRecvError::Empty) => return,
                _ => {
                    self.warning = "读取中断，请重试".into();
                    self.busy = None;
                    return;
                }
            };
            self.busy = None;
            match event {
                Event::Loaded(r) => {
                    self.loaded = true;
                    match r {
                        Ok(Some(b)) => self.set_book(b),
                        Err(e) => self.warning = e,
                        _ => {}
                    }
                }
                Event::Candidate(r) => match r {
                    Ok(b) => self.candidate = b,
                    Err(e) => self.detail = Some(format!("!{e}")),
                },
                Event::Saved(r) => match r {
                    Ok(b) => self.set_book(b),
                    Err(e) => self.detail = Some(format!("!{e}")),
                },
                Event::Poll(r) => {
                    self.check = now + 5;
                    match r {
                        Err(e) => self.freeze(e),
                        Ok(Poll::Pending(rev)) => {
                            self.pending = Some(rev);
                            self.freeze("正在复核持仓减少".into());
                        }
                        Ok(Poll::Updated(b, q)) => {
                            self.warning.clear();
                            self.pending = None;
                            if let Some(book) = b {
                                self.set_book(book)
                            }
                            if let Some(data) = q {
                                self.update(data)
                            }
                        }
                    }
                }
            }
        }
        if self.sample
            || !active
            || self.hidden
            || self.candidate.is_some()
            || self.detail.is_some()
        {
            return;
        }
        if !self.loaded {
            self.run(|| Event::Loaded(files::restore()));
            return;
        }
        if now >= self.check {
            if let Some(book) = self.book.clone() {
                let due = now >= self.next || in_session(now) && !self.last_session;
                let pending = self.pending;
                self.run(move || Event::Poll(poll(&book, due, pending)));
            }
        }
    }
    pub fn click(&mut self, id: &str) {
        if !self.hidden && (self.detail.is_some() || self.candidate.is_some()) {
            if id == "confirm" {
                if let Some(book) = self.candidate.take() {
                    self.run(move || Event::Saved(files::save_path(&book).map(|_| book)));
                }
            } else if matches!(id, "dismiss" | "__esc" | "__escape") {
                self.detail = None;
                self.candidate = None;
            }
            return;
        }
        if id == "mask" {
            self.hidden = !self.hidden;
            self.check = 0;
            return;
        }
        if self.hidden {
            return;
        }
        match id {
            "help" => self.detail = Some("help".into()),
            "basis" => self.round = !self.round,
            "sync" if self.busy.is_none() && !self.sample => {
                let old = self.book.clone();
                self.run(move || {
                    Event::Candidate(
                        files::choose()
                            .map(|file| {
                                files::read(
                                    &file,
                                    old.as_ref().filter(|b| b.path.eq_ignore_ascii_case(&file)),
                                )
                            })
                            .transpose(),
                    )
                });
            }
            "refresh" if self.busy.is_none() => {
                self.next = 0;
                self.check = 0;
            }
            "__up" => self.offset = self.offset.saturating_sub(3),
            "__down" => self.offset = (self.offset + 3).min(self.max_scroll.get()),
            _ => {
                if let Some(i) = id
                    .strip_prefix("sort:")
                    .and_then(|s| s.parse().ok())
                    .filter(|i: &usize| *i < 9)
                {
                    self.descending = if self.sort == i {
                        !self.descending
                    } else {
                        i != 0
                    };
                    self.sort = i;
                    self.offset = 0;
                }
                if let Some(code) = id.strip_prefix("row:") {
                    self.detail = Some(code.to_owned());
                }
            }
        }
    }
    pub fn draw(&self, c: &mut Canvas, w: f32, h: f32) {
        self.render(c, w, h, false)
    }
    pub fn draw_compact(&self, c: &mut Canvas, w: f32, h: f32) {
        self.render(c, w, h, true)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_amounts_and_today() {
        assert_eq!(amount("-1,102.005").map(cents), Some(-1102010000));
        assert_eq!(amount("1,2"), None);
        let t = midnight(util::now());
        let mut p = Position {
            shares: 100,
            session: Some(t - DAY),
            ..Default::default()
        };
        let q = Quote {
            price: 10 * ONE + 5000,
            prev: 10 * ONE,
            at: t,
        };
        assert_eq!(p.daily(q, t), Some(ONE / 2));
        p.session = Some(t);
        assert_eq!(p.daily(q, t), None);
        p.opening = Some(90);
        p.cash = -100 * ONE;
        assert_eq!(p.daily(q, t), Some(ONE / 2));
        assert_eq!(p.daily(q, t + DAY), None);
    }
    #[test]
    fn hidden_view_defers_late_dialog_until_unmasked() {
        let mut p = Page::new();
        p.click("mask");
        p.detail = Some("!delayed source error".into());
        let mut c = Canvas::new(crate::ui::Theme::Abyss, 1., 0., 0.);
        p.draw(&mut c, 1100., 668.);
        assert!(c.hits.iter().all(|hit| hit.id != "dismiss"));
        p.click("mask");
        assert!(!p.hidden);
        p.click("dismiss");
        assert!(p.detail.is_none());
    }
    #[test]
    fn compact_table_scrolls_and_hides_pending_data() {
        let mut p = Page::new();
        p.fixture();
        let items = &mut p.book.as_mut().unwrap().items;
        for n in 7..17 {
            items.push(Position {
                code: format!("{:06}", 9100 + n),
                ..items[0].clone()
            });
        }
        let draw = |p: &Page| {
            let mut c = Canvas::new(crate::ui::Theme::Abyss, 1., -1., -1.);
            p.draw_compact(&mut c, 620., 330.);
            c.hits
        };
        let hits = draw(&p);
        let rows = hits
            .iter()
            .filter(|hit| hit.id.starts_with("row:"))
            .collect::<Vec<_>>();
        assert!(rows.len() >= 7 && p.max_scroll.get() + rows.len() == 17);
        assert!(hits
            .iter()
            .all(|h| h.x >= 0. && h.x + h.w <= 620. && h.y >= 0. && h.y + h.h <= 330.));
        p.click("__down");
        assert!(!draw(&p).iter().any(|hit| hit.id == rows[0].id));
        p.click(&rows[3].id);
        assert!(draw(&p).iter().any(|hit| hit.id == "dismiss"));
        p.click("dismiss");
        p.click("mask");
        p.candidate = p.book.clone();
        assert!(draw(&p).iter().all(|hit| hit.id == "mask"));
    }
    #[test]
    fn snapshot_is_local() {
        let b=files::decode(br#"{"FileName":"D:\\sample.csv","Revision":1,"Items":[{"Code":"000001","Name":"Test","Shares":100,"Value":1001.12,"Float":-76.92}]}"#).unwrap();
        assert_eq!(b.items[0].symbol(), "sz000001");
        assert_eq!(b.items[0].floating, -76_920_000);
    }
}
