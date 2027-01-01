use crate::{
    inventory::{self, Entry},
    resources::{self, Previous, Report, Row},
    stop,
    ui::Canvas,
    util::*,
};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
#[link(name = "shell32")]
extern "system" {
    fn SHGetFileInfoW(
        path: *const u16,
        attributes: u32,
        info: *mut u64,
        size: u32,
        flags: u32,
    ) -> usize;
}
#[link(name = "user32")]
extern "system" {
    fn DestroyIcon(icon: isize) -> i32;
}
struct Icon(isize);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            if self.0 != 0 {
                DestroyIcon(self.0);
            }
        }
    }
}
fn icons(paths: Vec<String>, tx: Sender<Event>, live: bool) {
    let mut found = HashMap::new();
    for path in paths {
        if path.as_bytes().get(1) != Some(&b':')
            || !path.to_lowercase().ends_with(".exe")
            || found.contains_key(&path)
        {
            continue;
        }
        let mut info = [0u64; 87];
        unsafe {
            if SHGetFileInfoW(wide(&path).as_ptr(), 0, info.as_mut_ptr(), 696, 0x101) != 0 {
                found.insert(path, Icon(info[0] as isize));
            }
        }
    }
    let _ = tx.send(Event::Icons(found, live));
}
fn top(r: &Report, mem: bool) -> Vec<usize> {
    let mut rows: Vec<_> = r
        .apps
        .iter()
        .enumerate()
        .filter(|(_, a)| if mem { a.bytes > 0 } else { a.cpu > 0. })
        .map(|(i, _)| i)
        .collect();
    rows.sort_by(|&a, &b| {
        let (a, b) = (&r.apps[a], &r.apps[b]);
        if mem {
            b.bytes.cmp(&a.bytes)
        } else {
            b.cpu.total_cmp(&a.cpu)
        }
    });
    rows.truncate(5);
    rows
}
fn appname(r: &Row) -> &str {
    match r.name.as_str() {
        "msedge" => "Microsoft Edge",
        "explorer" => "Windows 资源管理器",
        "Taskmgr" => "任务管理器",
        "powershell" | "pwsh" => "PowerShell",
        "chrome" => "Google Chrome",
        "Weixin" => "微信",
        n => n,
    }
}
fn key(r: &Row) -> String {
    // A new child must not silently join an action between mouse down and up.
    use std::fmt::Write;
    let mut id = String::from("end:");
    for (pid, born) in &r.members {
        let _ = write!(&mut id, "{pid}:{born},");
    }
    id
}
fn gb(n: i64) -> f64 {
    n as f64 / 1073741824.
}
fn amount(bytes: i64) -> String {
    if bytes >= 1073741824 {
        format!("{:.2} GB", gb(bytes))
    } else {
        format!("{:.0} MB", gb(bytes) * 1024.)
    }
}
fn percent(v: f64) -> String {
    if v >= 0. {
        format!("{v:.1}%")
    } else {
        "—".into()
    }
}

struct Listing<'a> {
    item: Option<&'a Entry>,
    app: Option<&'a Row>,
    matches: usize,
}

// A process does not necessarily start at login. Treat ambiguous registrations
// as informational rather than exposing a switch for an arbitrary one.
fn listings<'a>(
    apps: &'a [Row],
    items: &'a [Entry],
    filter: usize,
    search: &str,
) -> Vec<Listing<'a>> {
    let query = search.trim().to_lowercase();
    let contains = |s: &str| query.is_empty() || s.to_lowercase().contains(&query);
    let matches = |e: &Entry| {
        contains(&e.name) || contains(&e.path) || contains(&e.note) || contains(&e.source)
    };
    if filter == 3 {
        let mut by_path: HashMap<String, Vec<&Entry>> = HashMap::new();
        for e in items.iter().filter(|e| !e.path.is_empty()) {
            by_path.entry(e.path.to_lowercase()).or_default().push(e);
        }
        return apps
            .iter()
            .filter_map(|r| {
                let records = by_path
                    .get(&r.path.to_lowercase())
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                if !contains(&r.name)
                    && !contains(appname(r))
                    && !contains(&r.path)
                    && !records.iter().any(|e| matches(e))
                {
                    return None;
                }
                let item = match records {
                    [e] => Some(*e),
                    _ => None,
                };
                Some(Listing {
                    item,
                    app: Some(r),
                    matches: records.len(),
                })
            })
            .collect();
    }
    items
        .iter()
        .filter(|e| {
            matches(e)
                && match filter {
                    1 => e.enabled == Some(true),
                    2 => e.enabled == Some(false),
                    _ => true,
                }
        })
        .map(|e| {
            let app = apps
                .iter()
                .find(|r| !e.path.is_empty() && r.path.eq_ignore_ascii_case(&e.path));
            Listing {
                item: Some(e),
                app,
                matches: 1,
            }
        })
        .collect()
}

// GDI+ uses a single-line text format. Keep every character visible, including
// paths with a long file name or CJK directory names, and page very long paths.
fn path_lines(path: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut width = 0;
    for ch in path.chars() {
        let advance = match ch {
            'a'..='l' | 'n'..='v' | 'x'..='z' | '0'..='9' | '\\' | '.' | ' ' => 9,
            _ => 15,
        };
        if width + advance > 512 {
            lines.push(std::mem::take(&mut line));
            width = 0;
        }
        width += advance;
        line.push(ch);
    }
    lines.push(line);
    lines
}

