// Startup inventory. User actions only affect existing approvals, package
// task preferences or the application’s own Run value. Never execute entries.
mod control;
mod elevation;
use crate::{startup, util};
use control::apply;
pub use control::{can_undo, confirm_startup, toggle, undo};
use std::{env, fs, mem, os::windows::fs::MetadataExt, path::Path, ptr, sync::Mutex};
use util::wide;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const APPS: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";
const NAME: &str = "Codex Pulse";
const USER: isize = 0x80000001_u32 as i32 as isize;
const MACHINE: isize = 0x80000002_u32 as i32 as isize;
const VIEW64: u32 = 0x100;
const VIEW32: u32 = 0x200;
const READ: u32 = 0x20019;
const ERROR_NOT_FOUND: i32 = 2;
const MORE: i32 = 234;
const BINARY: u32 = 3;
const PROTECTED: &str = "隔离模式 · 不改动 Windows 启动项";
const DRIFT: &str = "启动项已变化，未修改 · 请刷新后确认";
const FAILED: &str = "无法确认更改结果 · 请刷新核对";

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(
        base: isize,
        key: *const u16,
        options: u32,
        access: u32,
        out: *mut isize,
    ) -> i32;
    fn RegCreateKeyExW(
        base: isize,
        key: *const u16,
        r: u32,
        class: *mut u16,
        opts: u32,
        access: u32,
        sd: isize,
        out: *mut isize,
        disp: *mut u32,
    ) -> i32;
    fn RegCloseKey(key: isize) -> i32;
    fn RegEnumKeyExW(
        key: isize,
        i: u32,
        name: *mut u16,
        n: *mut u32,
        r: isize,
        class: isize,
        cc: isize,
        time: isize,
    ) -> i32;
    fn RegEnumValueW(
        key: isize,
        i: u32,
        name: *mut u16,
        n: *mut u32,
        r: isize,
        kind: isize,
        data: isize,
        len: isize,
    ) -> i32;
    fn RegQueryValueExW(
        key: isize,
        name: *const u16,
        r: isize,
        kind: *mut u32,
        data: *mut u8,
        len: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: isize,
        name: *const u16,
        r: u32,
        kind: u32,
        data: *const u8,
        len: u32,
    ) -> i32;
    fn RegDeleteValueW(key: isize, name: *const u16) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn ExpandEnvironmentStringsW(s: *const u16, out: *mut u16, len: u32) -> u32;
    fn GetDriveTypeW(path: *const u16) -> u32;
    fn GetPackagesByPackageFamily(
        family: *const u16,
        count: *mut u32,
        names: *mut *mut u16,
        n: *mut u32,
        buf: *mut u16,
    ) -> i32;
    fn GetPackagePathByFullName(name: *const u16, len: *mut u32, path: *mut u16) -> i32;
    fn GetSystemTimeAsFileTime(time: *mut u64);
}
#[link(name = "shell32")]
extern "system" {
    fn SHGetFolderPathW(hwnd: isize, id: i32, token: isize, flags: u32, path: *mut u16) -> i32;

}
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: isize, mode: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        clsid: *const Guid,
        outer: isize,
        context: u32,
        iid: *const Guid,
        out: *mut isize,
    ) -> i32;
}
#[link(name = "shlwapi")]
extern "system" {
    fn SHCreateMemStream(b: *const u8, n: u32) -> isize;
}
#[link(name = "xmllite")]
extern "system" {
    fn CreateXmlReader(iid: *const Guid, obj: *mut isize, allocator: isize) -> i32;
}
#[link(name = "version")]
extern "system" {
    fn GetFileVersionInfoSizeW(file: *const u16, handle: *mut u32) -> u32;
    fn GetFileVersionInfoW(file: *const u16, handle: u32, len: u32, data: *mut u8) -> i32;
    fn VerQueryValueW(
        data: *const u8,
        key: *const u16,
        value: *mut *const u16,
        len: *mut u32,
    ) -> i32;
}

