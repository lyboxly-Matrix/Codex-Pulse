//! Native weather page. Keep all I/O off the paint and event threads.
mod dialogs;
mod forecast;
mod labels;
mod render;

use crate::football::{self, wind, Advice, Agreement, Hour, Match, Reason};
use crate::ui::{Canvas, Theme};
use crate::util;
use forecast::{City, Forecast, Record, LABELS};
use labels::*;
use std::cell::Cell;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

const PHOTOS: [&str; 5] = [
    "Taihu.jpg",
    "Bridge.jpg",
    "Canal.jpg",
    "Buns.jpg",
    "Theatre.jpg",
];
const TITLES: [&str; 5] = [
    "太湖烟波",
    "鼋头渚春樱",
    "清名桥夜色",
    "无锡小笼馒头",
    "无锡大剧院",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialog {
    None,
    City,
    Heart,
    Comparison,
    Rules,
}

enum Update {
    Cache(Option<Record>, String),
    Network(City, Option<(Record, bool)>),
}

pub struct Page {
    record: Option<Record>,
    city: City,
    worker: Option<Receiver<Update>>,
    search: Option<Receiver<Result<Vec<City>, String>>>,
    prefs: Option<Sender<String>>,
    status: String,
    now: i64,
    due: i64,
    offline: bool,
    active: bool,
    initialized: bool,
    query: String,
    cities: Vec<City>,
    search_info: String,
    dialog: Dialog,
    day: usize,
    first: usize,
    chosen: Option<usize>,
    following: bool,
    photo: usize,
    paused: bool,
    next_photo: i64,
    jade: Cell<bool>,
    art: Cell<bool>,
    fixture: bool,
}

// One consistent snapshot for labels, recommendations and each open dialog.
struct View<'a> {
    r: &'a Record,
    f: &'a Forecast,
    ok: bool,
    day: usize,
    first: usize,
    chosen: Option<usize>,
    now: i64,
    unavailable: Option<&'static str>,
    best: [Option<Match>; 7],
    game: Option<Match>,
}

