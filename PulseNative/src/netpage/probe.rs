use super::*;
use crate::util::wide;
use std::{
    ffi::c_void,
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
type P = *mut c_void;
#[repr(C)]
struct Process {
    size: u32,
    usage: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    name: [u16; 260],
}
#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
    fn Process32FirstW(handle: isize, entry: *mut Process) -> i32;
    fn Process32NextW(handle: isize, entry: *mut Process) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn QueryFullProcessImageNameW(p: isize, flags: u32, path: *mut u16, len: *mut u32) -> i32;
    fn CloseHandle(h: isize) -> i32;
    fn QueryPerformanceFrequency(q: *mut i64) -> i32;
    fn ReplaceFileW(
        target: *const u16,
        stage: *const u16,
        backup: *const u16,
        flags: u32,
        a: P,
        b: P,
    ) -> i32;
}
#[link(name = "wininet")]
extern "system" {
    fn InternetGetConnectedState(flags: *mut u32, reserved: u32) -> i32;
}
#[derive(Default, Clone)]
pub(super) struct Machine {
    pub count: usize,
    pub offline: bool,
    exe: PathBuf,
}
pub(super) fn machine() -> Machine {
    let mut m = Machine::default();
    unsafe {
        m.offline = InternetGetConnectedState(&mut 0, 0) == 0;
        let snap = CreateToolhelp32Snapshot(2, 0);
        if snap == -1 {
            return m;
        }
        let mut e: Process = std::mem::zeroed();
        e.size = std::mem::size_of::<Process>() as u32;
        let mut ok = Process32FirstW(snap, &mut e);
        while ok != 0 {
            if e.name[9] == 0
                && String::from_utf16_lossy(&e.name[..9]).eq_ignore_ascii_case("codex.exe")
            {
                m.count += 1;
                let proc = OpenProcess(0x1000, 0, e.pid);
                if proc != 0 {
                    let mut path = [0u16; 2048];
                    let mut size = 2048;
                    if QueryFullProcessImageNameW(proc, 0, path.as_mut_ptr(), &mut size) != 0 {
                        let p = String::from_utf16_lossy(&path[..size as usize]);
                        let low = p.to_ascii_lowercase();
                        if low.contains(r"\windowsapps\openai.codex_")
                            && low.ends_with(r"\app\resources\codex.exe")
                        {
                            m.exe = p.into();
                        }
                    }
                    CloseHandle(proc);
                }
            }
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    m
}
#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(agent: *const u16, proxy: u32, p: P, b: P, f: u32) -> P;
    fn WinHttpConnect(s: P, host: *const u16, port: u16, reserved: u32) -> P;
    fn WinHttpOpenRequest(
        c: P,
        method: *const u16,
        path: *const u16,
        v: P,
        refer: *const u16,
        a: P,
        flags: u32,
    ) -> P;
    fn WinHttpSendRequest(
        r: P,
        head: *const u16,
        n: u32,
        b: *const u8,
        len: u32,
        total: u32,
        ctx: usize,
    ) -> i32;
    fn WinHttpSetTimeouts(r: P, a: i32, b: i32, c: i32, d: i32) -> i32;
    fn WinHttpReceiveResponse(r: P, x: P) -> i32;
    fn WinHttpQueryHeaders(r: P, info: u32, name: P, buf: *mut u32, n: &mut u32, i: P) -> i32;
    fn WinHttpQueryOption(r: P, opt: u32, buf: P, len: *mut u32) -> i32;
    fn WinHttpCloseHandle(h: P) -> i32;
}
struct Handle(P);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}
#[repr(C)]
struct Timings {
    count: u32,
    values: [u64; 64],
}
#[derive(Clone, Default)]
pub(super) struct Check {
    pub at: i64,
    pub dns: Option<i32>,
    pub tcp: Option<i32>,
    pub proxy: Option<i32>,
    pub tls: Option<i32>,
    pub status: u32,
    pub error: i32,
    pub elapsed: i32,
    pub note: String,
}
impl Check {
    pub fn total(&self) -> Option<i32> {
        self.tls
            .map(|t| t + self.tcp.unwrap_or(0) + self.proxy.unwrap_or(0))
    }
    pub fn failed(&self) -> usize {
        match self.error {
            0 => 0,
            12007 => 2,
            12029 | 12030 => 3,
            12175 | 12037 | 12038 | 12045 => 5,
            _ if self.tls.is_some() => 7,
            _ => 3,
        }
    }
    pub fn restricted(&self) -> bool {
        matches!(self.status, 429 | 403)
    }
    pub fn read(&self) -> String {
        if self.status != 0 {
            format!("HTTP {}", self.status)
        } else if self.error == 12002 {
            "请求超时".into()
        } else if self.error != 0 {
            format!("连接异常 · {}", self.error)
        } else {
            "未测".into()
        }
    }
}
struct Connection {
    link: Handle,
    _session: Handle,
}
impl Connection {
    fn open() -> Self {
        unsafe {
            let n = null_mut();
            let s = Handle(WinHttpOpen(wide("Codex Pulse/2.0").as_ptr(), 4, n, n, 0));
            WinHttpSetTimeouts(s.0, 4000, 5000, 6000, 8000);
            let link = Handle(WinHttpConnect(s.0, wide("chatgpt.com").as_ptr(), 443, 0));
            Self { link, _session: s }
        }
    }
    fn probe(&self) -> Check {
        unsafe {
            let n = null_mut();
            let mut r = Check::default();
            let req = Handle(WinHttpOpenRequest(
                self.link.0,
                wide("HEAD").as_ptr(),
                wide("/").as_ptr(),
                n,
                n.cast(),
                n,
                0x00800000,
            ));
            let clock = Instant::now();
            if req.0.is_null()
                || WinHttpSendRequest(req.0, n.cast(), 0, n.cast(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(req.0, n) == 0
                || WinHttpQueryHeaders(req.0, 0x20000013, n, &mut r.status, &mut 4, n) == 0
            {
                r.error = std::io::Error::last_os_error().raw_os_error().unwrap_or(-1);
            }
            r.at = util::now();
            r.elapsed = clock.elapsed().as_millis() as i32;
            // WINHTTP_REQUEST_TIMES entries are QPC ticks, not wall-clock milliseconds.
            let mut t = Timings {
                count: 36,
                values: [0; 64],
            };
            let mut len = std::mem::size_of::<Timings>() as u32;
            let mut freq = 0;
            if WinHttpQueryOption(req.0, 142, (&mut t as *mut Timings).cast(), &mut len) != 0
                && QueryPerformanceFrequency(&mut freq) != 0
                && freq > 0
            {
                let span = |a: usize, b: usize| {
                    let first = t.values[a];
                    let end = t.values[b];
                    if first > 0 && end >= first {
                        Some(((end - first) as f64 * 1000. / freq as f64).round() as i32)
                    } else {
                        None
                    }
                };
                r.dns = span(5, 6);
                r.tcp = span(7, 8);
                r.proxy = span(28, 29);
                r.tls = span(9, 14).or_else(|| span(9, 12)).or_else(|| span(9, 10));
                if let Some(ms) = span(17, 25) {
                    r.elapsed = ms;
                }
            }
            r
        }
    }
}
pub(super) struct Task {
    pub mode: i32,
    pub cancel: Arc<AtomicBool>,
}
pub(super) fn run(input: mpsc::Receiver<Task>, output: mpsc::Sender<(i32, Check)>) {
    let mut link = None;
    for task in input {
        if task.mode == 5 {
            link = None;
            continue;
        }
        let mut result = if task.mode == 3 {
            Check::default()
        } else {
            if task.mode != 4 {
                link = None;
            }
            link.get_or_insert_with(Connection::open).probe()
        };
        if result.error != 0 || result.restricted() {
            link = None;
        }
        if matches!(task.mode, 1..=3) {
            let exe = machine().exe;
            result.note = if task.mode == 1 {
                doctor(&exe, false, &task.cancel).message()
            } else {
                change(task.mode == 3, &exe, &result, &task.cancel).unwrap_or_else(|v| v.into())
            };
        }
        if output.send((task.mode, result)).is_err() {
            break;
        }
    }
}
#[derive(PartialEq)]
enum Outcome {
    Success(bool),
    Rejected(i32),
    Failure,
    Unknown,
    Cancelled,
}
impl Outcome {
    fn message(&self) -> String {
        match self {
            Self::Success(true) => "官方对照 · 握手成功 HTTP 101 · 跟随系统代理已开启".into(),
            Self::Success(false) => "官方对照 · 握手成功 HTTP 101".into(),
            Self::Rejected(n) => format!("官方对照 · HTTP {n} · 请检查账号或网关"),
            Self::Failure => "官方对照 · WebSocket 握手失败".into(),
            Self::Cancelled => "已取消检测".into(),
            Self::Unknown => "未找到官方 Codex 或无法识别握手结果".into(),
        }
    }
}
fn doctor(exe: &Path, enabled: bool, cancel: &AtomicBool) -> Outcome {
    if !exe.is_file() || util::sample() {
        return Outcome::Unknown;
    }
    let mut cmd = Command::new(exe);
    cmd.args(["doctor", "--network-only", "--no-color", "--ascii"])
        .creation_flags(0x08000000)
        .env("CODEX_HOME", util::codex_home())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if enabled {
        cmd.args(["--enable", "respect_system_proxy"]);
    }
    let Ok(mut proc) = cmd.spawn() else {
        return Outcome::Unknown;
    };
    fn collect(reader: impl Read + Send + 'static) -> thread::JoinHandle<String> {
        thread::spawn(move || {
            let mut v = Vec::new();
            let _ = reader.take(65536).read_to_end(&mut v);
            String::from_utf8_lossy(&v).to_lowercase()
        })
    }
    let out = collect(proc.stdout.take().unwrap());
    let err = collect(proc.stderr.take().unwrap());
    let start = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) || start.elapsed() > Duration::from_secs(55) {
            let _ = proc.kill();
            let _ = proc.wait();
            return Outcome::Cancelled;
        }
        match proc.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(_) => return Outcome::Unknown,
        }
    }
    let text = out.join().unwrap_or_default() + &err.join().unwrap_or_default();
    let line = text
        .lines()
        .find(|l| {
            l.split_once(']')
                .is_some_and(|(_, t)| t.trim().starts_with("websocket "))
        })
        .unwrap_or("");
    let code = crate::journal::classify(line).0;
    if code > 0 {
        return Outcome::Rejected(code);
    }
    if line.contains("[ok]") && line.contains("connected") && line.contains("101") {
        return Outcome::Success(
            text.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .contains("respect system proxy enabled"),
        );
    }
    if ["failed", "error", "timed out", "rejected"]
        .iter()
        .any(|s| line.contains(*s))
    {
        Outcome::Failure
    } else {
        Outcome::Unknown
    }
}
fn edit(before: &str) -> Option<String> {
    if before.contains("\"\"\"") || before.contains("'''") {
        return None;
    }
    let mut offset = 0;
    let mut found = None;
    let mut in_features = false;
    let mut place = None;
    for line in before.split_inclusive('\n') {
        let code = line.split('#').next()?.trim();
        if code.starts_with('[') {
            in_features = code == "[features]";
            if in_features {
                if place.is_some() {
                    return None;
                }
                place = Some(offset + line.len());
            }
        }
        if code.contains("respect_system_proxy") {
            let (k, v) = code.split_once('=')?;
            if k.trim() != "respect_system_proxy"
                || !in_features
                || found.is_some()
                || !matches!(v.trim(), "true" | "false")
            {
                return None;
            }
            let pos = offset + line.find(v.trim())?;
            found = Some((pos, pos + v.trim().len()));
        }
        offset += line.len();
    }
    let mut out = before.to_owned();
    if let Some((a, b)) = found {
        out.replace_range(a..b, "true");
    } else {
        let p = place?;
        if !before[..p].ends_with('\n') {
            return None;
        }
        out.insert_str(
            p,
            if before[..p].ends_with("\r\n") {
                "respect_system_proxy = true\r\n"
            } else {
                "respect_system_proxy = true\n"
            },
        );
    }
    Some(out)
}
type Safe<T> = Result<T, &'static str>;
fn read(path: &Path) -> Safe<String> {
    if !path.is_absolute()
        || path
            .ancestors()
            .any(|p| fs::symlink_metadata(p).map_or(true, |m| m.file_attributes() & 1024 != 0))
        || fs::metadata(path).map_or(true, |m| m.len() > 2000000 || m.permissions().readonly())
    {
        return Err("配置路径或权限无法安全确认");
    }
    fs::read_to_string(path).map_err(|_| "配置读取失败")
}
fn replace(path: &Path, before: &str, after: &str, undo: bool) -> Safe<PathBuf> {
    let error = "配置已变化或写入失败，请检查备份";
    let digest = log::hash(after.as_bytes());
    if digest.is_empty() {
        return Err("无法验证新配置");
    }
    let tag = format!("{}-{}", util::now(), std::process::id());
    let dir = path.parent().ok_or(error)?;
    let backup = dir.join(format!(
        "config.toml.pulse-{}-{tag}-{digest}.bak",
        if undo { "revert" } else { "before" }
    ));
    let temp = dir.join(format!("config.toml.{tag}.tmp"));
    let _lock = OpenOptions::new()
        .read(true)
        .share_mode(5)
        .open(path)
        .map_err(|_| error)?;
    if read(path)? != before || backup.exists() {
        return Err(error);
    }
    let mut stage = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)
        .map_err(|_| error)?;
    let saved = stage
        .write_all(after.as_bytes())
        .and_then(|_| stage.sync_all());
    drop(stage);
    let ptr = |p: &Path| wide(&p.to_string_lossy());
    if saved.is_err()
        || read(&temp)? != after
        || read(path)? != before
        || unsafe {
            ReplaceFileW(
                ptr(path).as_ptr(),
                ptr(&temp).as_ptr(),
                ptr(&backup).as_ptr(),
                0,
                null_mut(),
                null_mut(),
            ) == 0
        }
    {
        let _ = fs::remove_file(temp);
        return Err(error);
    }
    if read(&backup)? != before || read(path)? != after {
        return Err(error);
    }
    Ok(backup)
}
fn change(undo: bool, exe: &Path, check: &Check, cancel: &AtomicBool) -> Safe<String> {
    if std::env::var_os("CODEX_PULSE_HOME").is_some()
        || std::env::args().any(|s| s == "--no-tray" || s == "--sample")
    {
        return Err("隔离模式 · 不改写配置");
    }
    let home = util::codex_home();
    let path = home.join("config.toml");
    if undo {
        let current = read(&path)?;
        let suffix = format!("-{}.bak", log::hash(current.as_bytes()));
        let file = fs::read_dir(&home)
            .map_err(|_| "备份目录不可用")?
            .flatten()
            .filter(|e| {
                let name = e.file_name();
                let name = name.to_string_lossy();
                name.starts_with("config.toml.pulse-before-") && name.ends_with(&suffix)
            })
            .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
            .ok_or("没有可安全撤销的优化")?;
        let original = read(&file.path())?;
        if edit(&original).as_ref() != Some(&current) {
            return Err("配置已变化 · 不覆盖");
        }
        replace(&path, &current, &original, true)?;
        return Ok("已恢复原配置，完全重启 Codex 后生效".into());
    }
    if check.restricted() {
        return Err("对照请求受限，暂不改动");
    }
    match doctor(exe, false, cancel) {
        Outcome::Success(_) => return Err("官方握手成功，无需更改配置"),
        Outcome::Failure => {}
        other => return Ok(other.message()),
    }
    if check.proxy.is_none() || check.tls.is_none() {
        return Err("代理隧道或 TLS 未验证，未改配置");
    }
    let original = read(&path)?;
    let changed = edit(&original).ok_or("配置布局无法安全编辑，未改配置")?;
    if changed == original {
        return Err("已跟随系统代理，请检查代理节点与 WSS 支持");
    }
    if doctor(exe, true, cancel) != Outcome::Success(true)
        || doctor(exe, false, cancel) != Outcome::Failure
        || doctor(exe, true, cancel) != Outcome::Success(true)
        || cancel.load(Ordering::Relaxed)
    {
        return Err("代理握手改善不确定或已取消，保留原配置");
    }
    replace(&path, &original, &changed, false)?;
    if doctor(exe, false, cancel) == Outcome::Success(true) && !cancel.load(Ordering::Relaxed) {
        return Ok("已备份并启用系统代理，复测 101 · 重启 Codex 后观察".into());
    }
    replace(&path, &changed, &original, true)?;
    Ok("复测未通过，已自动恢复原配置".into())
}
#[test]
fn editor() {
    assert_eq!(
        edit("[features]\r\nrespect_system_proxy = false # test\r\n").unwrap(),
        "[features]\r\nrespect_system_proxy = true # test\r\n"
    );
    assert!(edit("[x]\nrespect_system_proxy=false").is_none());
    assert!(edit("[features]\n[features]\n").is_none());
}