fn string(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|v| *v == 0).unwrap_or(buf.len())])
}
fn isolated() -> bool {
    cfg!(test)
        || env::var_os("CODEX_PULSE_HOME").is_some()
        || env::args_os().any(|s| s.to_string_lossy().eq_ignore_ascii_case("--no-tray"))
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Value {
    kind: u32,
    raw: Vec<u8>,
}
impl Value {
    fn string(&self) -> Option<String> {
        if !matches!(self.kind, 1 | 2) || self.raw.len() % 2 != 0 {
            return None;
        }
        let v: Vec<u16> = self
            .raw
            .chunks_exact(2)
            .map(|s| u16::from_le_bytes([s[0], s[1]]))
            .collect();
        let data = v.strip_suffix(&[0]).unwrap_or(&v);
        if data.contains(&0) {
            return None;
        }
        String::from_utf16(data).ok()
    }
    fn number(&self) -> Option<u32> {
        if self.kind != 4 {
            return None;
        }
        Some(u32::from_le_bytes(self.raw.as_slice().try_into().ok()?))
    }
}
struct Key(isize);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
impl Key {
    fn open(root: isize, path: &str, view: u32) -> Result<Self, i32> {
        let mut h = 0;
        let r = unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, READ | view, &mut h) };
        if r == 0 {
            Ok(Self(h))
        } else {
            Err(r)
        }
    }
    fn edit_user(path: &str) -> Option<Self> {
        if isolated()
            || ![
                RUN,
                &format!(r"{APPROVED}\Run"),
                &format!(r"{APPROVED}\StartupFolder"),
            ]
            .contains(&path)
        {
            return None;
        }
        let mut h = 0;
        let r = unsafe {
            RegCreateKeyExW(
                USER,
                wide(path).as_ptr(),
                0,
                ptr::null_mut(),
                0,
                3 | VIEW64,
                0,
                &mut h,
                ptr::null_mut(),
            )
        };
        (r == 0).then(|| Self(h))
    }
    fn names(&self, children: bool) -> Vec<String> {
        let mut buf = vec![0u16; if children { 256 } else { 16384 }];
        let mut result = Vec::new();
        for i in 0..16384 {
            let mut n = buf.len() as u32;
            let status = unsafe {
                if children {
                    RegEnumKeyExW(self.0, i, buf.as_mut_ptr(), &mut n, 0, 0, 0, 0)
                } else {
                    RegEnumValueW(self.0, i, buf.as_mut_ptr(), &mut n, 0, 0, 0, 0)
                }
            };
            if status == MORE {
                continue;
            }
            if status != 0 {
                break;
            }
            if n != 0 {
                if let Ok(s) = String::from_utf16(&buf[..n as usize]) {
                    result.push(s)
                }
            }
        }
        result
    }
    fn get(&self, name: &str) -> Result<Option<Value>, i32> {
        let key = wide(name);
        let (mut kind, mut size) = (0, 0);
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                key.as_ptr(),
                0,
                &mut kind,
                ptr::null_mut(),
                &mut size,
            )
        };
        if status == ERROR_NOT_FOUND {
            return Ok(None);
        }
        if status != 0 {
            return Err(status);
        }
        if size > 131072 {
            return Err(MORE);
        }
        let mut raw = vec![0u8; size as usize];
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                key.as_ptr(),
                0,
                &mut kind,
                raw.as_mut_ptr(),
                &mut size,
            )
        };
        if status != 0 {
            return Err(status);
        }
        raw.truncate(size as usize);
        Ok(Some(Value { kind, raw }))
    }
    fn put(&self, name: &str, val: Option<&Value>) -> bool {
        if isolated() || name.is_empty() {
            return false;
        }
        let key = wide(name);
        unsafe {
            match val {
                Some(v) => {
                    RegSetValueExW(
                        self.0,
                        key.as_ptr(),
                        0,
                        v.kind,
                        v.raw.as_ptr(),
                        v.raw.len() as u32,
                    ) == 0
                }
                None => RegDeleteValueW(self.0, key.as_ptr()) == 0,
            }
        }
    }
}
fn value(root: isize, path: &str, name: &str) -> Result<Option<Value>, i32> {
    match Key::open(root, path, VIEW64) {
        Ok(k) => k.get(name),
        Err(ERROR_NOT_FOUND) => Ok(None),
        Err(r) => Err(r),
    }
}

