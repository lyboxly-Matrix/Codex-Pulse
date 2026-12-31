//! Offscreen pond renderer. Lifecycle and pointer calls run outside the Desktop
//! borrow because WebView can pump nested messages. PondFrame only reads memory.
use crate::{home, wide, H};
use std::{cell::Cell, fs, os::windows::ffi::OsStrExt, path::{Path, PathBuf}};

pub const COMMAND: u32 = 0x8051;
pub const OPEN: u32 = 0x8052;
const READY: &str = "PulsePondReady";

type Show = unsafe extern "system" fn(H, *const u16) -> i32;
type Notify = unsafe extern "system" fn(H);
type Frame = unsafe extern "system" fn(H, *mut i32, *mut i32) -> *const u8;
type Input = unsafe extern "system" fn(H, i32, i32, i32);
type Pause = unsafe extern "system" fn(H, i32);

#[derive(Clone, Copy)]
struct Host {
    show: Show,
    resize: Notify,
    close: Notify,
    frame: Frame,
    input: Input,
    pause: Option<Pause>,
}

thread_local! {
    static HOST: Cell<Option<Host>> = const { Cell::new(None) };
    static OWNER: Cell<H> = const { Cell::new(0) };
    static READY_SHOWN: Cell<bool> = const { Cell::new(false) };
    static SAVE_ON_DISPLAY: Cell<bool> = const { Cell::new(false) };
    static PAUSED: Cell<bool> = const { Cell::new(false) };
    static TRACKING: Cell<bool> = const { Cell::new(false) };
    static PRESSED: Cell<bool> = const { Cell::new(false) };
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: H, flags: u32) -> H;
    fn GetProcAddress(module: H, name: *const u8) -> H;
    fn FreeLibrary(module: H) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: H, mode: u32) -> i32;
    fn CoUninitialize();
}

#[link(name = "user32")]
extern "system" {
    fn SetPropW(window: H, name: *const u16, value: H) -> i32;
    fn RemovePropW(window: H, name: *const u16) -> H;
}

fn path_wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

#[cfg(not(bundled_pond))]
fn module_path() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("Pond/PulsePond.dll"))
}

// Keep the main UI independent of the WebView2 runtime. Materialize the
// optional, versioned scene only on first use, in this profile, never in TEMP.
#[cfg(bundled_pond)]
fn module_path() -> Option<PathBuf> {
    use std::{io::Write, os::windows::fs::MetadataExt};
    macro_rules! asset {
        ($file:literal) => { ($file, include_bytes!(concat!(env!("POND_RESOURCES"), "\\", $file)) as &[u8]) };
    }
    let dir = home().join("Pond-native.9");
    if !dir.is_absolute() { return None; }
    fs::create_dir_all(&dir).ok()?;
    let regular = |path: &Path| {
        fs::symlink_metadata(path).is_ok_and(|meta| meta.file_attributes() & 0x400 == 0)
    };
    if !regular(&dir) { return None; }
    for (name, bytes) in [
        asset!("WebView2-LICENSE.txt"), asset!("WebView2-NOTICE.txt"),
        asset!("WebView2Loader.dll"), asset!("PulsePond.dll"),
    ] {
        let path = dir.join(name);
        if !path.try_exists().ok()? {
            let tmp = dir.join(format!("{name}.{}.tmp",std::process::id()));
            let mut out = fs::File::create_new(&tmp).ok()?;
            let result = out.write_all(bytes).and_then(|_|out.sync_all());
            drop(out);
            if result.is_err() || fs::rename(&tmp, &path).is_err() {
                let _ = fs::remove_file(&tmp);
            }
        }
        if !regular(&path) || fs::metadata(&path).ok()?.len() != bytes.len() as u64
            || fs::read(&path).ok()?.as_slice() != bytes { return None; }
    }
    Some(dir.join("PulsePond.dll"))
}

