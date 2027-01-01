#![windows_subsystem = "windows"]
#![allow(dead_code)]
mod calendar;
mod design;
mod finance;
mod football;
mod frame;
mod inventory;
mod journal;
mod koi;
mod markets;
mod month;
mod netpage;
mod network;
mod portfolio;
mod resourcepage;
mod resources;
mod shell;
mod startup;
mod stop;
mod ui;
mod util;
mod weather;
use shell::App;
use std::{cell::RefCell, env, fs};
use ui::{Canvas, Hit, Renderer};
use util::*;
type H = isize;
const RESOURCE_READY: u32 = 0x8053;
fn notify_resources(window: H) {
    unsafe {
        PostMessageW(window, RESOURCE_READY, 0, 0);
    }
}
#[derive(Default, Copy, Clone, Debug, PartialEq)]
#[repr(C)]
struct Rect {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}
#[repr(C)]
struct Tracking {
    size: u32,
    flags: u32,
    window: H,
    time: u32,
}
#[repr(C)]
struct Class {
    style: u32,
    proc: unsafe extern "system" fn(H, u32, usize, H) -> H,
    extra: i32,
    wextra: i32,
    instance: H,
    icon: H,
    cursor: H,
    bg: H,
    menu: H,
    name: *const u16,
}
#[repr(C)]
struct Monitor {
    size: u32,
    full: Rect,
    work: Rect,
    flags: u32,
}
#[repr(C)]
struct Tray {
    size: u32,
    window: H,
    id: u32,
    flags: u32,
    msg: u32,
    icon: H,
    tip: [u16; 128],
    state: u32,
    mask: u32,
    info: [u16; 256],
    timeout: u32,
    title: [u16; 64],
    kind: u32,
    guid: [u8; 16],
    balloon: H,
}
#[link(name = "user32")]
extern "system" {
    fn SetProcessDpiAwarenessContext(mode: H) -> i32;
    fn GetDpiForSystem() -> u32;
    fn GetDpiForWindow(win: H) -> u32;
    fn RegisterClassW(c: &Class) -> u16;
    fn CreateWindowExW(
        ex: u32,
        c: *const u16,
        n: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: H,
        menu: H,
        i: H,
        lp: H,
    ) -> H;
    fn ShowWindow(hwnd: H, how: i32) -> i32;
    fn SetForegroundWindow(h: H) -> i32;
    fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, hh: i32, f: u32) -> i32;
    fn GetWindowRect(h: H, r: &mut Rect) -> i32;
    fn GetClientRect(h: H, r: &mut Rect) -> i32;
    fn GetMessageW(msg: *mut u64, h: H, lo: u32, hi: u32) -> i32;
    fn TranslateMessage(m: *const u64) -> i32;
    fn DispatchMessageW(m: *const u64) -> H;
    fn PostQuitMessage(code: i32);
    fn PostMessageW(hwnd: H, m: u32, w: usize, l: H) -> i32;
    fn DefWindowProcW(h: H, m: u32, w: usize, l: H) -> H;
    fn LoadIconW(inst: H, id: usize) -> H;
    fn LoadCursorW(instance: H, id: usize) -> H;
    fn SetCursor(cur: H) -> H;
    fn GetCursorPos(point: &mut [i32; 2]) -> i32;
    fn ScreenToClient(hwnd: H, point: &mut [i32; 2]) -> i32;
    fn TrackMouseEvent(event: &mut Tracking) -> i32;
    fn SetTimer(h: H, id: usize, ms: u32, cb: H) -> usize;
    fn BeginPaint(h: H, p: *mut u64) -> H;
    fn EndPaint(h: H, p: *const u64) -> i32;
    fn GetDC(h: H) -> H;
    fn ReleaseDC(h: H, dc: H) -> i32;
    fn RedrawWindow(hwnd: H, rectangle: H, region: H, flags: u32) -> i32;
    fn GetUpdateRect(hwnd: H, rectangle: H, erase: i32) -> i32;
    fn InvalidateRect(h: H, r: H, erase: i32) -> i32;
    fn IsZoomed(h: H) -> i32;
    fn IsIconic(h: H) -> i32;
    fn IsWindowVisible(h: H) -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn MonitorFromWindow(h: H, flags: u32) -> H;
    fn GetMonitorInfoW(h: H, info: &mut Monitor) -> i32;
    fn MessageBoxW(h: H, s: *const u16, t: *const u16, f: u32) -> i32;
    fn RegisterWindowMessageW(n: *const u16) -> u32;
    fn FindWindowW(c: *const u16, t: H) -> H;
    fn GetKeyState(k: i32) -> i16;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: H) -> H;
}
#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(cmd: u32, n: &Tray) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: H) -> H;
    fn SelectObject(dc: H, obj: H) -> H;
    fn BitBlt(out: H, x: i32, y: i32, w: i32, h: i32, dc: H, sx: i32, sy: i32, mode: u32) -> i32;
    fn DeleteObject(h: H) -> i32;
    fn DeleteDC(h: H) -> i32;
}
#[link(name = "gdiplus")]
extern "system" {
    fn GdipCreateBitmapFromHBITMAP(bitmap: H, palette: H, image: &mut H) -> i32;
    fn GdipSaveImageToFile(img: H, path: *const u16, encoder: *const u32, params: H) -> i32;
    fn GdipDisposeImage(img: H) -> i32;
}
unsafe fn tray(h: H, op: u32) {
    let mut t: Tray = std::mem::zeroed();
    t.size = std::mem::size_of::<Tray>() as u32;
    t.window = h;
    t.id = 1;
    t.flags = 7;
    t.msg = 0x8021;
    t.icon = LoadIconW(GetModuleHandleW(0), 1);
    let name = wide("Codex Pulse");
    t.tip[..name.len()].copy_from_slice(&name);
    Shell_NotifyIconW(op, &t);
}
// Request a coalesced WM_PAINT without marking the entire window as exposed.
unsafe fn refresh(h: H) {
    if RedrawWindow(h, 0, 0, 2) == 0 {
        InvalidateRect(h, 0, 0);
    }
}
#[derive(Default)]
struct Wheel {
    page: Option<i32>,
    remainder: i32,
}
impl Wheel {
    fn steps(&mut self, page: i32, delta: i16) -> i32 {
        if self.page != Some(page) {
            self.page = Some(page);
            self.remainder = 0;
        }
        let sum = self.remainder + i32::from(delta);
        self.remainder = sum % 120;
        sum / 120
    }
}

