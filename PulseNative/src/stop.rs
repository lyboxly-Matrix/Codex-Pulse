//! A confirmation refers only to the sampled instances. Open and validate
//! the whole batch before any action. Never elevate, kill a process tree or
//! escalate a close request into a forced termination.
use std::{collections::HashMap, mem::size_of, time::Instant};
type H = isize;
const CHANGED: &str = "应用已变化，请重新选择";
const PROTECTED: &str = "系统或受保护的进程，不能结束";
const UNKNOWN: &str = "无法确认身份或权限不足，未操作";
const OTHER: &str = "仅可结束本账户当前会话中的应用";
const WAIT_TIMEOUT: u32 = 258;
const SHARED: &[&str] = &[
    "explorer.exe",
    "sihost.exe",
    "winlogon.exe",
    "svchost.exe",
    "csrss.exe",
    "lsass.exe",
    "services.exe",
    "dwm.exe",
    "smss.exe",
    "wininit.exe",
    "taskhostw.exe",
    "dllhost.exe",
    "runtimebroker.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "searchhost.exe",
    "applicationframehost.exe",
    "securityhealthsystray.exe",
    "msmpeng.exe",
    "msedgewebview2.exe",
    "securityhealthservice.exe",
    "codex pulse.exe",
    "codex-pulse.exe",
    "codex-pulse-native.exe",
];
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> H;
    fn GetWindowsDirectoryW(path: *mut u16, len: u32) -> u32;
    fn GetLastError() -> u32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> H;
    fn CloseHandle(h: H) -> i32;
    fn GetProcessId(h: H) -> u32;
    fn GetProcessTimes(
        h: H,
        created: *mut i64,
        exit: *mut i64,
        kernel: *mut i64,
        user: *mut i64,
    ) -> i32;
    fn ProcessIdToSessionId(pid: u32, out: *mut u32) -> i32;
    fn QueryFullProcessImageNameW(h: H, flags: u32, path: *mut u16, len: *mut u32) -> i32;
    fn IsProcessCritical(h: H, critical: *mut i32) -> i32;
    fn GetProcessInformation(h: H, kind: u32, info: *mut u32, bytes: u32) -> i32;
    fn WaitForSingleObject(h: H, ms: u32) -> u32;
    fn TerminateProcess(h: H, exit: u32) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(h: H, access: u32, token: *mut H) -> i32;
    fn GetTokenInformation(
        token: H,
        kind: u32,
        data: *mut usize,
        bytes: u32,
        length: *mut u32,
    ) -> i32;
    fn EqualSid(a: usize, b: usize) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn EnumWindows(callback: unsafe extern "system" fn(H, isize) -> i32, data: isize) -> i32;
    fn GetWindowThreadProcessId(w: H, pid: *mut u32) -> u32;
    fn IsWindowVisible(w: H) -> i32;
    fn IsWindowEnabled(w: H) -> i32;
    fn GetWindow(w: H, kind: u32) -> H;
    fn GetWindowLongW(w: H, index: i32) -> i32;
    fn PostMessageW(w: H, msg: u32, wp: usize, lp: isize) -> i32;
}
struct Handle(H);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn path_allowed(file: &str, windows: &str, own: &str) -> bool {
    let bytes = file.as_bytes();
    if bytes.len() < 7
        || !bytes[0].is_ascii_alphabetic()
        || &bytes[1..3] != b":\\"
        || file[2..].contains([':', '/', '<', '>', '|', '?', '*', '"'])
        || file.chars().any(char::is_control)
        || file[3..]
            .split('\\')
            .any(|part| part.is_empty() || part.ends_with([' ', '.']))
    {
        return false;
    }
    let name = file.rsplit('\\').next().unwrap_or("");
    if windows.is_empty()
        || own.is_empty()
        || !file.to_ascii_lowercase().ends_with(".exe")
        || file.eq_ignore_ascii_case(own)
        || file.to_ascii_lowercase().starts_with(&format!(
            "{}\\",
            windows.trim_end_matches('\\').to_ascii_lowercase()
        ))
        || SHARED.iter().any(|v| name.eq_ignore_ascii_case(v))
    {
        return false;
    }
    true
}
fn ordinary(h: H) -> bool {
    let (mut critical, mut protection) = (1, 0);
    unsafe {
        IsProcessCritical(h, &mut critical) != 0
            && critical == 0
            && GetProcessInformation(h, 7, &mut protection, 4) != 0
            && protection == 0xfffffffe
    }
}
type ResultOf<T> = Result<T, &'static str>;
fn session(pid: u32) -> ResultOf<u32> {
    let mut id = 0;
    if unsafe { ProcessIdToSessionId(pid, &mut id) } == 0 || id == 0 {
        return Err(UNKNOWN);
    }
    Ok(id)
}
// TOKEN_USER starts with SID_AND_ATTRIBUTES; keep its embedded SID pointer
// valid by never moving the backing storage out of its Box.
fn owner(h: H) -> ResultOf<Box<[usize; 16]>> {
    let mut token = 0;
    if unsafe { OpenProcessToken(h, 8, &mut token) } == 0 {
        return Err(UNKNOWN);
    }
    let token = Handle(token);
    let mut buf = Box::new([0usize; 16]);
    let mut n = 0;
    if unsafe {
        GetTokenInformation(
            token.0,
            1,
            buf.as_mut_ptr(),
            size_of::<[usize; 16]>() as u32,
            &mut n,
        )
    } == 0
        || buf[0] == 0
    {
        return Err(UNKNOWN);
    }
    Ok(buf)
}
fn image(h: H) -> ResultOf<String> {
    let mut s = vec![0u16; 32768];
    let mut n = s.len() as u32;
    if unsafe { QueryFullProcessImageNameW(h, 0, s.as_mut_ptr(), &mut n) } == 0 {
        return Err(UNKNOWN);
    }
    let path = String::from_utf16(&s[..n as usize]).map_err(|_| UNKNOWN)?;
    Ok(path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned())
}
#[derive(Default)]
struct Batch {
    targets: HashMap<u32, Handle>,
    windows: usize,
    sent: usize,
}
fn collect(path: &str, members: &[(u32, i64)], force: bool) -> ResultOf<Batch> {
    let this = std::process::id();
    let current = unsafe { GetCurrentProcess() };
    let mut buf = vec![0u16; 32768];
    let len = unsafe { GetWindowsDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if len == 0 || len >= buf.len() {
        return Err(UNKNOWN);
    }
    let win = String::from_utf16(&buf[..len]).map_err(|_| UNKNOWN)?;
    if !path_allowed(path, &win, &image(current)?) {
        return Err(PROTECTED);
    }
    if members.is_empty() {
        return Err(CHANGED);
    }
    let sid = owner(current)?;
    let current_session = session(this)?;
    let mut batch = Batch::default();
    let mut seen = std::collections::HashSet::new();
    for &(pid, expected) in members {
        if pid == this {
            return Err("请从托盘菜单退出 Codex Pulse");
        }
        if pid <= 4 || expected <= 0 || !seen.insert(pid) {
            return Err(CHANGED);
        }
        let raw = unsafe { OpenProcess(0x1000 | 0x100000 | u32::from(force), 0, pid) };
        if raw == 0 {
            if unsafe { GetLastError() } == 87 {
                continue;
            }
            return Err(UNKNOWN);
        }
        let h = Handle(raw);
        match unsafe { WaitForSingleObject(raw, 0) } {
            0 => continue,
            WAIT_TIMEOUT => {}
            _ => return Err(UNKNOWN),
        }
        let (mut created, mut exit, mut kernel, mut user) = (0, 0, 0, 0);
        if unsafe { GetProcessTimes(raw, &mut created, &mut exit, &mut kernel, &mut user) } == 0 {
            return Err(UNKNOWN);
        }
        if created != expected || unsafe { GetProcessId(raw) } != pid || image(raw)? != path {
            return Err(CHANGED);
        }
        let user_sid = owner(raw)?;
        if session(pid)? != current_session || unsafe { EqualSid(sid[0], user_sid[0]) } == 0 {
            return Err(OTHER);
        }
        if !ordinary(raw) {
            return Err(PROTECTED);
        }
        batch.targets.insert(pid, h);
    }
    Ok(batch)
}
unsafe extern "system" fn visit(window: H, ptr: isize) -> i32 {
    let batch = &mut *(ptr as *mut Batch);
    let mut pid = 0;
    if GetWindowThreadProcessId(window, &mut pid) == 0 {
        return 1;
    }
    let Some(h) = batch.targets.get(&pid) else {
        return 1;
    };
    // Do not dismiss a modal save prompt or a hidden tool window.
    if IsWindowVisible(window) == 0
        || IsWindowEnabled(window) == 0
        || GetWindow(window, 4) != 0
        || GetWindowLongW(window, -20) & 0x08000080 != 0
    {
        return 1;
    }
    batch.windows += 1;
    let mut confirmed = 0;
    if WaitForSingleObject(h.0, 0) == WAIT_TIMEOUT
        && ordinary(h.0)
        && GetWindowThreadProcessId(window, &mut confirmed) != 0
        && confirmed == pid
        && PostMessageW(window, 0x10, 0, 0) != 0
    {
        batch.sent += 1;
    }
    1
}
pub fn request(path: &str, members: &[(u32, i64)], force: bool) -> String {
    if cfg!(test)
        || std::env::var_os("CODEX_PULSE_HOME").is_some()
        || std::env::args().any(|s| s.eq_ignore_ascii_case("--no-tray"))
    {
        return "隔离模式 · 不结束应用".into();
    }
    let mut batch = match collect(path, members, force) {
        Ok(b) => b,
        Err(reason) => return reason.into(),
    };
    if batch.targets.is_empty() {
        return "所选进程已退出".into();
    }
    if force {
        for h in batch.targets.values() {
            if unsafe { WaitForSingleObject(h.0, 0) } == WAIT_TIMEOUT
                && ordinary(h.0)
                && unsafe { TerminateProcess(h.0, 1) } != 0
            {
                batch.sent += 1;
            }
        }
    } else {
        unsafe {
            EnumWindows(visit, &mut batch as *mut Batch as isize);
        }
    }
    let timer = Instant::now();
    let count = members.len();
    let mut done = count - batch.targets.len();
    for h in batch.targets.values() {
        let wait = if batch.sent == 0 {
            0
        } else {
            1400u128.saturating_sub(timer.elapsed().as_millis()) as u32
        };
        if unsafe { WaitForSingleObject(h.0, wait) } == 0 {
            done += 1
        }
    }
    if done == count {
        return format!("所选 {count} 个进程已退出");
    }
    let status = if done == 0 {
        String::new()
    } else {
        format!("已退出 {done}/{count} 个 · ")
    };
    if force {
        if batch.sent == 0 {
            return status + "未能结束，请检查权限";
        }
        return format!("{status}仍有 {} 个进程未退出", count - done);
    }
    if batch.windows == 0 {
        return status + "无可关闭的主窗口，可选择强制结束";
    }
    status
        + if batch.sent > 0 {
            "已请求关闭，请检查保存提示或托盘"
        } else {
            "未能发送关闭请求"
        }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected_names_and_locations() {
        let allow = |path| path_allowed(path, r"C:\Windows", r"D:\apps\pulse.exe");
        for p in [
            r"c:\windows\system32\cmd.exe",
            r"D:\apps\PULSE.exe",
            r"D:\shell\Explorer.exe",
            r"D:\a\..\b.exe",
            r"\\server\a.exe",
            r"D:\apps\file.txt",
            r"D:\apps\p.exe:evil.exe",
        ] {
            assert!(!allow(p))
        }
        assert!(allow(r"D:\用户程序\demo.exe"));
    }
}
