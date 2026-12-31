use std::{
    env,
    ffi::c_void,
    path::PathBuf,
    ptr,
    time::{SystemTime, UNIX_EPOCH},
};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptOpenAlgorithmProvider(
        handle: *mut usize,
        alg: *const u16,
        provider: usize,
        flags: u32,
    ) -> i32;
    fn BCryptHash(
        handle: usize,
        key: usize,
        nkey: u32,
        data: *const u8,
        len: u32,
        out: *mut u8,
        nout: u32,
    ) -> i32;
    fn BCryptCloseAlgorithmProvider(handle: usize, flags: u32) -> i32;
}
pub(crate) fn sha256(key: &[u8]) -> String {
    let mut d = [0u8; 32];
    let mut h = 0;
    unsafe {
        if BCryptOpenAlgorithmProvider(
            &mut h,
            "SHA256\0".encode_utf16().collect::<Vec<_>>().as_ptr(),
            0,
            0,
        ) != 0
        {
            return String::new();
        }
        let rc = BCryptHash(h, 0, 0, key.as_ptr(), key.len() as u32, d.as_mut_ptr(), 32);
        BCryptCloseAlgorithmProvider(h, 0);
        if rc != 0 {
            return String::new();
        }
    }
    d.iter().map(|v| format!("{v:02X}")).collect()
}
pub fn sample() -> bool {
    static FLAG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FLAG.get_or_init(|| {
        env::args().any(|v| v == "--sample") && env::var_os("CODEX_PULSE_HOME").is_some()
    })
}
pub fn home() -> PathBuf {
    env::var_os("CODEX_PULSE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_exe().unwrap().parent().unwrap().join("数据"))
}
pub fn legacy() -> PathBuf {
    if env::var_os("CODEX_PULSE_HOME").is_some() {
        home()
    } else {
        PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default()).join("CodexPulse")
    }
}
pub fn codex_home() -> PathBuf {
    env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default()).join(".codex")
        })
}
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
pub fn local(t: i64) -> (i32, i32, i32, i32, i32, i32) {
    #[link(name = "kernel32")]
    extern "system" {
        fn FileTimeToLocalFileTime(input: *const i64, output: *mut i64) -> i32;
    }
    let utc = (t + 11644473600).saturating_mul(10_000_000);
    let mut wall = 0;
    if unsafe { FileTimeToLocalFileTime(&utc, &mut wall) } == 0 {
        return date(t);
    }
    date(wall / 10_000_000 - 11644473600 - 28800)
}
pub fn date(t: i64) -> (i32, i32, i32, i32, i32, i32) {
    let t = t + 28800;
    let sec = t.rem_euclid(86400) as i32;
    let z = t.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let day = z - era * 146097;
    let y = (day - day / 1460 + day / 36524 - day / 146096) / 365;
    let doy = day - 365 * y - y / 4 + y / 100;
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (
        (era * 400 + y + i64::from(m <= 2)) as i32,
        m as i32,
        d as i32,
        sec / 3600,
        sec / 60 % 60,
        sec % 60,
    )
}
pub fn stamp(y: i32, m: i32, d: i32, h: i32, min: i32, s: i32) -> i64 {
    let y = y as i64 - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let year = y - era * 400;
    let mp = m as i64 + if m > 2 { -3 } else { 9 };
    let days = era * 146097 + year * 365 + year / 4 - year / 100 + (153 * mp + 2) / 5 + d as i64
        - 1
        - 719468;
    days * 86400 + (h as i64 - 8) * 3600 + min as i64 * 60 + s as i64
}
type P = *mut c_void;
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
    fn WinHttpReadData(r: P, b: *mut u8, n: u32, read: &mut u32) -> i32;
    fn WinHttpCloseHandle(h: P) -> i32;
}
struct Req(P);
impl Drop for Req {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn req(p: P) -> Result<Req, String> {
    if p.is_null() {
        Err(std::io::Error::last_os_error().to_string())
    } else {
        Ok(Req(p))
    }
}
pub fn http(url: &str) -> Result<Vec<u8>, String> {
    http_extra(url, None, None)
}
pub fn http_extra(url: &str, form: Option<&str>, referer: Option<&str>) -> Result<Vec<u8>, String> {
    let uri = url.strip_prefix("https://").ok_or("需要 HTTPS")?;
    let (domain, route) = uri.split_once('/').ok_or("缺少请求路径")?;
    let n = ptr::null_mut();
    let err = || std::io::Error::last_os_error().to_string();
    unsafe {
        let s = req(WinHttpOpen(
            wide("Mozilla/5.0 (Windows NT 10.0; Win64; x64) CodexPulse/2.0").as_ptr(),
            4,
            n,
            n,
            0,
        ))?;
        WinHttpSetTimeouts(s.0, 5000, 6000, 8000, 12000);
        let c = req(WinHttpConnect(s.0, wide(domain).as_ptr(), 443, 0))?;
        let refer = referer.map(wide);
        let r = req(WinHttpOpenRequest(
            c.0,
            wide(if form.is_some() { "POST" } else { "GET" }).as_ptr(),
            wide(&format!("/{route}")).as_ptr(),
            n,
            refer.as_ref().map_or(ptr::null(), |s| s.as_ptr()),
            n,
            0x00800000,
        ))?;
        let head = wide(if form.is_some() {
            "Content-Type: application/x-www-form-urlencoded\r\n"
        } else {
            "Accept: */*\r\n"
        });
        let b = form.unwrap_or("").as_bytes();
        if WinHttpSendRequest(
            r.0,
            head.as_ptr(),
            (head.len() - 1) as u32,
            b.as_ptr(),
            b.len() as u32,
            b.len() as u32,
            0,
        ) == 0
            || WinHttpReceiveResponse(r.0, n) == 0
        {
            return Err(err());
        }
        let mut code = 0;
        let mut len = 4;
        if WinHttpQueryHeaders(r.0, 0x20000013, n, &mut code, &mut len, n) == 0
            || !(200..300).contains(&code)
        {
            return Err(format!("HTTP {code}"));
        }
        let mut data = vec![];
        let mut buf = [0; 16384];
        loop {
            let mut got = 0;
            if WinHttpReadData(r.0, buf.as_mut_ptr(), buf.len() as u32, &mut got) == 0 {
                return Err(err());
            }
            if got == 0 {
                break;
            }
            if data.len() > 16_777_216 {
                return Err("响应过大".into());
            }
            data.extend_from_slice(&buf[..got as usize]);
        }
        Ok(data)
    }
}
#[link(name = "user32")]
extern "system" {
    fn GetActiveWindow() -> isize;
    fn OpenClipboard(h: isize) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(fmt: u32, h: isize) -> isize;
}
#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(f: u32, n: usize) -> isize;
    fn GlobalLock(h: isize) -> *mut u16;
    fn GlobalUnlock(h: isize) -> i32;
    fn GlobalFree(h: isize) -> isize;
}
pub fn clipboard(s: &str) -> bool {
    unsafe {
        let text = wide(s);
        let h = GlobalAlloc(2, text.len() * 2);
        if h == 0 {
            return false;
        }
        let p = GlobalLock(h);
        if p.is_null() {
            GlobalFree(h);
            return false;
        }
        ptr::copy_nonoverlapping(text.as_ptr(), p, text.len());
        GlobalUnlock(h);
        let ok = if OpenClipboard(GetActiveWindow()) != 0 {
            let ok = EmptyClipboard() != 0 && SetClipboardData(13, h) != 0;
            CloseClipboard();
            ok
        } else {
            false
        };
        if !ok {
            GlobalFree(h);
        }
        ok
    }
}
#[test]
fn calendar_roundtrip() {
    for y in 1900..=2100 {
        for m in 1..=12 {
            let v = (y, m, 16, 23, 51, 42);
            assert_eq!(date(stamp(y, m, 16, 23, 51, 42)), v)
        }
    }
}