struct Desktop {
    wheel: Wheel,
    app: App,
    render: Renderer,
    hits: Vec<Hit>,
    mx: f32,
    my: f32,
    tray: bool,
    taskbar: u32,
    normal: Rect,
    dpi: f32,
    down: Option<(i32, String)>,
    last: i64,
    frame: frame::Frame,
    tracking: bool,
    closing: bool,
    previous_theme: Option<ui::Theme>,
}
impl Desktop {
    fn target(&self, x: f32, y: f32) -> Option<(i32, String)> {
        self.hits
            .iter()
            .rev()
            .find(|p| p.inside(x, y))
            .map(|p| (p.page, p.id.clone()))
    }
    unsafe fn paint(&mut self, dc: H, w: i32, h: i32, output: frame::Output) -> bool {
        if w < 1 || h < 1 {
            return false;
        }
        let dpi = self.dpi;
        let mut c = Canvas::new(self.app.theme, dpi, self.mx, self.my);
        let pond = self.app.theme == ui::Theme::Koi && koi::frame().is_some();
        if pond {
            c.pond(self.app.koi_opacity);
        }
        self.app.draw(&mut c, w as f32 / dpi, h as f32 / dpi);
        if !self.app.mini && !pond {
            c.scene.tab = frame::cacheable_page(self.app.page, w, h);
        }
        self.hits = c.hits;
        self.frame
            .present(dc, w, h, c.scene, &mut self.render, output)
    }
    unsafe fn pointer(&mut self, h: H, x: f32, y: f32) {
        if self.frame.scene.responds((self.mx, self.my), (x, y)) {
            refresh(h);
        }
        self.mx = x;
        self.my = y;
    }
    unsafe fn resize(&mut self, h: H, mini: bool) {
        let mut r = Rect::default();
        GetWindowRect(h, &mut r);
        if IsZoomed(h) != 0 {
            ShowWindow(h, 9);
            GetWindowRect(h, &mut r);
        }
        let (mut w, mut height) = self.app.dimensions();
        if mini && self.app.mini {
            self.normal = r;
        }
        if mini && !self.app.mini && self.normal.r > 0 {
            w = (self.normal.r - self.normal.l) as f32 / self.dpi;
            height = (self.normal.b - self.normal.t) as f32 / self.dpi;
        }
        let mut info: Monitor = std::mem::zeroed();
        info.size = std::mem::size_of::<Monitor>() as u32;
        GetMonitorInfoW(MonitorFromWindow(h, 2), &mut info);
        let m = info.work;
        let ww = ((w * self.dpi).round() as i32).min(m.r - m.l);
        let hh = ((height * self.dpi).round() as i32).min(m.b - m.t);
        SetWindowPos(
            h,
            0,
            r.l.clamp(m.l, m.r - ww),
            r.t.clamp(m.t, m.b - hh),
            ww,
            hh,
            0x14,
        );
    }
    unsafe fn change_pond_theme(&mut self, h: H, enable: bool) {
        let old = self.app.theme;
        if enable && old != ui::Theme::Koi {
            self.previous_theme = Some(old);
            self.app.theme = ui::Theme::Koi;
        } else if !enable {
            if let Some(previous) = self.previous_theme.take() {
                if old == ui::Theme::Koi {
                    self.app.theme = previous;
                }
            }
        }
        self.app.menu = 0;
        if !self.app.mini && old.studio() != self.app.theme.studio() && IsZoomed(h) == 0 {
            self.resize(h, false);
        }
    }

