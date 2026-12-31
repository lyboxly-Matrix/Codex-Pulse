//! Read only the projected metadata from Codex's SQLite journal. Keep a
//! separate local archive of retry counts that never includes message content.
use super::*;
use crate::journal;
use std::{
    collections::HashMap,
    ffi::{CStr, CString},
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
type Db = usize;
// Some MinGW distributions omit the Windows SQLite import library.
#[cfg_attr(target_env = "gnu", link(name = "winsqlite3", kind = "raw-dylib"))]
#[cfg_attr(not(target_env = "gnu"), link(name = "winsqlite3"))]
extern "C" {
    fn sqlite3_open_v2(file: *const i8, db: *mut Db, flags: i32, vfs: usize) -> i32;
    fn sqlite3_close(db: Db) -> i32;
    fn sqlite3_prepare_v2(db: Db, sql: *const i8, len: i32, stmt: *mut Db, tail: usize) -> i32;
    fn sqlite3_step(stmt: Db) -> i32;
    fn sqlite3_finalize(stmt: Db) -> i32;
    fn sqlite3_column_int64(stmt: Db, col: i32) -> i64;
    fn sqlite3_column_text(stmt: Db, col: i32) -> *const i8;
}
pub(super) use crate::util::sha256 as hash;
struct Database(Db);
struct Statement(Db);
impl Drop for Database {
    fn drop(&mut self) {
        unsafe {
            sqlite3_close(self.0);
        }
    }
}
impl Drop for Statement {
    fn drop(&mut self) {
        unsafe {
            sqlite3_finalize(self.0);
        }
    }
}
type Result<T> = std::result::Result<T, &'static str>;
impl Database {
    fn open(file: &Path) -> Result<Self> {
        let file = CString::new(file.to_string_lossy().as_bytes()).map_err(|_| "路径无效")?;
        let mut db = 0;
        if unsafe { sqlite3_open_v2(file.as_ptr(), &mut db, 1, 0) } != 0 {
            if db != 0 {
                unsafe {
                    sqlite3_close(db);
                }
            }
            Err("只读打开日志失败")
        } else {
            Ok(Self(db))
        }
    }
    fn query(&self, sql: &str) -> Result<Statement> {
        let mut s = 0;
        if unsafe { sqlite3_prepare_v2(self.0, sql.as_ptr().cast(), sql.len() as i32, &mut s, 0) }
            != 0
        {
            return Err("日志忙或结构不兼容");
        }
        Ok(Statement(s))
    }
    fn tail(&self) -> Result<(i64, i64, i64)> {
        let s = self.query("SELECT id,ts,ts_nanos FROM logs ORDER BY id DESC LIMIT 1")?;
        Ok(if s.step()? {
            (s.int(0), s.int(1), s.int(2))
        } else {
            (0, 0, 0)
        })
    }
}
impl Statement {
    fn int(&self, i: i32) -> i64 {
        unsafe { sqlite3_column_int64(self.0, i) }
    }
    fn text(&self, i: i32) -> String {
        unsafe {
            let p = sqlite3_column_text(self.0, i);
            if p.is_null() {
                String::new()
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        }
    }
    fn step(&self) -> Result<bool> {
        match unsafe { sqlite3_step(self.0) } {
            100 => Ok(true),
            101 => Ok(false),
            _ => Err("日志读取中断"),
        }
    }
}
const QUERY: &str = r#"SELECT id,ts,ts_nanos,thread_id,
 CASE target WHEN 'codex_core::stream_events_utils' THEN 5 WHEN 'feedback_tags' THEN 3 WHEN 'codex_core::responses_retry' THEN 1 WHEN 'codex_core::client' THEN 2 ELSE 8 END,
 CASE WHEN target='codex_core::stream_events_utils' THEN ''
 WHEN target='feedback_tags' THEN CASE WHEN instr(feedback_log_body,'transport="responses_websocket"')>0 THEN 'ws' ELSE 'other' END
 WHEN length(feedback_log_body)>1024 THEN substr(feedback_log_body,1,512)||' '||substr(feedback_log_body,-512)
 ELSE feedback_log_body END FROM logs WHERE thread_id IS NOT NULL AND thread_id<>'' AND
 (target='codex_api::endpoint::responses_websocket'
 OR (target='codex_core::responses_retry' AND instr(feedback_log_body,'retrying response stream')>0)
 OR (target='codex_core::client' AND instr(feedback_log_body,'falling back to HTTP')>0)
 OR (target='codex_core::stream_events_utils' AND instr(feedback_log_body,'Output item item_type=')>0)
 OR (target='feedback_tags' AND instr(feedback_log_body,'endpoint="/responses"')>0 AND instr(feedback_log_body,'websocket.warmup=true')=0)) AND "#;
#[derive(Default)]
struct Pair {
    start: Option<i64>,
    request: Option<(i64, bool)>,
}
#[derive(Default)]
pub(super) struct Reader {
    file: PathBuf,
    cursor: (i64, i64, i64),
    refresh: i64,
    pairs: HashMap<i32, Pair>,
    data: Data,
    tokens: HashMap<String, i32>,
    ids: HashMap<String, i32>,
    stored: Vec<(RetryEvent, i64)>,
    loaded: bool,
    dirty: bool,
    blocked: bool,
    day: i64,
    persisted: usize,
    saved_size: u64,
}
const CAUSES: [&str; 8] = [
    "Unknown",
    "Transport",
    "Timeout",
    "Auth",
    "Forbidden",
    "Limited",
    "Server",
    "OtherHttp",
];
const KINDS: [&str; 4] = ["coverage", "retry", "fallback", "req"];
const HEADER: &str = "utc,session_token,log_id,event,attempt,reason";
fn csv_time(t: i64) -> String {
    let (y, m, d, h, n, s) = util::date(t / T - 28800);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{n:02}:{s:02}.{:07}Z", t % T)
}
fn parse_time(s: &str) -> Option<i64> {
    if s.len() != 28 || !s.is_ascii() || !s.ends_with('Z') {
        return None;
    }
    let num = |a, b| s.get(a..b)?.parse::<i32>().ok();
    let (y, m, d, h, n, sec) = (
        num(0, 4)?,
        num(5, 7)?,
        num(8, 10)?,
        num(11, 13)?,
        num(14, 16)?,
        num(17, 19)?,
    );
    if !(1970..=9999).contains(&y)
        || !(1..=12).contains(&m)
        || !(1..=31).contains(&d)
        || h > 23
        || n > 59
        || sec > 59
    {
        return None;
    }
    let t = (util::stamp(y, m, d, h, n, sec) + 28800) * T + num(20, 27)? as i64;
    (csv_time(t) == s).then_some(t)
}
fn attempt(body: &str, key: &str) -> i32 {
    let Some(v) = body.split_once(key).map(|(_, b)| b.trim_start()) else {
        return 0;
    };
    v.strip_prefix('=')
        .unwrap_or("")
        .trim_start()
        .trim_start_matches('"')
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .unwrap_or("")
        .parse()
        .unwrap_or(0)
}
impl Reader {
    fn session(&mut self, token: String, name: &str) -> i32 {
        let next = self.data.names.len() as i32;
        let id = *self.ids.entry(token.clone()).or_insert_with(|| {
            self.data.names.push(token);
            next
        });
        if !name.is_empty() {
            self.data.names[id as usize] = name
                .chars()
                .rev()
                .take(5)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
        }
        id
    }
    fn load(&mut self, now: i64) -> Option<()> {
        let name = "reconnect-v1.csv";
        let mut path = util::home().join(name);
        if !path.exists() {
            path = util::legacy().join(name);
        }
        if !path.exists() {
            return Some(());
        }
        if fs::metadata(&path).ok()?.len() > 128 * 1024 * 1024 {
            return None;
        }
        let text = fs::read_to_string(path).ok()?;
        let mut lines = text.trim_start_matches('\u{feff}').lines();
        if ![HEADER, "utc,session_token,log_id,event,attempt"].contains(&lines.next()?) {
            return None;
        }
        for row in lines {
            let f: Vec<_> = row.split(',').collect();
            if !(5..=6).contains(&f.len()) {
                return None;
            }
            let time = parse_time(f[0])?;
            if f[3] == "coverage" {
                self.data.since = time;
                continue;
            }
            if time < (now - 605400) * T {
                continue;
            }
            if f[1].len() != 21
                || !f[1].starts_with('s')
                || !f[1][1..].bytes().all(|b| b.is_ascii_hexdigit())
            {
                return None;
            }
            let session = self.session(f[1].into(), "");
            let kind = KINDS.iter().position(|k| *k == f[3])? as i32;
            let cause = if f.len() == 6 && !f[5].is_empty() {
                CAUSES.iter().position(|s| *s == f[5])? as i32
            } else {
                0
            };
            self.stored.push((
                RetryEvent {
                    time,
                    session,
                    kind,
                    attempt: f[4].parse().ok()?,
                    cause,
                },
                f[2].parse().ok()?,
            ));
        }
        self.data.retries = self.stored.iter().map(|(e, _)| *e).collect();
        self.data.retries.sort_by_key(|e| e.time);
        Some(())
    }
    fn save(&mut self) -> std::io::Result<()> {
        if self.blocked || !self.dirty || self.data.since == 0 {
            return Ok(());
        }
        let mut names = vec![""; self.ids.len()];
        for (s, &i) in &self.ids {
            names[i as usize] = s;
        }
        let path = util::home().join("reconnect-v1.csv");
        fs::create_dir_all(util::home())?;
        let row = |e: &RetryEvent, id: i64| {
            format!(
                "{},{},{},{},{},{}\n",
                csv_time(e.time),
                names[e.session as usize],
                id,
                KINDS[e.kind as usize],
                e.attempt,
                if e.kind == 1 {
                    CAUSES[e.cause as usize]
                } else {
                    ""
                }
            )
        };
        // The first read reconciles rotated logs with the previous archive. Later
        // polls only append to our own unchanged, already verified compact file.
        if self.persisted > 0 && self.persisted < self.stored.len() {
            let attrs = fs::symlink_metadata(&path)?;
            if !attrs.is_file() || attrs.len() != self.saved_size {
                self.blocked = true;
                return Err(std::io::Error::other("本地记录已变化"));
            }
            let mut file = OpenOptions::new().append(true).open(&path)?;
            let mut extra = String::new();
            for (e, id) in &self.stored[self.persisted..] {
                extra.push_str(&row(e, *id));
            }
            file.write_all(extra.as_bytes())?;
            self.saved_size += extra.len() as u64;
            self.persisted = self.stored.len();
            self.dirty = false;
            return Ok(());
        }
        let stage = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = std::io::BufWriter::new(
            OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&stage)?,
        );
        let res = (|| {
            writeln!(
                file,
                "\u{feff}{HEADER}\n{},,0,coverage,0,",
                csv_time(self.data.since)
            )?;
            for (e, id) in &self.stored {
                file.write_all(row(e, *id).as_bytes())?;
            }
            file.flush()?;
            file.get_ref().sync_all()?;
            std::io::Result::Ok(())
        })();
        drop(file);
        if let Err(e) = res.and_then(|_| fs::rename(&stage, &path)) {
            let _ = fs::remove_file(stage);
            return Err(e);
        }
        self.saved_size = fs::metadata(&path)?.len();
        self.persisted = self.stored.len();
        self.dirty = false;
        Ok(())
    }
    fn discover(&mut self, now: i64) -> Result<PathBuf> {
        if self.file.exists() && now < self.refresh {
            return Ok(self.file.clone());
        }
        let mut best = None;
        for path in fs::read_dir(util::codex_home())
            .map_err(|_| "未找到 Codex 目录")?
            .flatten()
            .map(|e| e.path())
        {
            let Some(n) = path
                .file_name()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_prefix("logs_"))
                .and_then(|s| s.strip_suffix(".sqlite"))
            else {
                continue;
            };
            if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let Ok(db) = Database::open(&path) else {
                continue;
            };
            let Ok((_, s, ns)) = db.tail() else {
                continue;
            };
            if db.query(&format!("{QUERY}0")).is_err() {
                continue;
            }
            best = best.max(Some((s, ns, path == self.file, path)));
        }
        self.refresh = now + 12;
        best.map(|(_, _, _, p)| p).ok_or("未找到可读 Codex 日志")
    }
    fn extract(&mut self, path: PathBuf, now: i64) -> Result<bool> {
        let db = Database::open(&path)?;
        let tail = db.tail()?;
        let mut reset = self.file != path
            || tail.0 < self.cursor.0
            || tail.0 == self.cursor.0 && tail != self.cursor;
        if !reset && tail == self.cursor {
            return Ok(false);
        }
        if !reset && self.cursor.0 > 0 {
            let prev = db.query(&format!(
                "SELECT ts,ts_nanos FROM logs WHERE id={}",
                self.cursor.0
            ))?;
            reset = !prev.step()? || prev.int(0) != self.cursor.1 || prev.int(1) != self.cursor.2;
        }
        let cutoff = now - 605400;
        let filter = if reset {
            format!("ts>={cutoff} AND (ts>={} OR target IN ('codex_core::responses_retry','feedback_tags','codex_core::client'))",now-86400)
        } else {
            format!("id>{}", self.cursor.0)
        };
        let rows = db.query(&format!(
            "{QUERY}{filter} AND id<={} ORDER BY id ASC",
            tail.0
        ))?;
        let mut batch = Vec::new();
        while rows.step()? {
            let Some(time) = rows
                .int(1)
                .checked_mul(T)
                .and_then(|t| t.checked_add(rows.int(2) / 100))
            else {
                continue;
            };
            if time > (now + 600) * T || time < cutoff * T {
                continue;
            }
            batch.push((
                rows.int(0),
                time,
                rows.text(3),
                rows.int(4) as i32,
                rows.text(5),
            ));
        }
        type Key = (i64, i32, i32, i32);
        let mut seen = HashMap::<Key, Vec<usize>>::new();
        if reset {
            self.persisted = 0;
            let first = db.query("SELECT min(ts) FROM logs")?;
            let since = if first.step()? && first.int(0) > 0 {
                first.int(0).min(now) * T
            } else {
                now * T
            };
            if self.data.since == 0
                || since < self.data.since
                || !self.stored.iter().any(|(r, _)| r.time >= since)
            {
                self.data.since = since;
                self.dirty = true;
            }
            for (i, (r, _)) in self.stored.iter().enumerate().rev() {
                seen.entry((r.time, r.session, r.kind, r.attempt))
                    .or_default()
                    .push(i);
            }
            self.pairs.clear();
            self.data.hits.clear();
        }
        let changed = reset || !batch.is_empty();
        for (row, time, key, kind, body) in batch {
            let id = if let Some(&id) = self.tokens.get(&key) {
                id
            } else {
                let digest = hash(key.as_bytes());
                if digest.is_empty() {
                    return Err("会话标识转换失败");
                }
                let id = self.session(format!("s{}", &digest[..20]), &key);
                self.tokens.insert(key, id);
                id
            };
            let pair = self.pairs.entry(id).or_default();
            let ev = journal::parse(
                kind,
                &body,
                pair.start.map_or(-1, |t| time - t),
                pair.request.map_or(-1, |(t, _)| time - t),
                pair.request.is_some_and(|(_, ws)| ws),
            );
            if ev.kind == 0 {
                continue;
            }
            let n = if kind == 1 {
                attempt(&body, "retries")
            } else {
                0
            };
            if kind <= 3 {
                let r = RetryEvent {
                    time,
                    session: id,
                    kind,
                    attempt: n,
                    cause: ev.cause,
                };
                if let Some(i) = seen.get_mut(&(time, id, kind, n)).and_then(Vec::pop) {
                    if self.stored[i].0.cause == 0 && ev.cause != 0 {
                        self.stored[i].0.cause = ev.cause;
                        self.dirty = true;
                    }
                } else {
                    if self
                        .stored
                        .last()
                        .is_some_and(|(last, _)| last.time > r.time)
                    {
                        self.persisted = 0;
                    }
                    self.stored.push((r, row));
                    self.dirty = true;
                }
            }
            if time < (now - 86400) * T {
                continue;
            }
            if ev.flags & 1 != 0 {
                pair.start = Some(time);
            }
            if ev.flags & 2 != 0 {
                pair.start = None;
            }
            if ev.flags & 4 != 0 {
                pair.request = Some((time, ev.flags & 16 != 0));
            }
            if ev.flags & 8 != 0 {
                pair.request = None;
            }
            let limit = if kind == 1 {
                attempt(&body, "max_retries")
            } else {
                0
            };
            self.data.hits.push(Hit {
                time,
                id,
                ev,
                n,
                limit,
            });
        }
        self.cursor = tail;
        self.file = path;
        if changed {
            self.data.hits.sort_by_key(|e| e.time);
            if self.dirty {
                self.stored.sort_by_key(|(r, _)| r.time);
                self.data.retries = self.stored.iter().map(|(r, _)| *r).collect();
            }
        }
        Ok(changed)
    }
    pub(super) fn poll(&mut self, now: i64) -> (Option<Data>, String) {
        let mut changed = false;
        if !self.loaded {
            self.loaded = true;
            self.day = now / 86400;
            if self.load(now).is_none() {
                self.blocked = true;
                self.stored.clear();
                self.data = Data::default();
                self.ids.clear();
            }
            changed = true;
        }
        let mut message = String::new();
        let result = self.discover(now).and_then(|file| {
            if self.file != file && self.file.exists() {
                let _ = self.extract(self.file.clone(), now);
            }
            self.extract(file, now)
        });
        match result {
            Ok(v) => changed |= v,
            Err(e) => {
                message = e.into();
                self.refresh = 0;
            }
        }
        if self.day != now / 86400 {
            self.day = now / 86400;
            self.persisted = 0;
            self.stored.retain(|(r, _)| r.time >= (now - 605400) * T);
            self.data.retries.retain(|r| r.time >= (now - 605400) * T);
            self.dirty = true;
            changed = true;
        }
        let before = self.data.hits.len();
        self.data.hits.retain(|e| e.time >= (now - 86400) * T);
        changed |= self.data.hits.len() != before;
        if self.blocked {
            message = "本地记录不可读，已保留原文件".into();
        } else if self.dirty && changed && self.save().is_err() {
            message = "记录未保存，暂用内存".into();
        }
        (changed.then(|| self.data.clone()), message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sqlite_projection_and_incremental_pairing() {
        let home = std::env::var_os("CODEX_PULSE_HOME")
            .map(PathBuf::from)
            .expect("isolated test profile");
        assert!(home.is_absolute());
        fs::create_dir_all(&home).unwrap();
        let path = home.join(format!(
            "fixture-journal-{}-{}.db",
            std::process::id(),
            util::now()
        ));
        assert!(!path.exists());
        let name = CString::new(path.to_str().unwrap()).unwrap();
        let mut handle = 0;
        assert_eq!(
            unsafe { sqlite3_open_v2(name.as_ptr(), &mut handle, 6, 0) },
            0
        );
        let db = Database(handle);
        let exec = |sql: &str| assert!(!db.query(sql).unwrap().step().unwrap());
        exec("CREATE TABLE logs(id INTEGER PRIMARY KEY, ts INTEGER, ts_nanos INTEGER,thread_id TEXT,target TEXT,feedback_log_body TEXT)");
        let t = util::now();
        exec(&format!(
            r#"INSERT INTO logs VALUES
   (1,{t},0,'a','feedback_tags','endpoint="/responses" transport="responses_websocket"'),
   (2,{t},500000000,'a','codex_core::stream_events_utils','Output item item_type= text'),
   (3,{t},600000000,'b','codex_core::responses_retry','retrying response stream retries=1 max_retries=5 status=429')"#
        ));
        let mut reader = Reader::default();
        assert!(reader.extract(path.clone(), t + 1).unwrap());
        assert_eq!(reader.data.retries.len(), 2);
        assert_eq!(reader.data.hits[1].ev.duration, 500.);
        assert_ne!(reader.data.hits[1].ev.flags & 16, 0);
        assert_eq!(reader.data.hits[2].ev.status, 429);
        assert!(!reader.extract(path.clone(), t + 1).unwrap());
        exec(&format!("INSERT INTO logs VALUES (4,{t},900000000,'b','codex_core::responses_retry','retrying response stream retries=2 max_retries=5')"));
        assert!(reader.extract(path.clone(), t + 1).unwrap());
        assert_eq!(reader.data.retries.len(), 3);
        assert_eq!(reader.data.retries[2].attempt, 2);
        assert_eq!(parse_time(&csv_time(t * T + 45)), Some(t * T + 45));
        let summary = Summary::read(&reader.data, t + 1, 1, -1);
        assert_eq!(summary.w.total.rounds, 1);
        assert_eq!(summary.w.total.attempts, 2);
        drop(db);
        fs::remove_file(path).unwrap();
    }
}
