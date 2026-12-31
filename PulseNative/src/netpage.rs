//! Native network page, backed by the read-only Codex journal and WinHTTP.
//! No filesystem or blocking network calls are made on the UI thread.
mod log;
mod paint;
mod probe;
use crate::{
    journal,
    network::{
        self, policy, Assessment, Counts, ProbeSample, RetryEvent, Round, SessionEvent, Window,
    },
    ui::{Canvas, Theme},
    util,
};
use std::{
    cell::Cell,
    fs,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};
const T: i64 = 10_000_000;
const LABELS: [&str; 6] = ["待评估", "糟糕", "较差", "一般", "良好", "优秀"];
const NODES: [&str; 8] = [
    "Codex",
    "本机网络",
    "本地 DNS",
    "入口 TCP",
    "代理隧道",
    "TLS",
    "WebSocket",
    "响应流",
];
const HOURS: [i64; 4] = [1, 6, 24, 168];
fn time(t: i64) -> String {
    if t <= 0 {
        return "—".into();
    }
    let (_, _, _, h, m, s) = util::local(t);
    format!("{h:02}:{m:02}:{s:02}")
}
fn date(t: i64) -> String {
    let (_, m, d, h, n, _) = util::local(t);
    format!("{m:02}-{d:02} {h:02}:{n:02}")
}
fn ms(v: f64) -> String {
    if v < 0. {
        "—".into()
    } else if v >= 1000. {
        format!("{:.2} s", v / 1000.)
    } else if v < 1. {
        "<1 ms".into()
    } else {
        format!("{v:.0} ms")
    }
}
fn age(t: i64) -> String {
    if t < 2 {
        "刚刚".into()
    } else if t < 60 {
        format!("{t} 秒前")
    } else if t < 3600 {
        format!("{} 分钟前", t / 60)
    } else {
        format!("{} 小时前", t / 3600)
    }
}
fn num(v: f64) -> String {
    format!("{v:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
fn rate(v: &Counts) -> String {
    if v.requests == 0 {
        "—".into()
    } else {
        num(v.rate())
    }
}
#[derive(Clone, Copy)]
struct Hit {
    time: i64,
    id: i32,
    ev: journal::Event,
    n: i32,
    limit: i32,
}
impl Hit {
    fn label(&self, short: bool) -> String {
        let e = self.ev;
        if e.status >= 400 {
            return match e.status {
                401 => "身份验证失败",
                403 => "请求被拒绝",
                429 => "服务限流",
                500..=599 => "服务或网关错误",
                _ => "HTTP 请求异常",
            }
            .into();
        }
        match e.kind {
            1 => format!(
                "{} {}{}",
                if e.layer == 6 {
                    "建连期间重试"
                } else {
                    "响应流重试"
                },
                self.n,
                if self.limit > 0 {
                    format!("/{}", self.limit)
                } else {
                    String::new()
                }
            ),
            2 => "切换至 HTTP".into(),
            3 => "请求已记录".into(),
            4 => if short {
                "握手成功"
            } else {
                "WebSocket 握手成功"
            }
            .into(),
            5 => if short {
                "模型输出"
            } else {
                "收到模型输出事件"
            }
            .into(),
            6 => "WebSocket 建连失败".into(),
            7 => "正在建立 WebSocket".into(),
            _ => String::new(),
        }
    }
    fn detail(&self) -> String {
        if self.ev.status >= 400 {
            return format!("HTTP {}", self.ev.status);
        }
        if self.ev.level >= 2 {
            return match self.ev.cause {
                1 => "传输异常",
                2 => "请求超时",
                _ => "原因未明",
            }
            .into();
        }
        ms(self.ev.duration)
    }
}
#[derive(Default, Clone)]
struct Data {
    hits: Vec<Hit>,
    retries: Vec<RetryEvent>,
    names: Vec<String>,
    since: i64,
}
impl Data {
    fn example(now: i64) -> Self {
        let mut data = Self {
            since: (now - 8 * 86400) * T,
            names: vec!["72e87".into()],
            ..Default::default()
        };
        let times = [
            620, 820, 1010, 990, 1040, 1310, 1215, 1050, 950, 945, 1010, 1340, 1710, 1840, 1820,
            1960, 2400, 2620, 2480, 2040, 1620, 1660, 1920, 1710, 1330, 1290, 1640, 2030, 1920,
            1740, 2050, 2180,
        ];
        let socket = [
            408, 327, 253, 288, 410, 421, 302, 224, 263, 301, 403, 385, 503, 479, 408, 337, 360,
            478, 551, 491, 397, 289, 350, 420, 393, 320, 311, 296, 297, 350, 335, 312,
        ];
        for i in 0..32 {
            let t = (now - 3 - (31 - i as i64) * 18) * T;
            for (kind, duration, time) in [(4, socket[i], t - 4 * T), (5, times[i], t)] {
                data.hits.push(Hit {
                    time,
                    id: 0,
                    ev: journal::Event {
                        kind,
                        duration: duration as f64,
                        layer: if kind == 4 { 6 } else { 7 },
                        flags: 16,
                        level: 1,
                        ..Default::default()
                    },
                    n: 0,
                    limit: 0,
                });
            }
        }
        for (i, &count) in [
            0, 0, 2, 3, 0, 1, 0, 0, 2, 4, 2, 2, 0, 0, 2, 1, 0, 2, 0, 1, 0, 2, 0, 0,
        ]
        .iter()
        .enumerate()
        {
            for j in 0..count {
                let t = (now - 86400 + i as i64 * 3600 + 2700 + j * 150) * T;
                let cause = if matches!(i, 2 | 8 | 14) { 5 } else { 1 };
                data.retries.push(RetryEvent {
                    time: t,
                    session: 0,
                    kind: 1,
                    attempt: 1,
                    cause,
                });
                if i < 10 || i == 15 {
                    data.retries.push(RetryEvent {
                        time: t + T,
                        session: 0,
                        kind: 1,
                        attempt: 2,
                        cause,
                    });
                }
            }
        }
        for half in [0i64, 1] {
            for i in 0..[216, 248][half as usize] {
                data.retries.push(RetryEvent {
                    time: (now - 86400 + 43200 * half + 160 * i) * T,
                    session: 0,
                    kind: 3,
                    ..Default::default()
                });
            }
        }
        for r in &data.retries {
            if r.kind == 1 {
                data.hits.push(Hit {
                    time: r.time,
                    id: 0,
                    n: r.attempt,
                    limit: 5,
                    ev: journal::Event {
                        duration: -1.,
                        kind: 1,
                        level: 2,
                        cause: r.cause,
                        layer: 7,
                        ..Default::default()
                    },
                });
            }
        }
        data.hits.sort_by_key(|e| e.time);
        data.retries.sort_by_key(|e| e.time);
        data
    }
}
struct Summary {
    w: Window,
    bars: Vec<Counts>,
    cmp: network::Comparison,
}
impl Summary {
    fn read(data: &Data, now: i64, hours: i64, scope: i32) -> Self {
        let mut w = Window {
            from: (now - hours * 3600) * T,
            to: now * T,
            session: scope,
            ..Default::default()
        };
        let mut bars = vec![
            Counts::default();
            match hours {
                1 => 12,
                168 => 14,
                _ => 24,
            }
        ];
        let mut state = vec![Round::default(); data.names.len()];
        let begin = data.retries.partition_point(|r| r.time < w.from - 120 * T);
        w.page(&data.retries[begin..], &mut state, &mut bars);
        let cmp = network::compare(&w, data.since);
        Self { w, bars, cmp }
    }
    fn comparison(&self) -> String {
        match self.cmp.kind {
            0 => "等待日志".into(),
            1 => "记录未覆盖全时段".into(),
            2 => "请求样本不足".into(),
            3 => "频率持平".into(),
            4 => "出现重连".into(),
            k => format!(
                "{} {}%",
                if k == 5 { "减少" } else { "增加" },
                if self.cmp.percent < 0.1 {
                    "<0.1".into()
                } else {
                    num((self.cmp.percent * 10.).round() / 10.)
                }
            ),
        }
    }
    fn export(&self) -> String {
        let mut csv=String::from("\u{feff}开始时间,结束时间,重连轮数,重试次数,请求数,每百请求重连,传输,超时,HTTP,未明,回退\r\n");
        let span = (self.w.to - self.w.from) / self.bars.len() as i64;
        for (i, c) in self.bars.iter().enumerate() {
            let t = self.w.from + span * i as i64;
            csv.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{}\r\n",
                date(t / T),
                date((t + span) / T),
                c.rounds,
                c.attempts,
                c.requests,
                rate(c),
                c.transport,
                c.timeout,
                c.rounds - c.transport - c.unknown,
                c.unknown,
                c.fallbacks
            ));
        }
        csv
    }
}
struct Snapshot {
    data: Option<Data>,
    machine: Option<probe::Machine>,
    message: String,
    at: i64,
}
pub struct Page {
    data: Data,
    scope: i32,
    scope_menu: bool,
    scope_start: usize,
    tab: usize,
    hours: i64,
    trend: Summary,
    day: Summary,
    selected: Option<usize>,
    anomalies: bool,
    replay: usize,
    capacity: Cell<usize>,
    replay_until: i64,
    auto: bool,
    busy: i32,
    pending: i32,
    schedule: network::Schedule,
    started: i64,
    checked: i64,
    now: i64,
    machine: probe::Machine,
    check: probe::Check,
    samples: Vec<ProbeSample>,
    grade: Assessment,
    warning: String,
    note: String,
    keep: bool,
    updates: mpsc::Receiver<Snapshot>,
    task: mpsc::Sender<probe::Task>,
    results: mpsc::Receiver<(i32, probe::Check)>,
    notices: mpsc::Receiver<String>,
    notify: mpsc::Sender<String>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Page {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Page {
    pub fn new() -> Self {
        let now = util::now();
        let (tx, updates) = mpsc::sync_channel(1);
        let (task, requests) = mpsc::channel();
        let (reply, results) = mpsc::channel();
        let (notify, notices) = mpsc::channel();
        let sample = util::sample();
        let auto = !sample
            && fs::read_to_string(util::home().join("passive.txt"))
                .or_else(|_| fs::read_to_string(util::legacy().join("passive.txt")))
                .unwrap_or_default()
                .trim()
                != "passive";
        if !sample {
            thread::spawn(move || {
                let mut reader = log::Reader::default();
                let mut schedule = network::Schedule::default();
                let mut last = 0;
                loop {
                    let start = Instant::now();
                    let at = util::now();
                    let (data, message) = reader.poll(at);
                    if let Some(data) = &data {
                        last = data.hits.last().map_or(0, |e| e.time / T);
                    }
                    let machine = (schedule.update(
                        policy::SNAPSHOT,
                        at * T,
                        0,
                        -1,
                        0,
                        if at - last < 90 { policy::ACTIVE } else { 0 },
                    ) != 0)
                        .then(probe::machine);
                    if tx
                        .send(Snapshot {
                            data,
                            machine,
                            message,
                            at,
                        })
                        .is_err()
                    {
                        break;
                    }
                    thread::sleep(
                        Duration::from_secs(1)
                            .saturating_sub(start.elapsed())
                            .max(Duration::from_millis(100)),
                    );
                }
            });
            thread::spawn(move || probe::run(requests, reply));
        }
        let data = if sample {
            Data::example(now)
        } else {
            Data::default()
        };
        let mut page = Self {
            trend: Summary::read(&data, now, 24, -1),
            day: Summary::read(&data, now, 24, -1),
            data,
            scope: -1,
            scope_menu: false,
            scope_start: 0,
            tab: 0,
            hours: 24,
            selected: None,
            anomalies: false,
            replay: 0,
            capacity: Cell::new(5),
            replay_until: i64::MAX,
            auto,
            busy: -1,
            pending: -1,
            schedule: network::Schedule::default(),
            started: 0,
            checked: 0,
            now,
            machine: probe::Machine::default(),
            check: probe::Check::default(),
            samples: Vec::new(),
            grade: Assessment::default(),
            warning: String::new(),
            note: String::new(),
            keep: false,
            updates,
            task,
            results,
            notices,
            notify,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        if sample {
            page.machine.count = 2;
            page.checked = now;
            page.check = probe::Check {
                at: now - 8,
                dns: Some(14),
                tcp: Some(2),
                proxy: Some(3),
                tls: Some(183),
                status: 200,
                ..Default::default()
            };
            page.note = "官方对照 · 握手成功 HTTP 101 · 跟随系统代理已开启".into();
        }
        page.evaluate();
        page
    }
    pub fn auto(&self) -> bool {
        self.auto
    }
    pub fn allow_close(&self) -> bool {
        if matches!(self.busy, 2 | 3) {
            self.cancel.store(true, Ordering::Relaxed);
            return false;
        }
        true
    }
    pub fn status(&self) -> String {
        format!(
            "网络 {}  {}",
            LABELS[self.grade.score as usize],
            self.activity()
        )
    }
    fn rows(&self) -> impl DoubleEndedIterator<Item = &Hit> {
        self.data
            .hits
            .iter()
            .filter(|r| self.scope < 0 || r.id == self.scope)
    }
    fn visible(&self) -> impl Iterator<Item = &Hit> {
        self.rows().rev().filter(|r| {
            r.time <= self.replay_until
                && r.ev.kind != 3
                && r.ev.kind != 7
                && (!self.anomalies || r.ev.level >= 2)
        })
    }
    fn values(&self, kind: i32) -> Vec<&Hit> {
        let mut v: Vec<_> = self
            .rows()
            .rev()
            .filter(|e| e.ev.kind == kind && e.ev.duration >= 0.)
            .take(32)
            .collect();
        v.reverse();
        v
    }
    fn evaluate(&mut self) {
        let events: Vec<_> = self
            .rows()
            .rev()
            .take_while(|e| e.time >= (self.now - 120) * T)
            .enumerate()
            .map(|(i, h)| SessionEvent {
                time: h.time,
                duration: h.ev.duration,
                session: h.id,
                kind: h.ev.kind,
                index: i as i32,
                flags: i32::from(h.ev.level >= 2)
                    | if h.ev.status >= 400 { 2 } else { 0 }
                    | if h.n == 5 && h.limit == 5 { 4 } else { 0 },
            })
            .collect();
        let flags = if self.machine.count == 0 {
            1
        } else if self.machine.offline {
            2
        } else {
            0
        };
        self.samples
            .retain(|s| s.time >= (self.now - 120) * T && s.time <= self.now * T);
        self.grade = network::assess(self.now * T, self.started, flags, &self.samples, &events);
    }
    fn summarize(&mut self) {
        self.trend = Summary::read(&self.data, self.now, self.hours, self.scope);
        self.day = Summary::read(&self.data, self.now, 24, self.scope);
    }
    fn flags(&self) -> i32 {
        let mut f = 0;
        if self.auto {
            f |= policy::ENABLED;
        }
        if self.machine.count == 0 || self.machine.offline {
            f |= policy::UNAVAILABLE;
        }
        if self
            .data
            .hits
            .last()
            .is_some_and(|h| h.time > (self.now - 90) * T)
        {
            f |= policy::ACTIVE;
        }
        if self.keep {
            f |= policy::CONNECTED;
        }
        if self.pending >= 0 {
            f |= policy::QUEUED;
        }
        if self.busy == 4 {
            f |= policy::PINGING;
        }
        f
    }
    fn request(&mut self, mode: i32) {
        if util::sample() {
            self.note = "模拟数据 · 不运行实际检测".into();
            return;
        }
        if mode != 0 && mode != 4 {
            self.tab = 1;
            self.selected = None;
        }
        if mode == 2 && self.busy == 2 {
            self.cancel.store(true, Ordering::Relaxed);
            self.note = "正在安全取消".into();
            return;
        }
        if mode != 4 {
            let f = self.flags();
            let plan = self.schedule.update(
                policy::REQUEST,
                self.now * T,
                self.check.at * T,
                self.busy,
                mode,
                f,
            );
            if plan & policy::BLOCK != 0 {
                self.note = "探测退避中，请稍后再试".into();
                return;
            }
            if plan & policy::QUEUE != 0 {
                self.pending = mode;
                return;
            }
            if plan & policy::START == 0 {
                return;
            }
        }
        self.cancel = Arc::new(AtomicBool::new(false));
        if self
            .task
            .send(probe::Task {
                mode,
                cancel: self.cancel.clone(),
            })
            .is_ok()
        {
            self.busy = mode;
        }
    }
    fn schedule(&mut self) {
        let plan = self.schedule.update(
            policy::POLL,
            self.now * T,
            self.check.at * T,
            self.busy,
            0,
            self.flags(),
        );
        if plan & policy::CLOSE != 0 && self.keep {
            self.keep = false;
            let _ = self.task.send(probe::Task {
                mode: 5,
                cancel: self.cancel.clone(),
            });
        }
        if plan & policy::START != 0 {
            self.request(0);
        } else if plan & policy::QUICK != 0 {
            self.request(4);
        }
    }
    fn accept(&mut self, mode: i32, r: probe::Check) {
        self.busy = -1;
        if !r.note.is_empty() {
            self.note = r.note.clone();
        }
        if mode != 3 {
            let quick = mode == 4;
            self.keep = r.error == 0 && self.auto && !r.restricted();
            let total = if quick { None } else { r.total() };
            if !quick || r.error == 0 || r.error == 12002 {
                self.samples.push(ProbeSample {
                    time: r.at * T,
                    handshake: total.unwrap_or(0),
                    response: r.elapsed,
                    flags: i32::from(total.is_some())
                        | if r.error == 0 {
                            2
                        } else if r.error == 12002 {
                            12
                        } else {
                            4
                        },
                });
            }
            let cadence = network::interval(&self.samples, self.now * T);
            let flags = if r.restricted() {
                policy::RESTRICTED
            } else if r.error != 0 {
                policy::FAILED
            } else {
                0
            };
            self.schedule.update(
                if quick {
                    policy::PINGED
                } else {
                    policy::PROBED
                },
                self.now * T,
                r.at * T,
                mode,
                cadence,
                flags,
            );
            if !quick {
                self.schedule.update(
                    policy::FINISH,
                    self.now * T,
                    r.at * T,
                    mode,
                    0,
                    self.flags(),
                );
                self.check = r;
                if mode == 1 {
                    self.selected = Some(if self.check.error != 0 {
                        self.check.failed()
                    } else {
                        6
                    });
                }
            }
        }
        if self.pending >= 0 {
            let mode = std::mem::replace(&mut self.pending, -1);
            self.request(mode);
        }
    }
    pub fn tick(&mut self, _active: bool) {
        let now = util::now();
        let mut update = self.now != now;
        let mut trend = self.now / 60 != now / 60;
        self.now = now;
        while let Ok(s) = self.updates.try_recv() {
            self.checked = s.at;
            self.warning = s.message;
            update = true;
            if let Some(m) = s.machine {
                if self.machine.offline != m.offline || self.machine.count > 0 && m.count == 0 {
                    self.cancel.store(true, Ordering::Relaxed);
                    self.samples.clear();
                    self.started = now * T;
                    self.check = probe::Check::default();
                    self.schedule = network::Schedule::default();
                }
                self.machine = m;
            }
            if let Some(data) = s.data {
                if data
                    .hits
                    .iter()
                    .rev()
                    .take_while(|e| e.time > (now - 3) * T)
                    .any(|e| e.ev.level >= 2 && e.ev.status < 400)
                {
                    self.schedule
                        .update(policy::ISSUE, now * T, 0, self.busy, 0, 0);
                }
                self.data = data;
                trend = true;
            }
        }
        while let Ok((mode, r)) = self.results.try_recv() {
            self.accept(mode, r);
            update = true;
        }
        while let Ok(msg) = self.notices.try_recv() {
            self.note = msg;
        }
        if update {
            self.evaluate();
            if self.checked > 0 && !util::sample() {
                self.schedule();
            }
        }
        if trend {
            self.summarize();
        }
    }
    fn session(&self, id: i32) -> String {
        if id < 0 {
            "全部会话".into()
        } else {
            format!(
                "会话 #{}",
                self.data.names.get(id as usize).map_or("—", |v| v.as_str())
            )
        }
    }
    fn activity(&self) -> String {
        if self.checked == 0 {
            return "读取中".into();
        }
        if self.machine.count == 0 {
            return "等待 Codex 启动".into();
        }
        if self.machine.offline {
            return "网络接口不可用".into();
        }
        if !self.warning.is_empty() && self.data.hits.is_empty() {
            return "日志暂不可用".into();
        }
        let mut recovered = std::collections::HashSet::new();
        for e in self
            .rows()
            .rev()
            .take_while(|e| e.time >= (self.now - 90) * T)
        {
            if matches!(e.ev.kind, 4 | 5) {
                recovered.insert(e.id);
            }
            if e.ev.level >= 2 && !recovered.contains(&e.id) {
                return e.label(true);
            }
        }
        if let Some(e) = self.rows().next_back() {
            let age = self.now - e.time / T;
            if age < 25 && e.ev.kind == 7 {
                return "正在建立连接".into();
            }
            if age < 60 {
                return match e.ev.kind {
                    3 => "等待模型响应",
                    4 => "握手成功",
                    5 => "响应流活跃",
                    _ => "空闲监测中",
                }
                .into();
            }
        }
        "空闲监测中".into()
    }
    fn basis(&self) -> String {
        let g = &self.grade;
        let (src, v) = match g.source {
            1 => ("实际握手", &g.socket),
            2 => ("HTTPS", &g.response),
            _ => ("对照建连", &g.handshake),
        };
        match g.basis {
            1 => "等待进程".into(),
            2 => "网卡离线".into(),
            3 => "本机代理未监听".into(),
            4 => "连续重试或回退".into(),
            5 => "会话异常待恢复".into(),
            6 => "连续对照失败".into(),
            7 => "对照超时 · 待复核".into(),
            8 => "官方握手异常".into(),
            9 => format!(
                "{}{}{} {}",
                if g.modifiers & 4 != 0 {
                    "恢复观察 · "
                } else {
                    ""
                },
                if g.modifiers & 2 != 0 {
                    "多次建连较慢 · "
                } else {
                    ""
                },
                src,
                if g.modifiers & 1 != 0 {
                    "连续偏慢".into()
                } else {
                    format!("中位 {}", ms(v.median))
                }
            ),
            _ => "等待网络样本".into(),
        }
    }
    fn value(&self, i: usize) -> String {
        let r = &self.check;
        if self.checked == 0 {
            return "读取中".into();
        }
        if r.error != 0 && i == r.failed() {
            return if r.error == 12002 { "超时" } else { "失败" }.into();
        }
        let delay = |v: Option<i32>| v.map_or("未测".into(), |n| ms(n as f64));
        match i {
            0 => {
                if self.machine.count == 0 {
                    "未运行".into()
                } else {
                    format!("{} 进程", self.machine.count)
                }
            }
            1 => if self.machine.offline {
                "无连接"
            } else {
                "已启用"
            }
            .into(),
            2 => delay(r.dns),
            3 => delay(r.tcp),
            4 => {
                if r.status != 0 && r.proxy.is_none() {
                    "未观测".into()
                } else {
                    delay(r.proxy)
                }
            }
            5 => delay(r.tls),
            _ => {
                let Some(h) = self.rows().rev().find(|e| {
                    e.ev.layer == i as i32 || (i == 6 && e.ev.kind == 5 && e.ev.flags & 16 != 0)
                }) else {
                    return "尚无记录".into();
                };
                if self.now - h.time / T > 90 {
                    return "空闲待命".into();
                }
                if h.ev.status >= 400 {
                    return format!("HTTP {}", h.ev.status);
                }
                if h.ev.level >= 2 {
                    return match h.ev.kind {
                        1 => "正在重连",
                        2 => "回退 HTTP",
                        _ => "连接失败",
                    }
                    .into();
                }
                if self.now - h.time / T >= 60 {
                    return "空闲待命".into();
                }
                match h.ev.kind {
                    3 => "等待响应",
                    7 => "建连中",
                    5 if i == 7 => "有输出",
                    _ => "通信正常",
                }
                .into()
            }
        }
    }
    fn message(&self) -> String {
        if self.pending >= 0 {
            return "正在完成前一项检测…".into();
        }
        match self.busy {
            1 => "正在深度检测…".into(),
            2 => "正在对照代理握手…".into(),
            3 => "正在恢复配置…".into(),
            _ if !self.note.is_empty() => self.note.clone(),
            _ => format!("独立对照 {}  ·  {}", time(self.check.at), self.check.read()),
        }
    }
    pub fn click(&mut self, id: &str) {
        let (key, s) = id.split_once(':').unwrap_or((id, ""));
        let n = s.parse::<usize>().unwrap_or(0);
        if self.scope_menu && !matches!(key, "scope" | "pick" | "__up" | "__down") {
            self.scope_menu = false;
            return;
        }
        match key {
            "tab" => {
                self.tab = n.min(4);
                self.selected = None;
                self.replay = 0;
                self.replay_until = i64::MAX;
            }
            "node" => {
                self.selected = if self.selected == Some(n) {
                    None
                } else {
                    Some(n.min(7))
                };
                self.tab = 1;
            }
            "follow" => self.selected = None,
            "period" => {
                self.hours = HOURS[n.min(3)];
                self.summarize();
            }
            "scope" => self.scope_menu = !self.scope_menu,
            "pick" => {
                self.scope = n as i32 - 1;
                self.scope_menu = false;
                self.replay = 0;
                self.replay_until = i64::MAX;
                self.summarize();
                self.evaluate();
            }
            "__up" | "__down" if self.scope_menu => {
                let max = self.data.names.len().saturating_sub(4);
                self.scope_start = if key == "__up" {
                    self.scope_start.saturating_sub(1)
                } else {
                    (self.scope_start + 1).min(max)
                };
            }
            "latest" | "filter" => {
                if key == "filter" {
                    self.anomalies = !self.anomalies;
                }
                self.replay = 0;
                self.replay_until = i64::MAX;
            }
            "prev" | "__up" if self.tab == 2 => self.replay = self.replay.saturating_sub(1),
            "next" | "__down" if self.tab == 2 => {
                if self.replay == 0 {
                    self.replay_until = self.data.hits.last().map_or(i64::MAX, |h| h.time);
                }
                self.replay = (self.replay + 1)
                    .min(self.visible().count().saturating_sub(1) / self.capacity.get());
            }
            "test" => self.request(1),
            "optimize" => self.request(2),
            "undo" => self.request(3),
            "auto" => {
                self.auto = !self.auto;
                self.schedule.next_probe = self.now * T;
                if !self.auto {
                    let _ = self.task.send(probe::Task {
                        mode: 5,
                        cancel: self.cancel.clone(),
                    });
                    self.keep = false;
                }
                let mode = self.auto;
                let sender = self.notify.clone();
                thread::spawn(move || {
                    let dir = util::home();
                    if fs::create_dir_all(&dir)
                        .and_then(|_| {
                            fs::write(
                                dir.join("passive.txt"),
                                if mode { "auto" } else { "passive" },
                            )
                        })
                        .is_err()
                    {
                        let _ = sender.send("设置未能保存".into());
                    }
                });
            }
            "copy" => {
                let lines = (0..8)
                    .map(|i| format!("{}  {}", NODES[i], self.value(i)))
                    .collect::<Vec<_>>()
                    .join("\r\n");
                let report = format!(
                    "{}\r\n{}\r\n{}\r\n{}",
                    self.status(),
                    self.basis(),
                    lines,
                    self.message()
                );
                self.note = if util::clipboard(&report) {
                    "已复制诊断摘要"
                } else {
                    "剪贴板不可用"
                }
                .into();
            }
            "export" => {
                let csv = self.trend.export();
                let sender = self.notify.clone();
                thread::spawn(move || {
                    let dir = util::home().join("导出");
                    let file = dir.join(format!("重连趋势-{}.csv", util::now()));
                    let ok = fs::create_dir_all(&dir)
                        .and_then(|_| fs::write(&file, csv))
                        .is_ok();
                    let _ = sender.send(if ok {
                        format!("已导出 {}", file.display())
                    } else {
                        "导出失败 · 请检查目录权限".into()
                    });
                });
            }
            _ => {}
        }
    }
}