    unsafe fn act(&mut self, h: H, page: i32, id: &str) {
        self.wheel = Wheel::default();
        if self.app.mini && id.starts_with("nav:") {
            self.app.mini = false;
            self.resize(h, true);
        }
        match id {
            "koi" | "koi-pause" => {
                self.app.menu = 0;
                PostMessageW(h, koi::OPEN, if id == "koi" { 3 } else { 2 }, 0);
                return;
            }
            "close" => {
                PostMessageW(h, 16, 0, 0);
                return;
            }
            "min" => {
                self.app.sync_resources(false);
                self.render.release_banner();
                self.frame = frame::Frame::default();
                ShowWindow(h, if self.tray { 0 } else { 6 });
                return;
            }
            "max" => {
                ShowWindow(h, if IsZoomed(h) != 0 { 9 } else { 3 });
            }
            "pin" => {
                self.app.pinned = !self.app.pinned;
                SetWindowPos(h, if self.app.pinned { -1 } else { -2 }, 0, 0, 0, 0, 0x13);
            }
            "mini" | "restore" => {
                self.app.mini = !self.app.mini;
                self.app.menu = 0;
                self.resize(h, true);
            }
            "startup" => {
                self.app.message = inventory::self_toggle();
                self.app.startup_changed(inventory::self_enabled());
                self.app.message_end = now() + 5;
            }
            _ => {
                let t = self.app.theme;
                let pg = self.app.page;
                self.app.action(page, id);
                if id.starts_with("skin:") {
                    shell::save("koi.txt", "0");
                    if t == ui::Theme::Koi {
                        // WebView teardown can pump messages. Release the Desktop borrow first.
                        PostMessageW(h, koi::COMMAND, 1, 0);
                    }
                }
                if self.app.theme != t {
                    if !self.app.mini && t.studio() != self.app.theme.studio() && IsZoomed(h) == 0 {
                        self.resize(h, false);
                    }
                }
                if pg != 6 && self.app.page == 6 && IsZoomed(h) == 0 {
                    self.resize(h, false);
                }
            }
        }
        self.app.tick(true);
        refresh(h);
    }
}
thread_local! {static DESK:RefCell<Option<Desktop>>=const{RefCell::new(None)};}
unsafe fn leave_pond(h: H, error: Option<&str>) {
    koi::close(h);
    DESK.with(|s| {
        if let Ok(mut cell) = s.try_borrow_mut() {
            if let Some(d) = cell.as_mut() {
                d.change_pond_theme(h, false);
                if let Some(reason) = error {
                    d.app.message = reason.into();
                    d.app.message_end = now() + 6;
                }
            }
        }
    });
    InvalidateRect(h, 0, 0);
}