fn local(path: &str) -> bool {
    let s = path.as_bytes();
    if s.len() < 3 || !s[0].is_ascii_alphabetic() || &s[1..3] != b":\\" {
        return false;
    }
    matches!(unsafe { GetDriveTypeW(wide(&path[..3]).as_ptr()) }, 2 | 3)
}
fn program(command: &str) -> String {
    let Some(raw) = startup::executable(command) else {
        return String::new();
    };
    let input = wide(raw);
    let size = unsafe { ExpandEnvironmentStringsW(input.as_ptr(), ptr::null_mut(), 0) };
    if !(1..=32768).contains(&size) {
        return String::new();
    }
    let mut buf = vec![0u16; size as usize];
    if unsafe { ExpandEnvironmentStringsW(input.as_ptr(), buf.as_mut_ptr(), size) } != size {
        return String::new();
    }
    let expanded = string(&buf).replace('/', "\\");
    if !startup::safe_path(&expanded) || !local(&expanded) {
        return String::new();
    }
    std::path::absolute(&expanded)
        .ok()
        .and_then(|p| p.to_str().map(String::from))
        .unwrap_or_default()
}
fn clean(s: &str) -> bool {
    let v = s.trim();
    !v.is_empty()
        && v.len() <= 450
        && !v.contains(['\\', '/', '"'])
        && !v.contains(" --")
        && !v.starts_with('@')
        && !v.to_ascii_lowercase().starts_with("ms-resource:")
        && !v
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
fn stem(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("启动程序")
}
fn caption(label: &str, path: &str) -> String {
    if clean(label) {
        label.trim().to_owned()
    } else if clean(stem(path)) {
        stem(path).into()
    } else {
        "启动程序".into()
    }
}

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const fn shell_guid(id: u32) -> Guid {
    Guid(id, 0, 0, [192, 0, 0, 0, 0, 0, 0, 70])
}
struct Apartment(bool);
impl Apartment {
    fn new() -> Self {
        Self(unsafe { CoInitializeEx(0, 2) } >= 0)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}
struct Com(isize);
impl Com {
    unsafe fn method(&self, n: usize) -> isize {
        *(*(self.0 as *const *const isize)).add(n)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            let release: unsafe extern "system" fn(isize) -> u32 = mem::transmute(self.method(2));
            release(self.0);
        }
    }
}
// IPersistFile.Load and IShellLinkW.GetPath(SLGP_RAWPATH) only; never
// activate the target, resolve a missing shortcut or run a startup command.
fn link_target(file: &str) -> Option<String> {
    unsafe {
        let mut ptr = 0;
        if CoCreateInstance(&shell_guid(0x21401), 0, 1, &shell_guid(0x214f9), &mut ptr) != 0 {
            return None;
        }
        let link = Com(ptr);
        let query: unsafe extern "system" fn(isize, *const Guid, *mut isize) -> i32 =
            mem::transmute(link.method(0));
        if query(link.0, &shell_guid(0x10b), &mut ptr) != 0 {
            return None;
        }
        let persist = Com(ptr);
        let load: unsafe extern "system" fn(isize, *const u16, u32) -> i32 =
            mem::transmute(persist.method(5));
        if load(persist.0, wide(file).as_ptr(), 0) != 0 {
            return None;
        }
        let get: unsafe extern "system" fn(isize, *mut u16, i32, isize, u32) -> i32 =
            mem::transmute(link.method(3));
        let mut path = [0u16; 260];
        if get(link.0, path.as_mut_ptr(), 260, 0, 4) != 0 {
            return None;
        }
        Some(program(&format!("\"{}\"", string(&path))))
    }
}

#[derive(Default)]
struct Task {
    id: String,
    name: String,
    exe: String,
}
struct Xml(Com);
impl Xml {
    unsafe fn text(&self, method: usize) -> String {
        let get: unsafe extern "system" fn(isize, *mut *const u16, *mut u32) -> i32 =
            mem::transmute(self.0.method(method));
        let (mut s, mut n) = (ptr::null(), 0);
        if get(self.0 .0, &mut s, &mut n) != 0 || s.is_null() || n > 32768 {
            return String::new();
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(s, n as usize))
    }
    unsafe fn attr(&self, name: &str) -> String {
        let mov: unsafe extern "system" fn(isize, *const u16, *const u16) -> i32 =
            mem::transmute(self.0.method(10));
        let reset: unsafe extern "system" fn(isize) -> i32 = mem::transmute(self.0.method(11));
        if mov(self.0 .0, wide(name).as_ptr(), ptr::null()) != 0 {
            return String::new();
        }
        let res = self.text(16);
        reset(self.0 .0);
        res
    }
}
// Windows XmlLite parses namespaces and escaped attributes without an XML
// dependency. Disable DTDs and accept StartupTask only under the right extension.
fn manifest(data: &[u8]) -> Vec<Task> {
    let mut result = Vec::new();
    if data.is_empty() || data.len() > 4194304 {
        return result;
    }
    unsafe {
        let stream = SHCreateMemStream(data.as_ptr(), data.len() as u32);
        if stream == 0 {
            return result;
        }
        let stream = Com(stream);
        let mut p = 0;
        let guid = Guid(
            0x7279fc81,
            0x709d,
            0x4095,
            [0xb6, 0x3d, 0x69, 0xfe, 0x4b, 0x0d, 0x90, 0x30],
        );
        if CreateXmlReader(&guid, &mut p, 0) != 0 {
            return result;
        }
        let reader = Xml(Com(p));
        let set: unsafe extern "system" fn(isize, isize) -> i32 =
            mem::transmute(reader.0.method(3));
        let property: unsafe extern "system" fn(isize, u32, isize) -> i32 =
            mem::transmute(reader.0.method(5));
        let read: unsafe extern "system" fn(isize, *mut u32) -> i32 =
            mem::transmute(reader.0.method(6));
        let empty: unsafe extern "system" fn(isize) -> i32 = mem::transmute(reader.0.method(20));
        if property(p, 4, 0) != 0 || set(p, stream.0) != 0 {
            return result;
        }
        let mut app = None;
        let mut extension = None;
        let mut depth = 0usize;
        loop {
            let mut kind = 0;
            match read(p, &mut kind) {
                0 => {}
                1 => break,
                _ => return Vec::new(),
            }
            if kind == 15 {
                depth = depth.saturating_sub(1);
            } else if kind == 1 {
                match reader.text(14).as_str() {
                    "Application" => app = Some((depth, reader.attr("Executable"))),
                    "Extension"
                        if reader
                            .attr("Category")
                            .eq_ignore_ascii_case("windows.startupTask") =>
                    {
                        let mut exe = reader.attr("Executable");
                        if exe.is_empty() {
                            if let Some((_, s)) = &app {
                                exe = s.clone();
                            }
                        }
                        extension = Some((depth, exe));
                    }
                    "StartupTask" => {
                        if let Some((level, exe)) = &extension {
                            if *level + 1 == depth {
                                let id = reader.attr("TaskId");
                                if !id.is_empty() {
                                    result.push(Task {
                                        id,
                                        name: reader.attr("DisplayName"),
                                        exe: exe.clone(),
                                    });
                                }
                            }
                        }
                    }
                    _ => {}
                }
                if empty(p) == 0 {
                    depth += 1;
                }
            } else {
                continue;
            }
            if app.as_ref().is_some_and(|(level, _)| *level >= depth) {
                app = None
            }
            if extension.as_ref().is_some_and(|(level, _)| *level >= depth) {
                extension = None
            }
        }
    }
    result
}
fn package_dirs(family: &str) -> Vec<String> {
    let mut dirs = Vec::new();
    let family = wide(family);
    unsafe {
        let (mut count, mut n) = (0, 0);
        if GetPackagesByPackageFamily(
            family.as_ptr(),
            &mut count,
            ptr::null_mut(),
            &mut n,
            ptr::null_mut(),
        ) != 122
            || !(1..=256).contains(&count)
            || !(1..=65536).contains(&n)
        {
            return dirs;
        }
        let mut names = vec![ptr::null_mut(); count as usize];
        let mut data = vec![0u16; n as usize];
        if GetPackagesByPackageFamily(
            family.as_ptr(),
            &mut count,
            names.as_mut_ptr(),
            &mut n,
            data.as_mut_ptr(),
        ) != 0
        {
            return dirs;
        }
        for name in names.into_iter().take(count as usize) {
            if name.is_null() {
                continue;
            }
            let mut size = 0;
            if GetPackagePathByFullName(name, &mut size, ptr::null_mut()) != 122
                || !(1..=32768).contains(&size)
            {
                continue;
            }
            let mut buf = vec![0u16; size as usize];
            if GetPackagePathByFullName(name, &mut size, buf.as_mut_ptr()) == 0 {
                let dir = string(&buf);
                if local(&dir) {
                    dirs.push(dir)
                }
            }
        }
    }
    dirs
}

fn metadata(file: &str) -> (String, String) {
    let absent = || (String::new(), String::new());
    if file.is_empty() || !local(file) {
        return absent();
    }
    for part in Path::new(file)
        .ancestors()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        if fs::symlink_metadata(part).map_or(true, |m| m.file_attributes() & 0x1400 != 0) {
            return absent();
        }
    }
    let file = wide(file);
    unsafe {
        let n = GetFileVersionInfoSizeW(file.as_ptr(), ptr::null_mut());
        if !(1..=2097152).contains(&n) {
            return absent();
        }
        let mut data = vec![0; n as usize];
        if GetFileVersionInfoW(file.as_ptr(), 0, n, data.as_mut_ptr()) == 0 {
            return absent();
        }
        let query = |key: &str| {
            let (mut p, mut n) = (ptr::null(), 0);
            (VerQueryValueW(data.as_ptr(), wide(key).as_ptr(), &mut p, &mut n) != 0 && !p.is_null())
                .then_some((p, n))
        };
        let Some((p, n)) = query(r"\VarFileInfo\Translation") else {
            return absent();
        };
        if n < 4 {
            return absent();
        }
        let base = format!(
            r"\StringFileInfo\{:04x}{:04x}",
            p.read_unaligned(),
            p.add(1).read_unaligned()
        );
        let text = |field: &str| {
            let Some((p, n)) = query(&format!(r"{base}\{field}")) else {
                return String::new();
            };
            if n > 128 {
                return String::new();
            }
            let val = string(std::slice::from_raw_parts(p, n as usize));
            if clean(&val) {
                val.trim().to_owned()
            } else {
                String::new()
            }
        };
        (text("CompanyName"), text("FileDescription"))
    }
}
fn describe(path: &str, raw: &str) -> (String, String) {
    let file = Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let (vendor, description) = metadata(path);
    let lower = path.to_ascii_lowercase();
    let maker = vendor.to_ascii_lowercase();
    let microsoft = maker.contains("microsoft");
    let known = match file.as_str() {
        "onedrive.exe" if microsoft => ("Microsoft OneDrive", "同步和备份云端文件"),
        "msedge.exe" if microsoft => ("Microsoft Edge", "浏览器后台与快速启动"),
        "onenotem.exe" if microsoft => ("OneNote", "快速记录笔记"),
        "securityhealthsystray.exe" if microsoft => ("Windows 安全中心", "显示安全防护通知"),
        "ms-teams.exe" if microsoft => ("Microsoft Teams", "视频会议与团队协作"),
        "powerautomate.exe" | "pad.console.host.exe" if microsoft => {
            ("Power Automate Desktop", "桌面自动化流程")
        }
        "calendarlauncher.exe" if microsoft => ("Microsoft 365 日历", "查看日程和会议"),
        "fileslauncher.exe" if microsoft => ("Microsoft 365 文件", "查找和打开近期文档"),
        "peoplelauncher.exe" if microsoft => ("Microsoft 365 联系人", "查找同事和联系方式"),
        "phoneexperiencehost.exe" if microsoft => ("手机连接", "在电脑上查看手机消息和通知"),
        "crossdeviceservice.exe" if microsoft => ("移动设备", "Windows 跨设备服务"),
        "windowsterminal.exe" if microsoft => ("Windows 终端", "命令行与开发工具"),
        "copilotapp_proxy.exe" if lower.contains("microsoft.microsoftofficehub_") => {
            ("Copilot", "微软 AI 助手")
        }
        "chatgpt.exe" | "codex.exe"
            if maker.contains("openai") || lower.contains(r"\windowsapps\openai.") =>
        {
            if lower.contains("openai.codex_") {
                ("Codex", "OpenAI 编程助手")
            } else {
                ("ChatGPT", "OpenAI 对话助手")
            }
        }
        "codex pulse.exe" if description.contains("Codex") => {
            ("Codex Pulse", "监测网络、天气和系统资源")
        }
        "claude.exe" if maker.contains("anthropic") => ("Claude", "AI 对话与工作助手"),
        "hiddify.exe" if maker.contains("hiddify") => ("Hiddify", "网络代理连接工具"),
        "smartconnect.exe" if lower.contains(r"\lenovo\") => {
            ("联想 Smart Connect", "连接手机、平板与电脑")
        }
        "vmware-tray.exe" if maker.contains("vmware") => {
            ("VMware Workstation", "虚拟机的托盘控制入口")
        }
        "snagit32.exe" | "snagit.exe" if maker.contains("techsmith") => {
            ("Snagit", "屏幕截图、录制与标注")
        }
        "rtkauduservice64.exe" if maker.contains("realtek") => {
            ("Realtek 音频服务", "为声卡驱动提供音频支持")
        }
        "igcctray.exe" if maker.contains("intel") => ("英特尔显卡控制中心", "显卡设置的托盘入口"),
        "intelgraphicssoftware.exe" if maker.contains("intel") => {
            ("英特尔显卡软件", "管理显卡与显示设置")
        }
        "kugou.exe" if maker.contains("酷狗") => ("酷狗音乐", "播放和管理音乐"),
        "weixin.exe" | "wechat.exe" if maker.contains("tencent") => {
            ("微信", "聊天、通话与文件传输")
        }
        "chrome.exe" if maker.contains("google") => ("Google Chrome", "谷歌浏览器"),
        "115browser.exe" if maker.contains("115") => ("115 浏览器", "网页浏览与网盘访问"),
        _ => {
            let title = caption(raw, path);
            let note =
                if !description.is_empty() && description != title && description != "Electron" {
                    description
                } else if !vendor.is_empty() {
                    vendor
                } else if path.is_empty() {
                    "未解析到程序路径".into()
                } else {
                    "用途待确认".into()
                };
            return (title, note);
        }
    };
    (known.0.into(), known.1.into())
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Origin {
    Run(Value, u32),
    Link(String, u64, u64, u64),
    Package(String, String, bool),
    Mock,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Entry {
    pub name: String,
    pub source: String,
    pub path: String,
    pub enabled: Option<bool>,
    machine: bool,
    once: Option<Value>,
    pub note: String,
    key: String,
    group: String,
    approval: Option<Value>,
    origin: Origin,
}
fn state(package: bool, code: u32) -> Option<bool> {
    match startup::pulse_startup_state(package as i32, code) {
        1 => Some(true),
        0 => Some(false),
        _ => None,
    }
}
fn approval_code(v: Option<&Value>) -> Option<u32> {
    let Some(v) = v else { return Some(2) };
    if v.kind != BINARY || v.raw.len() != 12 {
        return None;
    }
    Some(u32::from_le_bytes(v.raw[..4].try_into().ok()?))
}
pub fn mock(name: &str, source: &str, note: &str, enabled: bool) -> Entry {
    Entry {
        name: name.into(),
        source: source.into(),
        path: String::new(),
        enabled: Some(enabled),
        machine: matches!(source, "所有用户" | "公共启动项" | "全机 32 位"),
        once: None,
        note: note.into(),
        key: String::new(),
        group: String::new(),
        approval: None,
        origin: Origin::Mock,
    }
}
fn desktop(
    root: isize,
    group: &str,
    source: &str,
    key: String,
    path: String,
    origin: Origin,
    display: &str,
) -> Entry {
    let result = value(root, &format!(r"{APPROVED}\{group}"), &key);
    let code = result.as_ref().ok().and_then(|v| approval_code(v.as_ref()));
    let enabled = code.and_then(|c| state(false, c));
    let (name, note) = describe(&path, display);
    Entry {
        name,
        note,
        source: source.into(),
        key,
        group: group.into(),
        path,
        enabled,
        machine: root == MACHINE,
        once: None,
        origin,
        approval: result.ok().flatten(),
    }
}
fn runs(entries: &mut Vec<Entry>, root: isize, view: u32) {
    let Ok(k) = Key::open(root, RUN, view) else {
        return;
    };
    let (group, source) = if root == USER {
        ("Run", "当前用户")
    } else if view == VIEW32 {
        ("Run32", "全机 32 位")
    } else {
        ("Run", "所有用户")
    };
    for name in k.names(false) {
        if root == USER
            && view == VIEW32
            && entries
                .iter()
                .any(|e| e.source == source && e.key.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        let Ok(Some(val)) = k.get(&name) else {
            continue;
        };
        let Some(raw) = val.string() else { continue };
        if raw.trim().is_empty() {
            continue;
        }
        let path = program(&raw);
        entries.push(desktop(
            root,
            group,
            source,
            name.clone(),
            path,
            Origin::Run(val, view),
            &name,
        ));
    }
}
fn folder(entries: &mut Vec<Entry>, user: bool) {
    let mut dir = [0u16; 260];
    let folder = if user { 7 } else { 0x18 };
    if unsafe { SHGetFolderPathW(0, folder | 0x4000, 0, 0, dir.as_mut_ptr()) } != 0 {
        return;
    }
    let dir = string(&dir);
    if !local(&dir) || fs::symlink_metadata(&dir).map_or(true, |m| m.file_attributes() & 0x400 != 0)
    {
        return;
    }
    let Ok(files) = fs::read_dir(&dir) else {
        return;
    };
    for file in files.flatten() {
        let Ok(m) = file.metadata() else { continue };
        if !m.is_file() || m.file_attributes() & 0x406 != 0 {
            continue;
        }
        let full = file.path();
        let Some(path) = full.to_str() else { continue };
        let ext = full
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let target = match ext.as_str() {
            "ini" | "db" | "tmp" | "bak" | "disabled" => continue,
            "exe" => program(&format!("\"{path}\"")),
            "lnk" => link_target(path).unwrap_or_default(),
            _ => String::new(),
        };
        let Ok(key) = file.file_name().into_string() else {
            continue;
        };
        let origin = Origin::Link(
            path.into(),
            m.creation_time(),
            m.last_write_time(),
            m.file_size(),
        );
        entries.push(desktop(
            if user { USER } else { MACHINE },
            "StartupFolder",
            if user {
                "启动文件夹"
            } else {
                "公共启动项"
            },
            key,
            target,
            origin,
            stem(path),
        ));
    }
}
fn packages(entries: &mut Vec<Entry>) {
    let Ok(root) = Key::open(USER, APPS, VIEW64) else {
        return;
    };
    let allowed = control::package_policy_allows();
    for family in root.names(true) {
        let Ok(tasks) = Key::open(root.0, &family, VIEW64) else {
            continue;
        };
        let mut pending = Vec::new();
        for key in tasks.names(true) {
            let Ok(k) = Key::open(tasks.0, &key, VIEW64) else {
                continue;
            };
            let Ok(Some(once)) = k.get("UserEnabledStartupOnce") else {
                continue;
            };
            let saved = k.get("State").ok().flatten();
            pending.push((key, saved, once));
        }
        if pending.is_empty() {
            continue;
        }
        for root in package_dirs(&family) {
            let manifest_path = Path::new(&root).join("AppxManifest.xml");
            if fs::symlink_metadata(&manifest_path).map_or(true, |m| {
                m.len() > 4194304 || m.file_attributes() & 0x400 != 0
            }) {
                continue;
            }
            let Ok(bytes) = fs::read(manifest_path) else {
                continue;
            };
            for task in manifest(&bytes) {
                let Some(i) = pending
                    .iter()
                    .position(|(s, ..)| s.eq_ignore_ascii_case(&task.id))
                else {
                    continue;
                };
                let (key, saved, once) = pending.swap_remove(i);
                let enabled = saved
                    .as_ref()
                    .and_then(Value::number)
                    .and_then(|v| state(true, v));
                let mut path = String::new();
                if !task.exe.is_empty()
                    && Path::new(&task.exe)
                        .components()
                        .all(|part| matches!(part, std::path::Component::Normal(_)))
                {
                    path = program(&format!("\"{root}\\{}\"", task.exe));
                    if !Path::new(&path).starts_with(&root) {
                        path.clear();
                    }
                }
                let label = if !clean(&task.name) && path.is_empty() {
                    family.split('_').next().unwrap_or("打包应用")
                } else {
                    &task.name
                };
                let (name, note) = describe(&path, label);
                entries.push(Entry {
                    name,
                    note,
                    path,
                    source: "打包应用".into(),
                    enabled,
                    machine: false,
                    once: Some(once),
                    key,
                    group: String::new(),
                    origin: Origin::Package(family.clone(), root.clone(), allowed),
                    approval: saved,
                });
            }
            if pending.is_empty() {
                break;
            }
        }
    }
}
fn desktop_items() -> Vec<Entry> {
    let mut items = Vec::new();
    for root in [USER, MACHINE] {
        for view in [VIEW64, VIEW32] {
            runs(&mut items, root, view)
        }
    }
    folder(&mut items, true);
    folder(&mut items, false);
    items
}
pub fn read() -> Vec<Entry> {
    let _com = Apartment::new();
    let mut items = desktop_items();
    packages(&mut items);
    items.sort_by(|a, b| b.enabled.cmp(&a.enabled).then(a.name.cmp(&b.name)));
    items
}
fn approval(enable: bool) -> Value {
    let mut raw = vec![0; 12];
    raw[0] = if enable { 2 } else { 3 };
    if !enable {
        let mut time = 0;
        unsafe {
            GetSystemTimeAsFileTime(&mut time);
        }
        raw[4..].copy_from_slice(&time.to_le_bytes());
    }
    Value { kind: BINARY, raw }
}
static CHANGE: Mutex<()> = Mutex::new(());
fn executable() -> Option<(String, String)> {
    let exe = env::current_exe().ok()?;
    let path = exe
        .to_str()?
        .strip_prefix(r"\\?\")
        .unwrap_or(exe.to_str()?)
        .to_owned();
    let command = format!("\"{path}\"");
    if !program(&command).eq_ignore_ascii_case(&path) || !exe.is_file() {
        return None;
    }
    Some((path, command))
}
fn registered(command: &str) -> Result<bool, &'static str> {
    let Some(current) = value(USER, RUN, NAME).map_err(|_| FAILED)? else {
        return Ok(false);
    };
    if !current
        .string()
        .is_some_and(|s| s.eq_ignore_ascii_case(command))
    {
        return Err("存在同名启动项，请到「资源」中核对。");
    }
    let raw = value(USER, &format!(r"{APPROVED}\Run"), NAME).map_err(|_| FAILED)?;
    approval_code(raw.as_ref())
        .and_then(|code| state(false, code))
        .ok_or(FAILED)
}
pub fn self_enabled() -> bool {
    if isolated() {
        return false;
    }
    executable().is_some_and(|(_, command)| registered(&command) == Ok(true))
}
pub fn self_toggle() -> String {
    if isolated() {
        return PROTECTED.into();
    }
    let _com = Apartment::new();
    let Ok(_guard) = CHANGE.try_lock() else {
        return "正在更新其他启动项，请稍后再试".into();
    };
    let Some((path, command)) = executable() else {
        return FAILED.into();
    };
    let enable = match registered(&command) {
        Ok(on) => !on,
        Err(s) => return s.into(),
    };
    let before = desktop_items();
    let mine = |e: &&Entry| {
        !e.machine && matches!(e.origin, Origin::Run(..)) && e.key.eq_ignore_ascii_case(NAME)
    };
    if before
        .iter()
        .any(|e| !mine(&e) && e.path.eq_ignore_ascii_case(&path))
    {
        return "存在其他启动记录，请在「资源」中核对。".into();
    }
    let mut created = None;
    let mut target = before.iter().find(mine).cloned();
    if target.is_none() {
        if !enable || command.encode_utf16().count() > 260 {
            return FAILED.into();
        }
        let Some(key) = Key::edit_user(RUN) else {
            return FAILED.into();
        };
        if key.get(NAME) != Ok(None) {
            return DRIFT.into();
        }
        let value = Value {
            kind: 1,
            raw: wide(&command)
                .into_iter()
                .flat_map(u16::to_le_bytes)
                .collect(),
        };
        if !key.put(NAME, Some(&value)) {
            return FAILED.into();
        }
        created = Some((key, value));
        let mut entries = vec![];
        runs(&mut entries, USER, VIEW64);
        target = entries.iter().find(mine).cloned();
    }
    if let Some(e) = target {
        if e.enabled == Some(!enable)
            && e.path.eq_ignore_ascii_case(&path)
            && registered(&command) == Ok(!enable)
        {
            let _ = apply(&e, Some(approval(enable)), None, true);
        }
    }
    if registered(&command) == Ok(enable) {
        return if enable {
            "开机自启已开启"
        } else {
            "开机自启已关闭"
        }
        .into();
    }
    if let Some((key, raw)) = created {
        if key.get(NAME) == Ok(Some(raw)) {
            key.put(NAME, None);
        }
    }
    FAILED.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_mode_never_mutates_settings() {
        assert!(isolated());
        assert!(Key::edit_user(RUN).is_none());
        assert_eq!(self_toggle(), PROTECTED);
        assert_eq!(undo(), PROTECTED);
        assert_eq!(toggle(&mock("示例", "当前用户", "", true)), PROTECTED);
    }
    #[test]
    fn explorer_values_are_strict() {
        assert_eq!(approval_code(None), Some(2));
        let mut disabled = approval(false);
        assert_eq!(approval_code(Some(&disabled)), Some(3));
        assert_ne!(disabled.raw[4..], [0; 8]);
        assert_eq!(approval(true).raw[4..], [0; 8]);
        disabled.raw.truncate(4);
        assert_eq!(approval_code(Some(&disabled)), None);
        let malformed = Value {
            kind: 1,
            raw: vec![65, 0, 0, 0, 66, 0],
        };
        assert!(malformed.string().is_none());
    }
    #[test]
    fn manifest_requires_startup_extension_and_respects_inherited_executable() {
        let _com = Apartment::new();
        let xml = br#"<Package xmlns:u="urn:test">
             <Application Executable="Demo.exe">
                <u:Extension Category="windows.other"><u:StartupTask TaskId="Bad"/></u:Extension>
                <u:Extension Category="windows.startupTask">
                    <u:StartupTask TaskId="Good" DisplayName="A &amp; B"/>
                </u:Extension>
                <u:Extension Category="windows.startupTask" Executable="Separate.exe">
                    <u:StartupTask TaskId="Another"/>
                </u:Extension>
                <u:StartupTask TaskId="NotStartup"/>
             </Application>
        </Package>"#;
        let tasks = manifest(xml);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].name, "A & B");
        assert_eq!(tasks[0].exe, "Demo.exe");
        assert_eq!(tasks[1].exe, "Separate.exe");
        assert!(manifest(br#"<!DOCTYPE x><Package/>"#).is_empty());
    }
}
