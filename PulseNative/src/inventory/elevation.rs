//! User-confirmed machine startup changes. Only a fixed-length identifier
//! crosses the elevation boundary. The child must revalidate the actual item.
use super::{wide, Apartment, DRIFT, FAILED, PROTECTED};
use std::{env, io, mem, os::windows::ffi::OsStrExt};

const CANCELLED: &str = "已取消授权，未更改启动项";
const LAUNCH_FAILED: &str = "未能取得管理员授权，请重新确认";
const ERROR_CANCELLED: i32 = 1223;
const SEE_MASK_NOCLOSEPROCESS: u32 = 0x40;
const SEE_MASK_NOASYNC: u32 = 0x100;
const SW_SHOWNORMAL: i32 = 1;
const INFINITE: u32 = u32::MAX;
const WAIT_OBJECT_0: u32 = 0;

#[repr(C)]
#[derive(Default)]
struct ShellExecuteInfo {
    size: u32,
    mask: u32,
    hwnd: isize,
    verb: *const u16,
    file: *const u16,
    parameters: *const u16,
    directory: *const u16,
    show: i32,
    instance: isize,
    id_list: isize,
    class: *const u16,
    class_key: isize,
    hot_key: u32,
    icon_or_monitor: isize,
    process: isize,
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteExW(info: *mut ShellExecuteInfo) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn WaitForSingleObject(h: isize, ms: u32) -> u32;
    fn GetExitCodeProcess(h: isize, code: *mut u32) -> i32;
    fn CloseHandle(h: isize) -> i32;
    fn CreateEventW(sa: isize, manual: i32, initial: i32, name: *const u16) -> isize;
    fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> isize;
    fn GetLastError() -> u32;
}

// Only service an outstanding UI request in the same logon session. The
// session marker is a lifetime guard, not a substitute for Windows elevation.
fn marker(token: &str) -> Vec<u16> {
    wide(&format!(r"Local\CodexPulseStartup-{token}"))
}
pub(super) fn pending(token: &str) -> bool {
    if super::isolated() || !valid_token(token) {
        return false;
    }
    let h = unsafe { OpenEventW(0x100000, 0, marker(token).as_ptr()) };
    if h == 0 {
        return false;
    }
    unsafe {
        CloseHandle(h);
    }
    true
}

struct Handle(isize);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub(super) fn valid_token(token: &str) -> bool {
    token.len() == 64
        && token
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn outcome(code: u32) -> Result<(), &'static str> {
    match code {
        0 => Ok(()),
        2 => Err(DRIFT),
        3 => Err(CANCELLED),
        _ => Err(FAILED),
    }
}

/// Blocking. Invoked only by the resource page's action worker, never its UI thread.
pub(super) fn request(token: &str) -> Result<(), &'static str> {
    if super::isolated() {
        return Err(PROTECTED);
    }
    if !valid_token(token) {
        return Err(DRIFT);
    }
    let name = marker(token);
    let h = unsafe { CreateEventW(0, 1, 0, name.as_ptr()) };
    if h == 0 {
        return Err(LAUNCH_FAILED);
    }
    let _pending = Handle(h);
    if unsafe { GetLastError() } == 183 {
        return Err(DRIFT);
    }
    let exe = env::current_exe().map_err(|_| LAUNCH_FAILED)?;
    if !exe.is_absolute()
        || !exe
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
    {
        return Err(LAUNCH_FAILED);
    }
    let dir = exe.parent().ok_or(LAUNCH_FAILED)?;
    let file: Vec<_> = exe.as_os_str().encode_wide().chain([0]).collect();
    let directory: Vec<_> = dir.as_os_str().encode_wide().chain([0]).collect();
    let verb = wide("runas");
    let parameters = wide(&format!("--confirm-startup {token}"));
    let mut info = ShellExecuteInfo {
        size: mem::size_of::<ShellExecuteInfo>() as u32,
        mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        verb: verb.as_ptr(),
        file: file.as_ptr(),
        parameters: parameters.as_ptr(),
        directory: directory.as_ptr(),
        show: SW_SHOWNORMAL,
        ..Default::default()
    };
    // Finish the synchronous shell call and release our STA before waiting.
    let child = {
        let com = Apartment::new();
        if !com.0 {
            return Err(LAUNCH_FAILED);
        }
        if unsafe { ShellExecuteExW(&mut info) } == 0 {
            return Err(
                if io::Error::last_os_error().raw_os_error() == Some(ERROR_CANCELLED) {
                    CANCELLED
                } else {
                    LAUNCH_FAILED
                },
            );
        }
        if matches!(info.process, 0 | -1) {
            return Err(FAILED);
        }
        Handle(info.process)
    };
    let mut code = 0;
    if unsafe { WaitForSingleObject(child.0, INFINITE) } != WAIT_OBJECT_0
        || unsafe { GetExitCodeProcess(child.0, &mut code) } == 0
    {
        return Err(FAILED);
    }
    outcome(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_execute_layout_x64() {
        assert_eq!(mem::size_of::<ShellExecuteInfo>(), 112);
        assert_eq!(mem::offset_of!(ShellExecuteInfo, show), 48);
        assert_eq!(mem::offset_of!(ShellExecuteInfo, process), 104);
    }

    #[test]
    fn identifier_is_exactly_one_lowercase_hex_argument() {
        assert!(valid_token(&"0123456789abcdef".repeat(4)));
        for extra in ["", "00", "A", "g", " ", "\0", "\n", "-", "\""] {
            assert!(!valid_token(&format!("{}{extra}", "a".repeat(63))));
        }
        assert!(!valid_token(&"é".repeat(32)));
    }

    #[test]
    fn isolated_worker_never_requests_elevation() {
        assert!(super::super::isolated());
        assert_eq!(request(&"a".repeat(64)), Err(PROTECTED));
    }

    #[test]
    fn only_verified_success_is_accepted() {
        assert_eq!(outcome(0), Ok(()));
        assert_eq!(outcome(2), Err(DRIFT));
        assert_eq!(outcome(3), Err(CANCELLED));
        assert_eq!(outcome(1), Err(FAILED));
        assert_eq!(outcome(259), Err(FAILED));
    }
}