impl View<'_> {
    fn manual_slot(&self, i: usize) -> String {
        let start = self.f.midnight + i as i64 * 3600;
        let label = match self.now - start {
            _ if !self.ok => "预报",
            age if age <= 0 => "开球",
            1..=3599 => "本小时",
            _ => "预报回看",
        };
        format!("{label} {}", time_range(i))
    }
    fn slot(&self) -> Option<String> {
        self.chosen
            .map(|i| self.manual_slot(i))
            .or_else(|| self.game.map(|g| time_range(g.start as usize)))
    }
    fn label(&self, i: usize) -> String {
        let display = self.f.local(self.f.midnight) + i as i64 * 86400;
        if !self.ok {
            let (_, month, day, ..) = util::date(display);
            return format!("{month}/{day}");
        }
        match i {
            0 => "今天".into(),
            1 => "明天".into(),
            _ => weekday(display).into(),
        }
    }
    fn advice(&self) -> (&'static str, &'static str) {
        if let Some(reason) = self.unavailable {
            return ("查看运动前注意事项", reason);
        }
        if !self.ok {
            return (
                "查看运动前注意事项",
                "暂无有效预报，无法判断场次的冷热影响。",
            );
        }
        self.game.map(|g| advice(g.advice)).unwrap_or((
            "查看运动前注意事项",
            "自动推荐时段已结束，可手动点选后续整点。",
        ))
    }
}
impl Page {
    pub fn new() -> Self {
        let fixture = util::sample();
        let fresh = fixture && std::env::args().any(|s| s == "--sample-fresh");
        let rec = fixture.then(|| forecast::sample(fresh));
        let now = rec
            .as_ref()
            .map(|r| r.data().timestamp)
            .unwrap_or_else(util::now);
        let mut page = Self {
            record: rec,
            city: City::wuxi(),
            worker: None,
            search: None,
            prefs: None,
            status: if fixture {
                "模拟预报".into()
            } else {
                "正在读取预报…".into()
            },
            now,
            due: 0,
            offline: !fresh,
            active: false,
            initialized: fixture,
            query: String::new(),
            cities: Vec::new(),
            search_info: String::new(),
            dialog: Dialog::None,
            day: 0,
            first: 0,
            chosen: None,
            following: true,
            photo: 0,
            paused: fixture,
            next_photo: now + 60,
            jade: Cell::new(false),
            art: Cell::new(false),
            fixture,
        };
        if fixture {
            page.choose_day(6);
        }
        page
    }
    pub fn input(&self) -> bool {
        self.dialog == Dialog::City
    }
    fn view(&self) -> Option<View<'_>> {
        let r = self.record.as_ref()?;
        let f = r.data();
        let ok = !self.offline && r.fresh(self.now);
        let elapsed = (self.now - f.midnight).max(0);
        // Round up for recommendations only. A click refers to the printed
        // hour, even if that hour has begun or the user paged back.
        let next = ((elapsed + 3599) / 3600) as usize;
        let max = f.hours.len() - 12;
        let first = if self.following {
            (elapsed / 3600) as usize
        } else {
            self.first
        }
        .min(max);
        // Every visible column can be inspected, even when the forecast
        // cannot support a full match. Only automatic picks have a curfew.
        let chosen = self.chosen.filter(|i| (first..first + 12).contains(i));
        let day = chosen
            .map(|i| i / 24)
            .unwrap_or(if self.following { first / 24 } else { self.day })
            .min(f.days.len() - 1);
        let mut best = [None; 7];
        if ok {
            for (i, slot) in best.iter_mut().take(f.days.len()).enumerate() {
                *slot = football::best(&r.grid, f.hours.len(), i, next);
            }
        }
        let (game, unavailable) = match chosen {
            None => (best[day], None),
            Some(_) if !ok => (None, Some("预报已过期或离线，请刷新后再查看。")),
            Some(i) if i + 2 >= f.hours.len() => {
                (None, Some("缺少次日逐时预报，无法评估完整的 90 分钟。"))
            }
            Some(i) => (Some(football::at(&r.grid, f.hours.len(), i)), None),
        };
        Some(View {
            r,
            f,
            ok,
            day,
            first,
            chosen,
            now: self.now,
            unavailable,
            best,
            game,
        })
    }
    fn load(&mut self, city: City) {
        if self.worker.is_some() || self.fixture {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.status = format!("正在更新{}天气…", city.name);
        self.worker = Some(rx);
        thread::spawn(move || {
            let response = forecast::fetch(city.clone());
            let _ = tx.send(Update::Network(city, response));
        });
    }
    fn done(&mut self, response: Update) {
        match response {
            Update::Cache(cache, prefs) => {
                self.photo = PHOTOS
                    .iter()
                    .position(|name| {
                        name.trim_end_matches(".jpg") == prefs.split('|').next().unwrap_or("")
                    })
                    .unwrap_or(0);
                self.paused = prefs.trim_end().ends_with("|paused");
                if let Some(record) = cache {
                    self.city = record.city.clone();
                    self.record = Some(record);
                    self.status = "本地缓存".into();
                }
            }
            Update::Network(city, Some((record, saved))) => {
                let changed = self.city != city
                    || self
                        .record
                        .as_ref()
                        .is_none_or(|last| last.data().midnight != record.data().midnight);
                self.city = city;
                self.record = Some(record);
                if changed {
                    self.follow_now();
                }
                self.offline = false;
                self.due = self.now + 900;
                self.status = if saved {
                    String::new()
                } else {
                    "未能保存缓存".into()
                };
            }
            Update::Network(city, None) => {
                self.due = self.now + 180;
                self.status = if city == self.city {
                    self.offline = true;
                    format!(
                        "{}暂无有效预报，{}",
                        city.name,
                        if self.record.is_some() {
                            "显示缓存"
                        } else {
                            "请点击刷新"
                        }
                    )
                } else {
                    format!("{}更新失败，仍显示{}", city.name, self.city.name)
                };
            }
        }
    }
    pub fn tick(&mut self, active: bool) {
        if !self.fixture {
            self.now = util::now();
        }
        if self.active != active {
            self.next_photo = self.now + 60;
            self.active = active;
            if !active {
                self.dismiss()
            }
        }
        if let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok(result) => {
                    self.worker = None;
                    self.done(result);
                }
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.offline = true;
                    self.due = self.now + 180;
                    self.status = "更新失败，请稍后刷新".into();
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if !active {
            return;
        }
        if !self.initialized {
            self.initialized = true;
            let (tx, rx) = mpsc::channel();
            self.worker = Some(rx);
            thread::spawn(move || {
                let (cache, prefs) = forecast::restore();
                let _ = tx.send(Update::Cache(cache, prefs));
            });
            return;
        }
        if let Some(rx) = &self.search {
            match rx.try_recv() {
                Ok(Ok(cities)) => {
                    self.cities = cities;
                    self.search_info = if self.cities.is_empty() {
                        "没有找到，请试试去掉“市”或输入拼音"
                    } else {
                        "选择城市"
                    }
                    .into();
                    self.search = None;
                }
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                    self.search_info = "城市服务暂不可用，请重试。".into();
                    self.search = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.dialog != Dialog::None {
            return;
        }
        if self.worker.is_none() && !self.fixture && self.now >= self.due {
            self.load(self.city.clone())
        }
        if !self.paused && self.city.is_wuxi() && !self.art.get() && self.now >= self.next_photo {
            self.move_photo(1, false);
        }
    }
    fn save_photo(&mut self) {
        self.next_photo = self.now + 60;
        if self.fixture || self.art.get() {
            return;
        }
        let tx = self.prefs.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<String>();
            thread::spawn(move || {
                for value in rx {
                    forecast::save("gallery.txt", value.as_bytes());
                }
            });
            tx
        });
        let _ = tx.send(format!(
            "{}|{}",
            PHOTOS[self.photo].trim_end_matches(".jpg"),
            if self.paused { "paused" } else { "auto" }
        ));
    }
    fn move_photo(&mut self, delta: i32, manual: bool) {
        let next = self.photo as i32 + delta;
        if self.art.get() {
            self.art.set(false);
            self.photo = if delta > 0 { 0 } else { PHOTOS.len() - 1 }
        } else if self.jade.get() && manual && !(0..PHOTOS.len() as i32).contains(&next) {
            self.art.set(true)
        } else {
            self.photo = next.rem_euclid(PHOTOS.len() as i32) as usize
        }
        self.next_photo = self.now + 60;
        if manual {
            self.save_photo()
        }
    }
    fn dismiss(&mut self) {
        self.search = None;
        self.dialog = Dialog::None;
    }
    fn search_city(&mut self) {
        let q = self.query.trim().to_owned();
        if q.is_empty() || self.search.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.search = Some(rx);
        self.cities.clear();
        self.search_info = "正在查找…".into();
        thread::spawn(move || {
            let _ = tx.send(forecast::lookup(&q));
        });
    }
    fn follow_now(&mut self) {
        self.following = true;
        self.day = 0;
        self.chosen = None;
    }
    fn choose_day(&mut self, day: usize) {
        let Some(v) = self.view() else { return };
        if day >= v.f.days.len() {
            return;
        }
        if (self.now - v.f.midnight).div_euclid(86400) == day as i64 {
            self.follow_now();
            return;
        }
        let offset = v.best[day].map_or(10, |game| {
            (game.start as usize % 24).saturating_sub(4).min(12)
        });
        self.first = day * 24 + offset;
        self.day = day;
        self.chosen = None;
        self.following = false;
    }
    fn shift(&mut self, delta: i32) {
        let Some(v) = self.view() else { return };
        let max = v.f.hours.len() - 12;
        let first = (v.first as i32 + delta).clamp(0, max as i32) as usize;
        let current = ((self.now - v.f.midnight).max(0) / 3600) as usize;
        self.first = first;
        self.following = first == current.min(max);
        self.day = first / 24;
        self.chosen = None;
    }
    pub fn click(&mut self, id: &str) {
        let number = |prefix: &str| id.strip_prefix(prefix)?.parse::<usize>().ok();
        if self.dialog != Dialog::None {
            match id {
                "dismiss" | "__esc" => self.dismiss(),
                "rules" => self.dialog = Dialog::Rules,
                _ if self.input() => {
                    if let Some(text) = id.strip_prefix("__char:") {
                        let room = 50usize.saturating_sub(self.query.chars().count());
                        self.query
                            .extend(text.chars().filter(|ch| !ch.is_control()).take(room));
                    } else if id == "__backspace" {
                        self.query.pop();
                    } else if id == "__enter" || id == "find" {
                        self.search_city();
                    } else if let Some(city) =
                        number("city:").and_then(|i| self.cities.get(i)).cloned()
                    {
                        self.dismiss();
                        self.load(city);
                    }
                }
                _ => {}
            }
            return;
        }
        match id {
            "city" if self.worker.is_none() => {
                self.dialog = Dialog::City;
                self.cities = vec![City::wuxi(), City::shanghai()];
                self.query.clear();
                self.search_info = "常用城市".into();
            }
            "reload" => self.load(self.city.clone()),
            "source" => open_source(),
            "heart" => self.dialog = Dialog::Heart,
            "compare" => {
                self.dialog = if self.record.is_none() {
                    Dialog::Rules
                } else {
                    Dialog::Comparison
                }
            }
            "photo-prev" => self.move_photo(-1, true),
            "photo-next" => self.move_photo(1, true),
            "pause" => {
                self.paused = !self.paused;
                self.save_photo();
            }
            "follow" => self.follow_now(),
            "prev" | "__up" => self.shift(-12),
            "next" | "__down" => self.shift(12),
            _ => {
                if let Some(i) = number("day:") {
                    self.choose_day(i);
                } else if let Some(i) = number("hour:") {
                    if self
                        .view()
                        .is_some_and(|v| (v.first..v.first + 12).contains(&i))
                    {
                        self.chosen = if self.chosen == Some(i) {
                            None
                        } else {
                            Some(i)
                        };
                        self.day = i / 24;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_time(seconds: i64, offset: i64) -> Page {
        let mut page = Page::new();
        let r = forecast::sample(true);
        page.now = r.data().midnight + r.data().offset - offset + seconds;
        page.record = Some(r);
        for f in page.record.as_mut().unwrap().forecasts.iter_mut().flatten() {
            f.midnight += f.offset - offset;
            f.offset = offset;
            f.timestamp = page.now;
        }
        page.offline = false;
        page.follow_now();
        page
    }

    fn evening() -> Page {
        at_time(21 * 3600 + 48 * 60, 28800)
    }

    #[test]
    fn first_column_keeps_its_own_kickoff_until_hour_rollover() {
        for (theme, compact, offset) in [
            (Theme::Abyss, false, 28800),
            (Theme::Koi, true, 19800),
        ] {
            let mut page = at_time(8 * 3600, offset);
            let mut c = Canvas::new(theme, 1.5, -1., -1.);
            if compact {
                page.draw_compact(&mut c, 760., 455.);
            } else {
                page.draw(&mut c, 1174., 668.);
            }
            let cell = c.hits.iter().find(|h| h.id == "hour:8").unwrap();
            for dy in [1., 36., 84., 164.] {
                let hit = c.hits.iter().rev()
                    .find(|h| h.inside(cell.x + cell.w / 2., cell.y + dy)).unwrap();
                assert_eq!(hit.id, "hour:8");
            }
            page.click(&cell.id);
            let eight = page.now;
            for elapsed in [0, 1, 3599] {
                page.now = eight + elapsed;
                let v = page.view().unwrap();
                assert_eq!((v.first, v.chosen, v.game.unwrap().start), (8, Some(8), 8));
                assert_eq!(v.game.unwrap().votes, 3);
                let label = if elapsed == 0 { "开球" } else { "本小时" };
                assert!(strip(&v).0.contains(&format!("{label} 08:00 – 09:30")));
                if elapsed > 0 {
                    assert!(v.best[0].unwrap().start >= 9);
                }
            }
            page.now = eight + 3600;
            let v = page.view().unwrap();
            assert_eq!((v.first, v.chosen), (9, None));
            page.shift(-12);
            page.click("hour:8");
            let v = page.view().unwrap();
            assert_eq!(v.game.unwrap().start, 8);
            assert!(strip(&v).0.contains("预报回看 08:00 – 09:30"));
            page.click("hour:8");
            assert!(page.view().unwrap().chosen.is_none());
        }
    }

    #[test]
    fn midnight_columns_are_clickable_in_both_weather_layouts() {
        for compact in [false, true] {
            let mut page = evening();
            let mut c = Canvas::new(Theme::Abyss, 1.5, -1., -1.);
            if compact {
                page.draw_compact(&mut c, 760., 455.);
            } else {
                page.draw(&mut c, 1174., 668.);
            }
            let cells: Vec<_> = c
                .hits
                .iter()
                .filter(|hit| hit.id.starts_with("hour:"))
                .collect();
            assert_eq!(cells.len(), 12);
            assert!(page.view().unwrap().best[0].is_none());
            for (col, day, range) in [
                (1, 0, "22:00 – 23:30"),
                (2, 0, "23:00 – 次日 00:30"),
                (3, 1, "00:00 – 01:30"),
            ] {
                let hour = 21 + col;
                let cell = cells[col];
                assert_eq!(cell.id, format!("hour:{hour}"));
                for dy in [1., 82., 164.] {
                    let hit = c
                        .hits
                        .iter()
                        .rev()
                        .find(|h| h.inside(cell.x + cell.w / 2., cell.y + dy))
                        .unwrap();
                    assert_eq!(hit.id, cell.id);
                }
                page.click(&cell.id);
                let v = page.view().unwrap();
                assert_eq!(
                    (v.day, v.chosen, v.game.unwrap().start),
                    (day, Some(hour), hour as i32)
                );
                assert!(v.slot().unwrap().ends_with(range));
                assert!(strip(&v).0.contains(range));
                assert_eq!(v.game.unwrap().votes, 3);
            }
            page.click("hour:24");
            assert!(page.view().unwrap().chosen.is_none());
        }
    }

    #[test]
    fn unavailable_slots_never_fall_back_to_another_match() {
        let mut page = evening();
        page.click("hour:21");
        assert!(strip(&page.view().unwrap()).0.contains("本小时 21:00"));
        page.offline = true;
        page.click("hour:23");
        assert!(strip(&page.view().unwrap()).1.contains("离线"));
        page.offline = false;
        page.shift(500);
        for hour in [166, 167] {
            page.click(&format!("hour:{hour}"));
            let v = page.view().unwrap();
            assert!(v.best[6].is_some());
            assert_eq!(v.chosen, Some(hour));
            assert!(v.game.is_none());
            assert!(strip(&v).1.contains("缺少次日"));
        }
        page.click("hour:167");
        assert!(page.view().unwrap().game.is_some());
    }
}

fn open_source() {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            action: *const u16,
            file: *const u16,
            args: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }
    thread::spawn(|| {
        let url = util::wide("https://open-meteo.com/");
        let nil = std::ptr::null();
        unsafe {
            ShellExecuteW(0, nil, url.as_ptr(), nil, nil, 1);
        }
    });
}