struct Selection {
    app: Row,
    confirm: bool,
    lines: Vec<String>,
    page: usize,
    copied: &'static str,
}
const PATH_ROWS: usize = 7;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_second_samples_use_real_elapsed_time_and_expire() {
        let mut history = History::default();
        let start = Instant::now();
        for i in 0..=120 {
            history.push(start + PERIOD * i, i as f64 / 2.);
        }
        assert_eq!(history.points.len(), 121);
        history.push(start + Duration::from_millis(60505), 90.);
        assert_eq!(
            history.points.front().unwrap().0,
            start + Duration::from_secs(1)
        );
        history.push(start + Duration::from_secs(72), -1.);
        assert!(history.points.is_empty());
    }

    #[test]
    fn rankings_and_actions_follow_current_process_identities() {
        let mut page = Page::new();
        page.report.apps = (1..=8)
            .map(|i| Row {
                cpu: i as f64,
                bytes: 100 - i as i64,
                members: vec![(i, 42)],
                ..Default::default()
            })
            .collect();
        assert_eq!(top(&page.report, false), [7, 6, 5, 4, 3]);
        assert_eq!(top(&page.report, true), [0, 1, 2, 3, 4]);
        let action = key(&page.report.apps[0]);
        page.report.apps[0].members.push((20, 44));
        page.click(&action);
        assert!(page.target.is_none());
        page.click(&key(&page.report.apps[0]));
        assert_eq!(page.target.as_ref().unwrap().app.members.len(), 2);
    }

    #[test]
    fn running_is_not_limited_to_registered_sources() {
        let mut entry = inventory::mock("登录注册", "当前用户", "同步文件", false);
        entry.path = r"D:\Apps\Sync.exe".into();
        let apps = [
            Row {
                path: r"D:\apps\sync.exe".into(),
                name: "sync".into(),
                ..Default::default()
            },
            Row {
                path: r"D:\Other\Sync.exe".into(),
                name: "sync".into(),
                ..Default::default()
            },
        ];
        let items = [entry.clone()];
        let rows = listings(&apps, &items, 3, "");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].item.unwrap().enabled, Some(false));
        assert!(rows[1].item.is_none());
        assert_eq!(listings(&apps, &items, 3, " OTHER ").len(), 1);
        assert!(listings(&apps, &items, 1, "").is_empty());
        assert_eq!(listings(&apps, &items, 2, "").len(), 1);
        let ambiguous = [entry.clone(), entry];
        let rows = listings(&apps, &ambiguous, 3, "同步文件");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].matches, 2);
        assert!(rows[0].item.is_none());
    }

    #[test]
    fn machine_switch_confirms_the_same_visible_registration() {
        let mut page = Page::new();
        let item = inventory::mock("Sync", "所有用户", "同步", true);
        let id = item.control_id();
        page.items = vec![
            inventory::mock("Sync", "当前用户", "同步", true),
            item.clone(),
        ];
        page.click(&id);
        assert!(page.pending.as_ref().is_some_and(|e| e.machine()));
        assert!(!page.working);
        page.click("__esc");
        assert!(page.pending.is_none());

        page.items.reverse();
        page.click(&id);
        assert!(page.pending.is_some());
        page.items[0] = inventory::mock("Sync", "所有用户", "同步", false);
        page.click("confirm-startup");
        assert!(page.pending.is_none() && !page.working);
        assert!(page.msg.contains("已变化"));

        page.items = vec![item.clone(), item];
        page.click(&id);
        assert!(page.pending.is_none() && !page.working);
        page.items.pop();
        page.search = "其他应用".into();
        page.click(&id);
        assert!(page.pending.is_none() && !page.working);
    }

    #[test]
    fn preference_readback_wins_over_old_scan() {
        let mut page = Page::new();
        page.scanning = true;
        page.working = true;
        let mut enabled = false;
        page.tx
            .send(Event::StartupDone(
                "已完成".into(),
                vec![inventory::mock("Demo", "打包应用", "", false)],
                true,
                true,
            ))
            .unwrap();
        page.tx
            .send(Event::Items {
                items: vec![],
                startup: false,
                undo: false,
            })
            .unwrap();
        page.tick(false, &mut enabled);
        assert!(enabled && page.undo && !page.working && !page.scanning);
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].enabled, Some(false));
        assert_eq!(page.scan, 0);
    }
    #[test]
    fn pending_scan_cannot_revert_a_manual_startup_change() {
        let mut page = Page::new();
        let mut enabled = true;
        page.scanning = true;
        page.scan = i64::MAX;
        let reply = || Event::Items {
            items: vec![],
            startup: false,
            undo: false,
        };
        page.tx.send(reply()).unwrap();
        page.invalidate_startup();
        page.tick(false, &mut enabled);
        assert!(enabled);
        assert!(!page.scanning);
        assert_eq!(page.scan, 0);

        // A later scan can still pick up changes made in Windows Settings.
        page.scanning = true;
        page.scan = i64::MAX;
        page.tx.send(reply()).unwrap();
        page.tick(false, &mut enabled);
        assert!(!enabled);
        page.tick(false, &mut enabled);
        assert_eq!(page.scan, i64::MAX);
    }

    #[test]
    fn long_executable_paths_keep_every_character() {
        let path = format!(
            "D:\\{}Monitor.exe",
            "应用程序\\ABC01234\\测试目录\\".repeat(40)
        );
        let lines = path_lines(&path);
        assert!(lines.len() > PATH_ROWS);
        assert_eq!(lines.concat(), path);
    }
}
const PERIOD: Duration = Duration::from_millis(500);
const WINDOW: Duration = Duration::from_secs(60);