// A second --koi launch should bring the existing background forward, never
// turn it off. Only an explicit menu action or Ctrl+K changes the saved choice.
unsafe fn pond_action(h: H, action: usize) {
    if action == 2 {
        koi::toggle_pause(h);
    } else if action == 1 && koi::active(h) {
        leave_pond(h, None);
        shell::save("koi.txt", "0");
    } else if action == 3 && koi::active(h) {
        koi::remember();
    } else if !koi::active(h) {
        let allowed = DESK.with(|s| {
            let Ok(mut cell) = s.try_borrow_mut() else { return false; };
            let Some(d) = cell.as_mut().filter(|d| !d.closing) else { return false; };
            d.change_pond_theme(h, true);
            true
        });
        if allowed {
            if let Err(reason) = koi::open(h, action == 1 || action == 3) {
                leave_pond(h, Some(reason));
            }
        }
    }
    InvalidateRect(h, 0, 0);
}

unsafe fn pond_command(h: H, cmd: usize) {
    if !koi::active(h) {
        return;
    }
    match cmd {
        1 => leave_pond(h, None),
        6 => leave_pond(h, Some("清溪锦鲤不可用，请检查 Pond 和 WebView2。")),
        7 | 8 if IsIconic(h) == 0 && IsWindowVisible(h) != 0 => {
            // Let any pending full paint rebuild the foreground first.
            if GetUpdateRect(h, 0, 0) != 0 {
                return;
            }
            let mut size = Rect::default();
            GetClientRect(h, &mut size);
            let dc = GetDC(h);
            if dc != 0 {
                let shown = DESK.with(|s| {
                    s.try_borrow().ok().is_some_and(|v| {
                        v.as_ref().is_some_and(|d| d.frame.animate(dc, size.r, size.b))
                    })
                });
                ReleaseDC(h, dc);
                if shown {
                    koi::displayed();
                } else {
                    InvalidateRect(h, 0, 0);
                }
            }
        }
        _ => {}
    }
}

unsafe fn pond_pointer(h: H, m: u32, l: H) {
    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
    let background = DESK.with(|s| {
        s.try_borrow().ok().is_some_and(|v| {
            v.as_ref().is_some_and(|d| {
                let (px, py) = (x as f32 / d.dpi, y as f32 / d.dpi);
                d.down.is_none() && d.app.menu == 0
                    && !d.hits.iter().any(|a| a.inside(px, py))
                    && !d.frame.scene.interactive(px, py)
            })
        })
    });
    let kind = if background { (m - 0x200) as i32 } else { 4 };
    koi::pointer(h, kind, x, y);
}