unsafe fn load() -> Option<Host> {
    if let Some(api) = HOST.get() {
        return Some(api);
    }
    let dll = module_path()?;
    if !dll.is_absolute() || CoInitializeEx(0, 2) < 0 {
        return None;
    }
    // LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS.
    let module = LoadLibraryExW(path_wide(&dll).as_ptr(), 0, 0x1100);
    if module == 0 {
        CoUninitialize();
        return None;
    }
    let show = GetProcAddress(module, b"PondShow\0".as_ptr());
    let resize = GetProcAddress(module, b"PondResize\0".as_ptr());
    let close = GetProcAddress(module, b"PondClose\0".as_ptr());
    let frame = GetProcAddress(module, b"PondFrame\0".as_ptr());
    let input = GetProcAddress(module, b"PondInput\0".as_ptr());
    let pause = GetProcAddress(module, b"PondPause\0".as_ptr());
    if [show, resize, close, frame, input].contains(&0) {
        FreeLibrary(module);
        CoUninitialize();
        return None;
    }
    // The host may have outstanding WebView callbacks after PondClose.
    // Keep this module mapped until process exit.
    let api = Host {
        show: std::mem::transmute::<H, Show>(show),
        resize: std::mem::transmute::<H, Notify>(resize),
        close: std::mem::transmute::<H, Notify>(close),
        frame: std::mem::transmute::<H, Frame>(frame),
        input: std::mem::transmute::<H, Input>(input),
        pause: (pause != 0).then(|| std::mem::transmute::<H, Pause>(pause)),
    };
    HOST.set(Some(api));
    Some(api)
}

pub fn active(h: H) -> bool {
    OWNER.get() == h && h != 0
}

pub fn showing() -> bool {
    OWNER.get() != 0
}

pub unsafe fn open(h: H, persist: bool) -> Result<(), &'static str> {
    let profile = home().join("PondWeb");
    let api = load().ok_or("清溪锦鲤不可用，请检查 Pond 组件。")?;
    if !profile.is_absolute() || fs::create_dir_all(&profile).is_err() {
        return Err("无法创建锦鲤数据目录，请检查写入权限。");
    }
    OWNER.set(h);
    SAVE_ON_DISPLAY.set(persist);
    if (api.show)(h, path_wide(&profile).as_ptr()) < 0 {
        close(h);
        return Err("清溪锦鲤启动失败，请检查 WebView2。");
    }
    Ok(())
}

pub fn remember() {
    if READY_SHOWN.get() {
        crate::shell::save("koi.txt", "1");
    } else {
        SAVE_ON_DISPLAY.set(true);
    }
}

pub unsafe fn displayed() {
    if showing() && !READY_SHOWN.get() {
        if SAVE_ON_DISPLAY.replace(false) {
            crate::shell::save("koi.txt", "1");
        }
        READY_SHOWN.set(SetPropW(OWNER.get(), wide(READY).as_ptr(), 1) != 0);
    }
}

// Pointer belongs to the DLL and is valid only until the next UI message.
pub unsafe fn frame() -> Option<(*const u8, i32, i32)> {
    if !showing() {
        return None;
    }
    let (mut width, mut height) = (0, 0);
    let pixels = (HOST.get()?.frame)(OWNER.get(), &mut width, &mut height);
    (!pixels.is_null() && width > 0 && height > 0).then_some((pixels, width, height))
}

pub unsafe fn resize(h: H) {
    if active(h) {
        if let Some(api) = HOST.get() {
            (api.resize)(h);
        }
    }
}

pub fn paused() -> Option<bool> {
    HOST.get()?.pause?;
    showing().then_some(PAUSED.get())
}

pub unsafe fn toggle_pause(h: H) {
    if let Some(pause) = HOST.get().and_then(|host| host.pause).filter(|_| active(h)) {
        pointer(h, 4, 0, 0);
        PAUSED.set(!PAUSED.get());
        pause(h, i32::from(PAUSED.get()));
    }
}

pub unsafe fn pointer(h: H, kind: i32, x: i32, y: i32) {
    let Some(api) = HOST.get().filter(|_| active(h) && !PAUSED.get()) else {
        return;
    };
    match kind {
        0 => TRACKING.set(true),
        1 => {
            TRACKING.set(true);
            PRESSED.set(true);
        }
        2 if !PRESSED.replace(false) => return,
        4 => {
            if !TRACKING.replace(false) {
                return;
            }
            if PRESSED.replace(false) {
                (api.input)(h, 3, x, y);
            }
        }
        _ => {}
    }
    (api.input)(h, kind, x, y);
}

pub unsafe fn close(h: H) {
    if active(h) {
        OWNER.set(0);
        READY_SHOWN.set(false);
        SAVE_ON_DISPLAY.set(false);
        TRACKING.set(false);
        PRESSED.set(false);
        PAUSED.set(false);
        RemovePropW(h, wide(READY).as_ptr());
        if let Some(api) = HOST.get() {
            (api.close)(h);
        }
    }
}

pub unsafe fn shutdown(h: H) {
    close(h);
    if HOST.take().is_some() {
        CoUninitialize();
    }
}