struct Sample {
    at: Instant,
    wall: i64,
    report: Report,
    ranks: [Vec<usize>; 2],
}
#[derive(Default)]
struct Slot {
    active: bool,
    latest: Option<Result<Sample, u32>>,
}
struct Sampler {
    slot: Arc<Mutex<Slot>>,
    wake: mpsc::SyncSender<()>,
}
impl Sampler {
    fn new(window: isize) -> Self {
        let (wake, rx) = mpsc::sync_channel(1);
        let slot = Arc::new(Mutex::new(Slot::default()));
        let shared = slot.clone();
        thread::spawn(move || {
            let mut prior = Previous::default();
            let mut due: Option<Instant> = None;
            loop {
                // No timer or process enumeration while the page is hidden.
                match due {
                    Some(t) => match rx.recv_timeout(t.saturating_duration_since(Instant::now())) {
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        _ => {}
                    },
                    None if rx.recv().is_err() => break,
                    None => {}
                }
                if !shared.lock().unwrap().active {
                    due = None;
                    continue;
                }
                let at = Instant::now();
                let wall = now();
                let result = resources::frame(&prior).map(|(next, mut report)| {
                    prior = next;
                    report
                        .apps
                        .sort_by_cached_key(|r| (r.name.to_lowercase(), r.path.to_lowercase()));
                    for row in &mut report.apps {
                        row.members.sort_unstable();
                    }
                    let ranks = [top(&report, false), top(&report, true)];
                    Sample {
                        at,
                        wall,
                        report,
                        ranks,
                    }
                });
                // Never queue a backlog of stale frames or paint messages.
                let notify = {
                    let mut slot = shared.lock().unwrap();
                    slot.active && slot.latest.replace(result).is_none()
                };
                if notify {
                    crate::notify_resources(window);
                }
                // Count capture time in the period. Skip missed deadlines.
                let next = at + PERIOD;
                let done = Instant::now();
                due = Some(if next > done { next } else { done + PERIOD });
            }
        });
        Self { slot, wake }
    }
    fn take(&self, active: bool) -> Option<Result<Sample, u32>> {
        let mut slot = self.slot.lock().unwrap();
        if slot.active != active {
            slot.active = active;
            let _ = self.wake.try_send(());
        }
        slot.latest.take().filter(|_| active)
    }
}