unsafe extern "system" fn window(h: H, m: u32, w: usize, l: H) -> H {
    if m == koi::OPEN {
        pond_action(h, w);
        return 0;
    }
    if m == koi::COMMAND {
        pond_command(h, w);
        return 0;
    }
    if m == 0x100 && w == 75 && GetKeyState(17) < 0 && GetKeyState(18) >= 0 {
        if l & (1 << 30) == 0 {
            pond_action(h, 1);
        }
        return 0;
    }
    if koi::active(h) {
        match m {
            0x02 => koi::close(h),
            0x05 | 0x18 | 0x47 => koi::resize(h),
            0x200..=0x202 => pond_pointer(h, m, l),
            0x08 | 0x1f | 0x215 | 0x2a3 => koi::pointer(h, 4, 0, 0),
            _ => {}
        }
    }
    if m == 0x83 {
        return 0;
    }
    if m == 0x14 {
        return 1;
    }
    if m == 0x24 {
        let a = l as *mut i32;
        let d = GetDpiForWindow(h) as f32 / 96.;
        let (x, y) = DESK
            .with(|s| {
                s.try_borrow().ok().and_then(|v| {
                    v.as_ref().map(|d| {
                        if d.app.mini {
                            (326., 108.)
                        } else if d.app.theme.studio() {
                            (940., 655.)
                        } else {
                            (706., 640.)
                        }
                    })
                })
            })
            .unwrap_or((320., 108.));
        *a.add(6) = (x * d) as i32;
        *a.add(7) = (y * d) as i32;
        let mut info: Monitor = std::mem::zeroed();
        info.size = std::mem::size_of::<Monitor>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(h, 2), &mut info) != 0 {
            *a.add(2) = info.work.r - info.work.l;
            *a.add(3) = info.work.b - info.work.t;
            *a.add(4) = info.work.l - info.full.l;
            *a.add(5) = info.work.t - info.full.t;
        }
        return 0;
    }
    if m == 0x02 {
        PostQuitMessage(0);
        return 0;
    }
    if m == 0x8021 || m == 0x8022 {
        if m == 0x8022 || l == 0x202 || l == 0x205 {
            ShowWindow(h, if IsIconic(h) != 0 { 9 } else { 5 });
            SetForegroundWindow(h);
        }
        return 0;
    }
    if m == 0x02e0 {
        let r = *(l as *const Rect);
        DESK.with(|s| {
            if let Ok(mut v) = s.try_borrow_mut() {
                if let Some(d) = v.as_mut() {
                    d.dpi = (w & 65535) as f32 / 96.;
                }
            }
        });
        SetWindowPos(h, 0, r.l, r.t, r.r - r.l, r.b - r.t, 0x14);
        koi::resize(h);
        InvalidateRect(h, 0, 0);
        return 0;
    }
    let result = DESK.with(|s| -> Option<H> {
        let mut cell = s.try_borrow_mut().ok()?;
        let d = cell.as_mut()?;
        let x = (l as i16) as f32 / d.dpi;
        let y = ((l >> 16) as i16) as f32 / d.dpi;
        if m == d.taskbar && d.tray {
            tray(h, 0);
            return Some(0);
        }
        match m {
            0x10 => {
                if !d.app.allow_close() {
                    d.closing = true;
                    d.app.message = "正在完成配置核验，请稍候…".into();
                    d.app.message_end = now() + 10;
                    return Some(0);
                }
                if d.tray {
                    tray(h, 2);
                }
                return None;
            }
            0x05 => {
                d.app.sync_resources(w != 1 && IsWindowVisible(h) != 0);
                if w == 1 {
                    d.render.release_banner();
                    d.frame = frame::Frame::default();
                }
                if w == 1 && d.tray {
                    ShowWindow(h, 0);
                }
                InvalidateRect(h, 0, 0);
            }
            0x18 => {
                d.app.sync_resources(w != 0 && IsIconic(h) == 0);
                return None;
            }
            RESOURCE_READY => {
                if d.app.sync_resources(IsIconic(h) == 0 && IsWindowVisible(h) != 0) {
                    refresh(h);
                }
            }
            0x317 | 0x318 => {
                let mut r = Rect::default();
                GetClientRect(h, &mut r);
                d.paint(w as H, r.r, r.b, frame::Output::Full);
                InvalidateRect(h, 0, 0);
            }
            0x0f => {
                let mut r = Rect::default();
                GetClientRect(h, &mut r);
                if GetUpdateRect(h, 0, 0) != 0 {
                    // A client expose may coincide with an internal paint.
                    // Include the model's dirty pixels as well.
                    InvalidateRect(h, 0, 0);
                    let mut ps = [0u64; 16];
                    let dc = BeginPaint(h, ps.as_mut_ptr());
                    if dc != 0 && IsIconic(h) == 0 {
                        let ok = d.paint(dc, r.r, r.b, frame::Output::Full);
                        if ok && d.frame.scene.pond {
                            koi::displayed();
                        } else if !ok && koi::active(h) && r.r > 0 && r.b > 0 {
                            PostMessageW(h, koi::COMMAND, 6, 0);
                        }
                    }
                    EndPaint(h, ps.as_ptr());
                } else if IsIconic(h) == 0 && IsWindowVisible(h) != 0 {
                    let dc = GetDC(h);
                    if dc != 0 {
                        let ok = d.paint(dc, r.r, r.b, frame::Output::Changes);
                        ReleaseDC(h, dc);
                        if ok && d.frame.scene.pond {
                            koi::displayed();
                        }
                        if !ok {
                            InvalidateRect(h, 0, 0);
                        }
                    }
                }
            }
            0x84 => {
                let mut r = Rect::default();
                GetWindowRect(h, &mut r);
                let px = x - r.l as f32 / d.dpi;
                let py = y - r.t as f32 / d.dpi;
                if !d.app.mini && IsZoomed(h) == 0 {
                    let left = px < 5.;
                    let right = px > (r.r - r.l) as f32 / d.dpi - 5.;
                    let top = py < 5.;
                    let bottom = py > (r.b - r.t) as f32 / d.dpi - 5.;
                    if top {
                        return Some(if left {
                            13
                        } else if right {
                            14
                        } else {
                            12
                        });
                    }
                    if bottom {
                        return Some(if left {
                            16
                        } else if right {
                            17
                        } else {
                            15
                        });
                    }
                    if left {
                        return Some(10);
                    }
                    if right {
                        return Some(11);
                    }
                }
                if py < if d.app.theme.studio() && !d.app.mini {
                        66.
                    } else {
                        43.
                    }
                    && d.target(px, py).is_none()
                {
                    return Some(2);
                }
                return Some(1);
            }
            0x20 => {
                if l & 65535 == 1 {
                    // WM_SETCURSOR precedes WM_MOUSEMOVE. Use the live client
                    // position for the cursor and track leave only on client entry.
                    if !d.tracking {
                        d.tracking = TrackMouseEvent(&mut Tracking {
                            size: std::mem::size_of::<Tracking>() as u32,
                            flags: 2,
                            window: h,
                            time: 0,
                        }) != 0;
                    }
                    let mut pt = [0, 0];
                    let over = if GetCursorPos(&mut pt) != 0 && ScreenToClient(h, &mut pt) != 0 {
                        let (x, y) = (pt[0] as f32 / d.dpi, pt[1] as f32 / d.dpi);
                        d.hits.iter().any(|hit| hit.inside(x, y))
                    } else {
                        false
                    };
                    SetCursor(LoadCursorW(0, if over { 32649 } else { 32512 }));
                    return Some(1);
                }
                return None;
            }
            0x200 => {
                d.pointer(h, x, y);
            }
            0x2A3 => {
                d.tracking = false;
                d.pointer(h, -1., -1.);
            }
            0x201 => {
                d.down = d.target(x, y);
            }
            0x202 => {
                if let Some((pg, id)) = d.down.take() {
                    if d.target(x, y)
                        .as_ref()
                        .is_some_and(|(p, s)| *p == pg && *s == id)
                    {
                        d.act(h, pg, &id);
                    }
                }
            }
            0x20a => {
                // WM_MOUSEWHEEL supplies screen coordinates, including negatives on a second display.
                let mut point = [l as i16 as i32, (l >> 16) as i16 as i32];
                let (px, py) = if ScreenToClient(h, &mut point) != 0 {
                    (point[0] as f32 / d.dpi, point[1] as f32 / d.dpi)
                } else {
                    (d.mx, d.my)
                };
                let pg = d.target(px, py).map_or(d.app.page as i32, |a| a.0);
                let steps = d.wheel.steps(pg, (w >> 16) as i16);
                if steps != 0 {
                    for _ in 0..steps.unsigned_abs() {
                        d.app.action(pg, if steps > 0 { "__up" } else { "__down" });
                    }
                    refresh(h);
                }
            }
            0x100 => {
                match w {
                    117..=120 if l & (1 << 30) == 0 => {
                        d.act(h, -1, ["nav:5", "nav:2", "nav:4", "nav:3"][w - 117]);
                    }
                    77 if l & (1 << 30) == 0 && GetKeyState(17) < 0 => d.act(h, -1, "nav:6"),
                    27 => d.app.key("__esc"),
                    8 => d.app.key("__backspace"),
                    13 => d.app.key("__enter"),
                    _ => return None,
                }
                InvalidateRect(h, 0, 0);
            }
            0x102 => {
                if w >= 32 {
                    if let Some(ch) = char::from_u32(w as u32) {
                        d.app.key(&format!("__char:{ch}"));
                        InvalidateRect(h, 0, 0);
                    }
                }
            }
            0x113 => {
                let time = now();
                if time != d.last {
                    d.last = time;
                    let visible = IsIconic(h) == 0 && IsWindowVisible(h) != 0;
                    d.app.tick(visible);
                    if d.app.mini || !matches!(d.app.page, 1 | 6) {
                        d.render.expire_banner();
                    }
                    if d.closing && d.app.allow_close() {
                        PostMessageW(h, 16, 0, 0);
                    }
                    if visible {
                        refresh(h);
                    } else {
                        d.render.release_banner();
                        d.frame = frame::Frame::default();
                    }
                }
            }
            0x06 => {
                if w & 65535 == 0 {
                    d.wheel = Wheel::default();
                }
                if w & 65535 == 0 && d.app.menu != 0 {
                    d.app.menu = 0;
                    InvalidateRect(h, 0, 0);
                }
                return None;
            }
            _ => return None,
        }
        Some(0)
    });
    result.unwrap_or_else(|| DefWindowProcW(h, m, w, l))
}