#[derive(Default)]
struct History {
    points: VecDeque<(Instant, f64)>,
}
impl History {
    fn push(&mut self, at: Instant, v: f64) {
        if self
            .points
            .back()
            .is_some_and(|p| at.duration_since(p.0) > Duration::from_secs(10))
        {
            self.points.clear();
        }
        while self
            .points
            .front()
            .is_some_and(|p| at.duration_since(p.0) > WINDOW)
        {
            self.points.pop_front();
        }
        if v >= 0. && v.is_finite() {
            self.points.push_back((at, v));
        }
    }
}
enum Event {
    Items {
        items: Vec<Entry>,
        startup: bool,
        undo: bool,
    },
    Icons(HashMap<String, Icon>, bool),
    Done(String),
    StartupDone(String, Vec<Entry>, bool, bool),
}
pub struct Page {
    tx: Sender<Event>,
    rx: Receiver<Event>,
    pub(super) window: isize,
    sampler: Option<Sampler>,
    report: Report,
    ranks: [Vec<usize>; 2],
    history: [History; 2],
    items: Vec<Entry>,
    images: HashMap<String, Icon>,
    fetching_icons: bool,
    missed_icons: HashSet<String>,
    scan: i64,
    last: i64,
    scanning: bool,
    working: bool,
    search: String,
    typing: bool,
    filter: usize,
    offset: usize,
    limit: Cell<usize>,
    target: Option<Selection>,
    pending: Option<Entry>,
    msg: String,
    undo: bool,
}
impl Page {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let mut s = Self {
            tx,
            rx,
            window: 0,
            sampler: None,
            report: Default::default(),
            ranks: Default::default(),
            history: Default::default(),
            items: vec![],
            images: HashMap::new(),
            fetching_icons: false,
            missed_icons: Default::default(),
            scan: 0,
            last: 0,
            scanning: false,
            working: false,
            search: String::new(),
            typing: false,
            filter: 0,
            offset: 0,
            limit: Cell::new(0),
            target: None,
            pending: None,
            msg: if std::env::var_os("CODEX_PULSE_HOME").is_some() {
                "隔离模式 · 不改动 Windows 启动项".into()
            } else {
                String::new()
            },
            undo: false,
        };
        if sample() {
            s.report.total = 32 << 30;
            s.report.used = 17609365913;
            s.report.cpu = 3.8;
            s.last = now();
            let end = Instant::now();
            for i in 0..31 {
                let at = end - Duration::from_secs(60 - i * 2);
                s.history[0].push(
                    at,
                    [3.2, 3.7, 3.1, 4., 3.2, 3., 4.7, 3.1, 3.2, 4., 3., 10.4][i as usize % 12],
                );
                s.history[1].push(at, 51.2 + (i as f64 / 8.).sin() * 0.25);
            }
            for (i, (n, note, mb)) in [
                ("msedge", "浏览网页", 1310),
                ("explorer", "管理文件、桌面和任务栏", 420),
                ("Windows Terminal", "终端应用", 470),
                ("pwsh", "命令行和脚本环境", 684),
                ("Taskmgr", "查看进程和系统性能", 190),
                ("Codex Pulse", "监测网络、天气与系统资源", 56),
                ("OneDrive", "同步文件", 148),
            ]
            .iter()
            .enumerate()
            {
                let source = match i {
                    0 => "所有用户",
                    2 => "打包应用",
                    3 => "公共启动项",
                    _ => "当前用户",
                };
                let mut entry = inventory::mock(n, source, note, i < 5);
                entry.path = format!("{n}.exe");
                s.report.apps.push(Row {
                    path: entry.path.clone(),
                    name: n.to_string(),
                    cpu: [1.3, 0.8, 0.5, 0.3, 0.2, 0.1, 0.][i],
                    bytes: mb * 1048576,
                    members: vec![(i as u32, 0); [14, 5, 7, 8, 4, 1, 1][i]],
                    visible: i != 2 && i != 3,
                });
                s.items.push(entry);
            }
            s.ranks = [top(&s.report, false), top(&s.report, true)];
        }
        s
    }
    pub fn allow_close(&self) -> bool {
        !self.working
    }
    pub fn invalidate_startup(&mut self) {
        // Only one inventory scan may be in flight. Keep its slot until the
        // stale reply is discarded, then refresh when the page is visible.
        self.scan = 0;
    }
    fn request_sample(&self) {
        if let Some(sampler) = &self.sampler {
            let _ = sampler.wake.try_send(());
        }
    }
    pub fn sync_samples(&mut self, active: bool) -> bool {
        if active && self.window != 0 && !sample() && self.sampler.is_none() {
            self.sampler = Some(Sampler::new(self.window));
        }
        let Some(result) = self.sampler.as_ref().and_then(|s| s.take(active)) else {
            return false;
        };
        match result {
            Ok(Sample {
                at,
                wall,
                report,
                ranks,
            }) => {
                self.last = wall;
                self.history[0].push(at, report.cpu);
                let mem = if report.total > 0 {
                    100. * report.used as f64 / report.total as f64
                } else {
                    -1.
                };
                self.history[1].push(at, mem);
                self.ranks = ranks;
                self.report = report;
                if self.msg.starts_with("资源采样失败") {
                    self.msg.clear();
                }
                self.fetch_icons();
            }
            Err(e) => {
                self.msg = format!("资源采样失败 · {e}");
                self.last = 0;
                self.ranks = Default::default();
                self.report = Report::default();
            }
        }
        true
    }
    fn fetch_icons(&mut self) {
        if self.fetching_icons {
            return;
        }
        let mut rows: Vec<_> = self
            .ranks
            .iter()
            .flatten()
            .map(|&i| &self.report.apps[i])
            .collect();
        if self.filter == 3 {
            let shown = listings(&self.report.apps, &self.items, 3, &self.search);
            rows.extend(
                shown
                    .into_iter()
                    .skip(self.offset.min(self.limit.get()))
                    .take(20)
                    .filter_map(|e| e.app),
            );
        }
        let paths: Vec<_> = rows
            .into_iter()
            .filter(|r| {
                !self.images.contains_key(&r.path) && self.missed_icons.insert(r.path.clone())
            })
            .map(|r| r.path.clone())
            .collect();
        if !paths.is_empty() {
            self.fetching_icons = true;
            let tx = self.tx.clone();
            thread::spawn(move || icons(paths, tx, true));
        }
    }
    pub fn tick(&mut self, active: bool, startup: &mut bool) {
        let t = now();
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Items {
                    items,
                    startup: enabled,
                    undo,
                } => {
                    self.scanning = false;
                    if self.scan == 0 || self.working {
                        continue;
                    }
                    self.items = items;
                    self.undo = undo;
                    *startup = enabled;
                }
                Event::Icons(v, live) => {
                    if live {
                        self.fetching_icons = false;
                    }
                    if self.images.len() > 320 {
                        self.images.clear();
                    }
                    self.images.extend(v);
                }
                Event::StartupDone(msg, items, enabled, undo) => {
                    self.msg = msg;
                    self.working = false;
                    self.items = items;
                    self.undo = undo;
                    *startup = enabled;
                    // A previously queued inventory must not undo this readback.
                    self.scan = if self.scanning { 0 } else { t + 30 };
                }
                Event::Done(msg) => {
                    self.msg = msg;
                    self.working = false;
                    self.invalidate_startup();
                    self.request_sample();
                }
            }
        }
        self.sync_samples(active);
        if !active || sample() {
            return;
        }
        if !self.scanning && !self.working && t >= self.scan {
            self.missed_icons.clear();
            self.scanning = true;
            self.scan = t + 30;
            let tx = self.tx.clone();
            thread::spawn(move || {
                let items = inventory::read();
                let paths = items.iter().map(|e| e.path.clone()).collect();
                let _ = tx.send(Event::Items {
                    items,
                    startup: inventory::self_enabled(),
                    undo: inventory::can_undo(),
                });
                icons(paths, tx, false);
            });
        }
    }
    fn work(&mut self, f: impl FnOnce() -> String + Send + 'static) {
        if self.working || sample() {
            return;
        }
        self.working = true;
        self.msg = "正在处理…".into();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Done(f()));
        });
    }
    fn update_startup(&mut self, f: impl FnOnce() -> String + Send + 'static) {
        if self.working || sample() {
            return;
        }
        self.working = true;
        self.msg = "正在更新登录自启…".into();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = f();
            let _ = tx.send(Event::StartupDone(
                result,
                inventory::read(),
                inventory::self_enabled(),
                inventory::can_undo(),
            ));
        });
    }
    // A scan can reorder rows between paint, mouse-up and confirmation.
    // Resolve the original identity + state, never a row index or display label.
    fn startup_switch(&mut self, id: &str, confirmed: bool) {
        if self.working {
            return;
        }
        let mut found = self.items.iter().filter(|e| e.control_id() == id);
        let selected = found.next().filter(|e| {
            found.next().is_none()
                && listings(&self.report.apps, &self.items, self.filter, &self.search)
                    .iter()
                    .any(|row| row.item.is_some_and(|item| std::ptr::eq(item, *e)))
        });
        let Some(entry) = selected else {
            self.msg = "启动项已变化或无法唯一匹配，请刷新后确认".into();
            return;
        };
        if let Some(reason) = entry.blocked() {
            self.msg = reason.into();
        } else if entry.machine() && !confirmed {
            self.pending = Some(entry.clone());
        } else if sample() {
            self.msg = "模拟数据 · 不改动 Windows 启动项".into();
        } else {
            let item = entry.clone();
            self.update_startup(move || inventory::toggle(&item));
        }
    }
    pub fn click(&mut self, id: &str) {
        if self.pending.is_some() {
            match id {
                "cancel" | "__esc" => self.pending = None,
                "confirm-startup" => {
                    if let Some(entry) = self.pending.take() {
                        self.startup_switch(&entry.control_id(), true);
                    }
                }
                _ => {}
            }
            return;
        }
        if let Some(sel) = self.target.as_mut() {
            match id {
                "cancel" | "__esc" => self.target = None,
                "copy-path" => {
                    sel.copied = if clipboard(&sel.app.path) {
                        "已复制"
                    } else {
                        "复制失败"
                    }
                }
                "path-prev" | "__up" => sel.page = sel.page.saturating_sub(1),
                "path-next" | "__down" if (sel.page + 1) * PATH_ROWS < sel.lines.len() => {
                    sel.page += 1
                }
                "confirm-end" => sel.confirm = true,
                "force" | "quit" if sel.confirm && !self.working => {
                    let r = self.target.take().unwrap().app;
                    let force = id == "force";
                    self.work(move || stop::request(&r.path, &r.members, force));
                }
                _ => {}
            }
            return;
        }
        if let Some(ch) = id.strip_prefix("__char:") {
            if self.typing && self.search.len() < 120 {
                self.search.push_str(ch);
                self.offset = 0;
            }
            return;
        }
        if id == "__backspace" && self.typing {
            self.search.pop();
            self.offset = 0;
            return;
        }
        if id == "__esc" {
            self.search.clear();
            self.offset = 0;
        }
        if id == "__down" {
            self.offset = (self.offset + 1).min(self.limit.get());
            return;
        }
        if id == "__up" {
            self.offset = self.offset.min(self.limit.get()).saturating_sub(1);
            return;
        }
        self.typing = id == "search";
        match id {
            "refresh" => {
                self.invalidate_startup();
                self.request_sample();
            }
            "undo" => self.update_startup(inventory::undo),
            _ if id.starts_with("end:") || id.starts_with("view:end:") => {
                let identity = id.strip_prefix("view:").unwrap_or(id);
                self.target = self
                    .report
                    .apps
                    .iter()
                    .find(|r| key(r) == identity)
                    .map(|r| Selection {
                        app: r.clone(),
                        confirm: id == identity,
                        lines: path_lines(&r.path),
                        page: 0,
                        copied: "复制路径",
                    });
            }
            _ if id.starts_with("filter:") => {
                self.filter = id[7..].parse().unwrap_or(0);
                self.offset = 0;
            }
            _ if id.starts_with("item:") => self.startup_switch(id, false),
            _ => {}
        }
    }
    fn icon(&self, c: &mut Canvas, path: &str, x: f32, y: f32) {
        if let Some(img) = self.images.get(path) {
            c.hicon(img.0, x, y, 16.);
        } else {
            c.rect(x + 1., y + 1., 14., 14., 3., c.p.wash, c.p.line);
            c.line(x + 4., y + 6., x + 12., y + 6., c.p.muted, 1.);
        }
    }
    fn rank(&self, c: &mut Canvas, x: f32, w: f32, mem: bool, height: f32) {
        let p = c.p;
        let r = &self.report;
        let col = if mem { p.accent } else { p.good };
        let compact = w < 465.;
        let narrow = w < 325.;
        let under_name = height > 232. && w < 380.;
        let v = if mem && r.total > 0 {
            100. * r.used as f64 / r.total as f64
        } else if !mem && self.last > 0 {
            r.cpu
        } else {
            -1.
        };
        c.rect(x, 16., w, height, 13., p.wash, p.line);
        c.circle(x + 47., 61., 31., 0, 0);
        c.arc(x + 47., 61., 31., -90., 360., 0x366a99b8, 5.);
        if v > 0. {
            c.arc(x + 47., 61., 31., -90., (v * 3.6) as f32, col, 5.);
        }
        c.text(x + 17., 44., 60., 20., percent(v), 14., col, true, 0);
        c.text(x + 21., 65., 52., 15., "整机", 10.5, p.fg, false, 0);
        c.text(
            x + 91.,
            33.,
            90.,
            21.,
            if mem { "内存 前五" } else { "CPU 前五" },
            14.,
            p.fg,
            true,
            -1,
        );
        let history = &self.history[mem as usize].points;
        let peak = history.iter().map(|a| a.1).fold(0., f64::max);
        let mean = history.iter().map(|a| a.1).sum::<f64>() / history.len().max(1) as f64;
        let values = if self.last == 0 || v < 0. {
            ["正在采样…".into(), String::new()]
        } else if mem {
            [
                format!("已用  {:.1} GB", gb(r.used)),
                format!("可用  {:.1} GB", gb(r.total - r.used)),
            ]
        } else {
            [format!("平均  {:.1}%", mean), format!("峰值  {:.1}%", peak)]
        };
        for (i, t) in values.iter().enumerate() {
            c.text(
                x + 91.,
                55. + 18. * i as f32,
                90.,
                17.,
                t,
                11.5,
                p.muted,
                false,
                -1,
            );
        }
        let left = x + if narrow { 178. } else { 186. };
        let right = x + w - 16.;
        let (lo, hi) = if mem {
            let mn = history
                .iter()
                .map(|a| a.1)
                .fold(100f64, f64::min)
                .min(v.max(0.));
            let mx = peak.max(v);
            (
                ((mn - 2.) / 5.).floor().max(0.) * 5.,
                ((mx + 2.) / 5.).ceil().min(20.) * 5.,
            )
        } else {
            (0., (peak / 10.).ceil().max(2.) * 10.)
        };
        c.text(
            left,
            29.,
            right - left,
            18.,
            if mem && !compact && r.total > 0 {
                format!("近 60 秒   ·   共 {:.1} GB", gb(r.total))
            } else {
                "近 60 秒".into()
            },
            11.,
            p.muted,
            false,
            -1,
        );
        if !narrow {
            c.text(
                left,
                29.,
                right - left,
                18.,
                format!("{lo:.0}–{hi:.0}%"),
                10.,
                p.muted,
                false,
                1,
            );
        }
        for y in [53., 71., 89.] {
            let mut a = left;
            while a < right {
                c.line(a, y, a + 3., y, p.line, 0.6);
                a += 7.;
            }
        }
        let end = history.back().map(|p| p.0);
        let pts: Vec<_> = history
            .iter()
            .map(|&(t, a)| {
                let age = end.unwrap_or(t).duration_since(t).as_secs_f32();
                (
                    right - 3. - (right - left - 3.) * (age / WINDOW.as_secs_f32()),
                    89. - 36. * ((a - lo) / (hi - lo)) as f32,
                )
            })
            .collect();
        c.chart(&pts, 90., col, 1.7);
        if let Some(&(a, b)) = pts.last() {
            c.circle(a, b, 5., 0x40aaffff, 0);
            c.circle(a, b, 2.7, col, 0);
        }
        c.line(x + 14., 104., right, 104., p.line, 1.);
        let rows = &self.ranks[mem as usize];
        if rows.is_empty() {
            c.text(
                x,
                128.,
                w,
                60.,
                if v < 0. {
                    "等待采样…"
                } else {
                    "暂无活跃应用"
                },
                12.,
                p.muted,
                false,
                0,
            );
        }
        let value = |a: &Row| if mem { a.bytes as f64 } else { a.cpu };
        let pitch = (height - 102.) / 5.;
        for (i, &index) in rows.iter().enumerate() {
            let row = &r.apps[index];
            let y = 108. + pitch * i as f32 + (pitch - 26.) / 2.;
            let len = if under_name {
                right - x - 72.
            } else if narrow {
                w * 0.12
            } else if compact {
                w * 0.15
            } else {
                w * 0.224
            };
            let x2 = if under_name {
                right - 92.
            } else {
                right - 100. - len
            };
            let start = y - (pitch - 26.) / 2.;
            if c.hover(x + 9., start, w - 18., pitch) {
                c.rect(x + 9., start, w - 18., pitch, 5., p.wash, 0);
            }
            c.text(
                x + 11.,
                y,
                13.,
                26.,
                (i + 1).to_string(),
                12.,
                if i == 0 { col } else { p.fg },
                false,
                0,
            );
            self.icon(c, &row.path, x + 30., y + 5.);
            let count = row.members.len();
            let detail = match (row.visible, count) {
                (true, 1) => String::new(),
                (false, 1) => "后台".into(),
                (false, _) if !compact => format!("后台 · {count} 进程"),
                _ => format!("{count} 进程"),
            };
            let dx = if under_name || narrow {
                0.
            } else if compact {
                50.
            } else {
                100.
            };
            c.text(
                x + 50.,
                y,
                x2 - x - 55. - dx,
                26.,
                appname(row),
                12.5,
                p.fg,
                false,
                -1,
            );
            c.text(x2 - dx - 5., y, dx, 26., detail, 11.5, p.muted, false, 1);
            let (bar_x, bar_y, bar_h) = if under_name {
                (x + 50., y + 25., 2.5)
            } else {
                (x2, y + 10., 6.)
            };
            c.rect(bar_x, bar_y, len, bar_h, bar_h / 2., 0x323f6289, 0);
            c.rect(
                bar_x,
                bar_y,
                (len * (value(row) / value(&r.apps[rows[0]])) as f32).max(2.),
                bar_h,
                (bar_h / 2.).min(2.),
                col,
                0,
            );
            c.text(
                right - 97.,
                y,
                74.,
                26.,
                if mem {
                    amount(row.bytes)
                } else {
                    percent(row.cpu)
                },
                12.,
                p.fg,
                true,
                1,
            );
            let hot = c.hover(right - 20., y, 21., 26.);
            c.text(
                right - 20.,
                y,
                21.,
                26.,
                "×",
                16.,
                if hot { p.bad } else { p.muted },
                false,
                0,
            );
            c.hit(
                x + 9.,
                start,
                right - x - 29.,
                pitch,
                format!("view:{}", key(row)),
            );
            c.hit(right - 20., y, 21., 26., key(row));
        }
    }

    pub fn draw_compact(&self, c: &mut Canvas, w: f32, h: f32) {
        let p = c.p;
        let cw = (w - 40.) / 2.;
        self.rank(c, 14., cw, false, h - 72.);
        self.rank(c, 26. + cw, cw, true, h - 72.);
        let enabled = self
            .items
            .iter()
            .filter(|item| item.enabled == Some(true))
            .count();
        let note = if self.working || !self.msg.is_empty() && !sample() {
            self.msg.clone()
        } else if self.scanning && self.items.is_empty() {
            "正在读取登录启动项…".to_owned()
        } else {
            format!(
                "登录启动   {} 项   ·   已启用 {} 项",
                self.items.len(),
                enabled
            )
        };
        c.text(18., h - 47., w - 228., 36., note, 12.5, p.muted, false, -1);
        c.button(
            w - 205.,
            h - 42.,
            89.,
            29.,
            "expand:filter:3",
            "运行应用",
            false,
        );
        c.button(
            w - 108.,
            h - 42.,
            94.,
            29.,
            "expand:filter:0",
            "管理自启",
            false,
        );
        self.dialogs(c, w, h);
    }

    pub fn draw(&self, c: &mut Canvas, w: f32, h: f32) {
        let p = c.p;
        let cw = (w - 50.) / 2.;
        self.rank(c, 18., cw, false, 232.);
        self.rank(c, 32. + cw, cw, true, 232.);
        let running = self.filter == 3;
        c.text(
            18.,
            260.,
            72.,
            32.,
            if running {
                "运行应用"
            } else {
                "登录启动"
            },
            14.,
            p.fg,
            true,
            -1,
        );
        for (i, name) in ["全部", "已启用", "已禁用", "运行中"].iter().enumerate() {
            let x = 92. + i as f32 * 55.;
            c.button(
                x,
                263.,
                53.,
                26.,
                format!("filter:{i}"),
                name,
                i == self.filter,
            );
        }
        let search_w = (w * 0.21).clamp(166., 248.);
        let sx = w - 18. - 54. - 8. - search_w;
        if self.undo {
            c.button(sx - 62., 262., 54., 28., "undo", "撤销", false);
        }
        c.rect(
            sx,
            262.,
            search_w,
            28.,
            7.,
            p.wash,
            if self.typing { p.accent } else { p.line },
        );
        c.text(
            sx + 9.,
            262.,
            search_w - 18.,
            28.,
            if self.typing {
                format!("{}│", self.search)
            } else if self.search.is_empty() {
                "名称、用途或厂商".into()
            } else {
                self.search.clone()
            },
            11.5,
            p.muted,
            false,
            -1,
        );
        c.hit(sx, 262., search_w, 28., "search");
        c.button(w - 72., 262., 54., 28., "refresh", "刷新", false);
        let extra = if running { 40. } else { 0. };
        let x1 = 24.;
        let x2 = w * 0.245;
        let x3 = w * 0.56;
        let x4 = w - 278. - extra;
        let x5 = w - 199. - extra;
        let x6 = w - 128. - extra;
        let x3 = x3.min(x4 - 83.);
        c.rect(18., 302., w - 36., 28., 6., p.wash, 0);
        for (x, ww, s, a) in [
            (x1, 95., "应用", -1),
            (x2, 100., if running { "用途 / 状态" } else { "用途" }, -1),
            (x3, 82., "启动来源", -1),
            (x4, 54., "CPU", 1),
            (x5, 55., "内存", 1),
            (x6, 96., "登录自启", 0),
        ] {
            c.text(x, 302., ww, 28., s, 12., p.muted, false, a);
        }
        if running {
            c.text(w - 74., 302., 37., 28., "结束", 12., p.muted, false, 0);
        }
        let entries = listings(&self.report.apps, &self.items, self.filter, &self.search);
        let area = h - 370.;
        let count = (area / 45.).floor().max(1.) as usize;
        let limit = entries.len().saturating_sub(count);
        self.limit.set(limit);
        let start = self.offset.min(limit);
        if limit > 0 {
            let thumb = (area * (count as f32 / entries.len() as f32)).max(12.);
            c.rect(
                w - 32.,
                330. + (area - thumb) * start as f32 / limit as f32,
                12.,
                thumb,
                3.,
                p.line,
                0,
            );
        }
        if entries.is_empty() {
            let status = if running && self.last == 0 && self.sampler.is_some() {
                "正在采样…"
            } else if running && self.search.trim().is_empty() {
                "暂无可读取的应用"
            } else if running {
                "没有匹配的应用"
            } else if self.scanning {
                "正在读取登录启动项…"
            } else {
                "没有匹配的启动项"
            };
            c.text(0., 340., w, 62., status, 13., p.muted, false, 0);
        }
        c.hit(18., 330., w - 36., area, "table");
        c.clip(18., 330., w - 36., area);
        let pitch = area / count as f32;
        for (i, listing) in entries.iter().skip(start).take(count).enumerate() {
            let row = listing.app;
            let item = listing.item;
            let (name, path) = match (item, row) {
                (_, Some(r)) if running => (appname(r), r.path.as_str()),
                (Some(e), _) => (e.name.as_str(), e.path.as_str()),
                _ => continue,
            };
            let y = 330. + (i as f32 * pitch + (pitch - 45.) * 0.5).round();
            let hit = (h - 40. - y).clamp(0., 44.);
            if hit <= 0. {
                break;
            }
            if c.hover(18., y, w - 48., 45.) {
                c.rect(18., y, w - 48., 45., 4., p.wash, 0);
            }
            c.line(18., y + 44., w - 34., y + 44., p.line, 0.5);
            self.icon(c, path, 28., y + 14.);
            c.text(55., y + 3., x2 - 61., 20., name, 12., p.fg, true, -1);
            c.text(
                55.,
                y + 22.,
                x2 - 61.,
                16.,
                path.rsplit('\\').next().unwrap_or(""),
                10.5,
                p.muted,
                false,
                -1,
            );
            let note = item.map_or("", |e| e.note.as_str());
            let (a, b) = note.split_once('\n').unwrap_or((note, ""));
            if running {
                if let Some(r) = row {
                    let state = format!(
                        "{} · {} 个进程",
                        if r.visible { "有窗口" } else { "后台" },
                        r.members.len()
                    );
                    c.text(
                        x2,
                        y + 4.,
                        x3 - x2 - 7.,
                        21.,
                        if a.is_empty() { &state } else { a },
                        12.,
                        p.muted,
                        false,
                        -1,
                    );
                    c.text(
                        x2,
                        y + 22.,
                        x3 - x2 - 7.,
                        18.,
                        if a.is_empty() {
                            "查看完整路径"
                        } else {
                            &state
                        },
                        11.,
                        p.muted,
                        false,
                        -1,
                    );
                }
            } else {
                c.text(
                    x2,
                    y + if b.is_empty() { 12. } else { 4. },
                    x3 - x2 - 7.,
                    21.,
                    a,
                    12.,
                    p.muted,
                    false,
                    -1,
                );
                c.text(x2, y + 22., x3 - x2 - 7., 18., b, 11., p.warn, false, -1);
            }
            let source = match item {
                Some(e) => e.source.clone(),
                None if listing.matches > 1 => format!("{} 条记录", listing.matches),
                None => "未匹配".into(),
            };
            c.text(x3, y, x4 - x3, 44., source, 11.5, p.muted, false, -1);
            c.text(
                x4,
                y,
                54.,
                44.,
                row.map_or_else(|| "—".into(), |a| percent(a.cpu)),
                12.,
                p.fg,
                false,
                1,
            );
            c.text(
                x5 - 16.,
                y,
                71.,
                44.,
                row.map_or_else(|| "—".into(), |a| amount(a.bytes)),
                12.,
                p.fg,
                false,
                1,
            );
            if let Some(r) = row {
                c.hit(18., y, x6 - 18., hit, format!("view:{}", key(r)));
                if running {
                    let hot = c.hover(w - 74., y, 37., hit);
                    c.text(
                        w - 74.,
                        y,
                        37.,
                        44.,
                        "×",
                        17.,
                        if hot { p.bad } else { p.muted },
                        false,
                        0,
                    );
                    if hit > 20. {
                        c.hit(w - 74., y, 37., hit, key(r));
                    }
                }
            }
            if let Some(e) = item {
                let on = e.enabled == Some(true);
                let blocked = e.blocked().is_some();
                c.text(
                    x6,
                    y,
                    49.,
                    44.,
                    match e.enabled {
                        Some(true) => "已启用",
                        Some(false) => "已禁用",
                        _ => "未知",
                    },
                    12.,
                    if on && !blocked { p.accent } else { p.muted },
                    false,
                    1,
                );
                if blocked {
                    c.text(x6 + 55., y, 35., 44., "只读", 11.5, p.muted, false, 0);
                } else {
                    let hover = !self.working && c.hover(x6, y, 92., hit);
                    c.rect(
                        x6 + 57.,
                        y + 14.,
                        30.,
                        16.,
                        8.,
                        if on { p.accent } else { p.wash },
                        if hover { p.fg } else { p.line },
                    );
                    c.circle(
                        x6 + if on { 79. } else { 65. },
                        y + 22.,
                        5.5,
                        if on { p.bg } else { p.fg },
                        0,
                    );
                }
                if hit >= 30. && !self.working {
                    c.hit(x6, y, 92., hit, e.control_id());
                }
            } else {
                c.text(x6, y, 96., 44., "—", 12., p.muted, false, 0);
            }
        }
        c.unclip();
        let (_, _, _, hh, mm, ss) = local(self.last);
        c.line(18., h - 40., w - 19., h - 40., p.line, 0.8);
        c.text(
            18.,
            h - 39.,
            w - 184.,
            31.,
            &self.msg,
            11.5,
            p.muted,
            false,
            -1,
        );
        if self.last > 0 {
            c.text(
                w - 160.,
                h - 39.,
                141.,
                31.,
                format!("每 0.5 秒 · {hh:02}:{mm:02}:{ss:02}"),
                11.5,
                p.muted,
                false,
                1,
            );
        }
        self.dialogs(c, w, h);
    }
    fn dialogs(&self, c: &mut Canvas, w: f32, h: f32) {
        let p = c.p;
        if let Some(entry) = &self.pending {
            let x = (w - 446.) / 2.;
            let y = (h - 164.) / 2.;
            let action = if entry.enabled == Some(true) {
                "禁用"
            } else {
                "启用"
            };
            c.rect(0., 0., w, h, 14., 0x80000010, 0);
            c.hit(0., 0., w, h, "cancel");
            c.rect(x, y, 446., 164., 14., p.bg, p.line);
            c.hit(x, y, 446., 164., "dialog");
            self.icon(c, &entry.path, x + 20., y + 20.);
            c.text(
                x + 46.,
                y + 12.,
                380.,
                32.,
                &entry.name,
                16.,
                p.fg,
                true,
                -1,
            );
            c.text(
                x + 20.,
                y + 50.,
                406.,
                24.,
                format!("为此电脑的所有用户{action}登录自启？"),
                14.,
                p.fg,
                false,
                -1,
            );
            c.text(
                x + 20.,
                y + 76.,
                406.,
                22.,
                "下次登录生效，Windows 可能请求管理员授权。",
                12.,
                p.muted,
                false,
                -1,
            );
            c.button(x + 246., y + 113., 80., 32., "cancel", "取消", false);
            c.button(
                x + 334.,
                y + 113.,
                92.,
                32.,
                "confirm-startup",
                format!("确认{action}"),
                true,
            );
        } else if let Some(sel) = &self.target {
            let r = &sel.app;
            let pages = sel.lines.len().div_ceil(PATH_ROWS);
            let height = 151. + sel.lines.len().min(PATH_ROWS) as f32 * 20.;
            let x = (w - 560.) / 2.;
            let y = (h - height) / 2.;
            c.rect(0., 0., w, h, 14., 0x80000010, 0);
            c.hit(0., 0., w, h, "cancel");
            c.rect(x, y, 560., height, 14., p.bg, p.line);
            c.hit(x, y, 560., height, "dialog");
            let title = if sel.confirm {
                format!("结束 {}？", appname(r))
            } else {
                appname(r).to_string()
            };
            c.text(x + 18., y + 12., 410., 36., title, 16., p.fg, true, -1);
            c.text(
                x + 426.,
                y + 12.,
                116.,
                36.,
                format!("{} 个进程", r.members.len()),
                12.,
                p.muted,
                false,
                1,
            );
            for (i, line) in sel
                .lines
                .iter()
                .skip(sel.page * PATH_ROWS)
                .take(PATH_ROWS)
                .enumerate()
            {
                c.text(
                    x + 18.,
                    y + 50. + 20. * i as f32,
                    524.,
                    20.,
                    line,
                    12.,
                    p.muted,
                    false,
                    -1,
                );
            }
            let foot = y + height - 53.;
            if sel.confirm {
                c.text(
                    x + 18.,
                    foot - 38.,
                    363.,
                    25.,
                    "强制结束可能丢失未保存的内容。",
                    13.,
                    p.warn,
                    false,
                    -1,
                );
                // A second click at the details button's position must cancel, never terminate.
                for (i, (id, title)) in [
                    ("force", "强制结束"),
                    ("quit", "请求退出"),
                    ("cancel", "取消"),
                ]
                .iter()
                .enumerate()
                {
                    c.button(
                        x + 234. + i as f32 * 105.,
                        foot,
                        98.,
                        34.,
                        id,
                        title,
                        i == 1,
                    );
                }
            } else {
                c.text(
                    x + 18.,
                    foot - 38.,
                    363.,
                    25.,
                    format!(
                        "{}    CPU  {}    内存  {}",
                        if r.visible { "有窗口" } else { "后台" },
                        percent(r.cpu),
                        amount(r.bytes)
                    ),
                    12.,
                    p.muted,
                    false,
                    -1,
                );
                c.button(x + 339., foot, 98., 34., "cancel", "关闭", false);
                c.button(x + 444., foot, 98., 34., "confirm-end", "结束应用…", false);
            }
            c.button(x + 18., foot, 98., 34., "copy-path", sel.copied, false);
            if pages > 1 {
                if sel.page > 0 {
                    c.button(x + 402., foot - 38., 28., 25., "path-prev", "‹", false);
                }
                c.text(
                    x + 430.,
                    foot - 38.,
                    84.,
                    25.,
                    format!("{}/{}", sel.page + 1, pages),
                    11.,
                    p.muted,
                    false,
                    0,
                );
                if sel.page + 1 < pages {
                    c.button(x + 514., foot - 38., 28., 25., "path-next", "›", false);
                }
            }
        }
    }
}