fn main() {
    // The confirmation helper has no profile, window, tray or monitoring jobs.
    if env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--confirm-startup")
    {
        let args = env::args_os().collect::<Vec<_>>();
        let rc = if args.len() == 3 {
            args[2].to_str().map_or(2, inventory::confirm_startup)
        } else {
            2
        };
        std::process::exit(rc);
    }
    if !home().is_absolute() || fs::create_dir_all(home()).is_err() {
        unsafe {
            MessageBoxW(
                0,
                wide("无法创建数据目录，请检查程序目录的写入权限。").as_ptr(),
                wide("Codex Pulse").as_ptr(),
                16,
            );
        }
        std::process::exit(1)
    }
    let args: Vec<String> = env::args().collect();
    let start_pond = args.iter().any(|a| a == "--koi");
    let arg = |name: &str| {
        args.iter()
            .position(|s| s == name)
            .and_then(|i| args.get(i + 1))
    };
    let no_tray =
        args.iter().any(|s| s == "--no-tray") || env::var_os("CODEX_PULSE_HOME").is_some();
    let capture = arg("--capture").filter(|_| no_tray && env::var_os("CODEX_PULSE_HOME").is_some());
    let mut hash = 0u64;
    for b in home().to_string_lossy().to_lowercase().bytes() {
        hash = hash.wrapping_mul(131).wrapping_add(b as u64);
    }
    unsafe {
        SetProcessDpiAwarenessContext(-4);
        let cls = wide(&format!("PulseRustWindow{hash:x}"));
        let existing = FindWindowW(cls.as_ptr(), 0);
        if existing != 0 && capture.is_none() {
            PostMessageW(existing, 0x8022, 0, 0);
            if start_pond {
                PostMessageW(existing, koi::OPEN, 0, 0);
            }
            return;
        }
        let dpi = GetDpiForSystem() as f32 / 96.;
        let mut app = App::new();
        app.auto = inventory::self_enabled();
        app.tick(true);
        let (dw, dh) = app.dimensions();
        let desk = Desktop {
            wheel: Wheel::default(),
            app,
            render: Renderer::new(),
            hits: Vec::new(),
            mx: -1.,
            my: -1.,
            tray: !no_tray
                && env::current_exe()
                    .ok()
                    .and_then(|p| {
                        p.parent().map(|d| {
                            d.ends_with("outputs")
                                && p.file_name().is_some_and(|f| f == "Codex Pulse.exe")
                        })
                    })
                    .unwrap_or(false),
            taskbar: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            normal: Rect::default(),
            dpi,
            down: None,
            last: now(),
            frame: frame::Frame::default(),
            tracking: false,
            closing: false,
            previous_theme: None,
        };
        if let Some(path) = capture {
            let mut desk = desk;
            let scale = arg("--scale")
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(1.)
                .clamp(0.75, 3.);
            desk.dpi = scale;
            let dc = GetDC(0);
            let w = (dw * scale).round() as i32;
            let h = (dh * scale).round() as i32;
            if let Some(steps) = arg("--actions") {
                for step in steps.split(',') {
                    let page = if step == "theme" { -1 } else { desk.app.page as i32 };
                    desk.app.action(page, step);
                    desk.app.tick(true);
                }
            }
            let ok = desk.paint(dc, w, h, frame::Output::Capture(path));
            ReleaseDC(0, dc);
            if !ok {
                std::process::exit(2)
            }
            return;
        }
        let module = GetModuleHandleW(0);
        let class = Class {
            style: 11,
            proc: window,
            extra: 0,
            wextra: 0,
            instance: module,
            icon: LoadIconW(module, 1),
            cursor: LoadCursorW(0, 32512),
            bg: 0,
            menu: 0,
            name: cls.as_ptr(),
        };
        let sw = GetSystemMetrics(0);
        let sh = GetSystemMetrics(1);
        let ww = ((dw * dpi) as i32).min(sw);
        let hh = ((dh * dpi) as i32).min(sh - 50);
        let use_tray = desk.tray;
        DESK.with(|s| s.replace(Some(desk)));
        RegisterClassW(&class);
        let h = CreateWindowExW(
            0x40000,
            cls.as_ptr(),
            wide("Codex Pulse").as_ptr(),
            0x800f0000u32,
            (sw - ww) / 2,
            (sh - hh) / 2 - 20,
            ww,
            hh,
            0,
            0,
            module,
            0,
        );
        if h == 0 {
            MessageBoxW(
                0,
                wide("无法创建 Codex Pulse 窗口").as_ptr(),
                wide("Codex Pulse").as_ptr(),
                16,
            );
            return;
        }
        if use_tray {
            tray(h, 0);
        }
        SetTimer(h, 1, 250, 0);
        ShowWindow(h, 5);
        DESK.with(|s| {
            if let Some(d) = s.borrow_mut().as_mut() {
                d.app.attach_resources(h);
            }
        });
        let specified = ui::THEMES.iter().any(|t| args.contains(&format!("--{t:?}").to_lowercase()));
        if start_pond || (!specified && shell::pref("koi.txt") == "1") {
            PostMessageW(h, koi::OPEN, 0, 0);
        }
        let mut msg = [0u64; 8];
        while GetMessageW(msg.as_mut_ptr(), 0, 0, 0) > 0 {
            TranslateMessage(msg.as_ptr());
            DispatchMessageW(msg.as_ptr());
        }
        koi::shutdown(h);
        DESK.with(|s| s.take());
    }
}

#[test]
fn koi_is_the_seventh_palette_choice_in_every_theme_and_size() {
    let mut app = App::new();
    app.page = 2;
    for theme in ui::THEMES.into_iter().chain([ui::Theme::Koi]) {
        app.theme = theme;
        for mini in [false, true] {
            app.mini = mini;
            let (w,h) = app.dimensions();
            for menu in [0,1,2,3] {
                app.menu = menu;
                let mut c = Canvas::new(theme, 1.75, -1., -1.);
                app.draw(&mut c,w,h);
                let koi: Vec<_> = c.hits.iter().filter(|hit|hit.id=="koi").collect();
                if menu != 1 {
                    assert!(koi.is_empty());
                    continue;
                }
                assert_eq!(koi.len(),1);
                let row = koi[0];
                assert!(row.x>=0. && row.y>=0. && row.x+row.w<=w && row.y+row.h<=h);
                let mut skins = 0;
                for hit in c.hits.iter().filter(|hit|hit.id.starts_with("skin:")) {
                    assert!(hit.y+hit.h<=row.y);
                    skins += 1;
                }
                assert_eq!(skins,ui::THEMES.len());
            }
        }
    }
}

#[test]
fn wheel_accumulates_high_resolution_input_per_page() {
    let mut wheel = Wheel::default();
    assert_eq!(wheel.steps(5, 30), 0);
    assert_eq!(wheel.steps(5, 60), 0);
    assert_eq!(wheel.steps(5, 30), 1);
    assert_eq!(wheel.steps(5, -240), -2);
    assert_eq!(wheel.steps(5, 80), 0);
    assert_eq!(wheel.steps(1, 40), 0);
    assert_eq!(wheel.steps(1, -40), 0);
    assert_eq!(wheel.steps(1, -120), -1);
}
