//! CPU / working-set sampling for the Resources page. The kernel handles are
//! scoped to a single read. The UI keeps its own previous frame and passes
//! stable identities to distinguish restarted processes.
use std::collections::HashMap;
use std::mem::size_of;
use std::sync::Arc;

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Clock {
    qpc: i64,
    idle: i64,
    total: i64,
    filetime: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Identity {
    created: i64,
    pid: u32,
    reserved: u32,
}

#[repr(C)]
struct Reading {
    created: i64,
    processor: i64,
    working: i64,
    pid: u32,
    window: i32,
    path: *const u16,
    chars: u32,
    reserved: u32,
}

// The snapshot owns the batch until the reader finishes processing the frame.
// Both rows and UTF-16 strings have stable addresses throughout the borrow.
#[repr(C)]
pub struct Snapshot {
    clock: Clock,
    memory_total: i64,
    memory_used: i64,
    rows: *const Reading,
    count: i32,
    unavailable: i32,
    lease: *mut Batch,
}

#[derive(Default)]
struct Batch {
    rows: Vec<Reading>,
    names: Vec<Box<[u16]>>,
}

#[repr(C)]
#[derive(Default)]
struct MemoryStatus {
    size: u32,
    load: u32,
    total: i64,
    available: i64,
    remaining: [i64; 5],
}

#[repr(C)]
#[derive(Default)]
struct MemoryCounters {
    size: u32,
    faults: u32,
    peak: usize,
    working: usize,
    remaining: [usize; 6],
}

type Handle = isize;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn GetLastError() -> u32;
    fn QueryPerformanceCounter(count: *mut i64) -> i32;
    fn GetSystemTimeAsFileTime(time: *mut u64);
    fn GlobalMemoryStatusEx(memory: *mut MemoryStatus) -> i32;
    fn GetActiveProcessorGroupCount() -> u16;
    fn GetSystemTimes(idle: *mut i64, kernel: *mut i64, user: *mut i64) -> i32;
    fn K32EnumProcesses(pids: *mut u32, bytes: u32, needed: *mut u32) -> i32;
    fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetProcessTimes(
        handle: Handle,
        created: *mut i64,
        exit: *mut i64,
        kernel: *mut i64,
        user: *mut i64,
    ) -> i32;
    fn K32GetProcessMemoryInfo(handle: Handle, memory: *mut MemoryCounters, bytes: u32) -> i32;
    fn QueryFullProcessImageNameW(
        handle: Handle,
        flags: u32,
        buffer: *mut u16,
        length: *mut u32,
    ) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(visitor: unsafe extern "system" fn(Handle, isize) -> i32, data: isize) -> i32;
    fn IsWindowVisible(window: Handle) -> i32;
    fn GetWindowThreadProcessId(window: Handle, pid: *mut u32) -> u32;
    fn GetWindowLongW(window: Handle, index: i32) -> i32;
    fn GetWindow(window: Handle, command: u32) -> Handle;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(window: Handle, attr: u32, value: *mut i32, bytes: u32) -> i32;
}

struct Process(Handle);
impl Drop for Process {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn image_path(handle: Handle, buffer: &mut Vec<u16>) -> Option<Box<[u16]>> {
    let mut n = buffer.len() as u32;
    if unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut n) } == 0 {
        if unsafe { GetLastError() } != 122 || buffer.len() >= 32768 {
            return None;
        }
        buffer.resize(32768, 0);
        n = buffer.len() as u32;
        if unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut n) } == 0 {
            return None;
        }
    }
    // Preserve unpaired UTF-16 units. Never touch the filesystem or a UNC share.
    let path = buffer.get_mut(..n as usize)?;
    let mut start = 0;
    if path.starts_with(&[92, 92, 63, 92]) {
        start = 4;
        if path.len() >= 8
            && path[4..8]
                .iter()
                .zip(b"UNC\\")
                .all(|(&c, &v)| c <= 127 && (c as u8).eq_ignore_ascii_case(&v))
        {
            start = 6;
            path[6] = 92;
        }
    }
    (path.len() > start).then(|| Box::from(&path[start..]))
}

#[derive(Default)]
struct Windows {
    enumerated: bool,
    owners: HashMap<u32, i32>,
}

// No UI Automation, window text or cross-process messages in the sampler.
unsafe extern "system" fn visit(window: Handle, context: isize) -> i32 {
    let owners = &mut *(context as *mut Windows);
    owners.enumerated = true;
    if IsWindowVisible(window) == 0 {
        return 1;
    }
    let mut pid = 0;
    if GetWindowThreadProcessId(window, &mut pid) == 0 {
        return 1;
    }
    let Some(visible) = owners.owners.get_mut(&pid) else {
        return 1;
    };
    if *visible == 1 {
        return 1;
    }
    let style = GetWindowLongW(window, -20);
    if style & 0x40000 == 0 && (style & (0x80 | 0x08000000) != 0 || GetWindow(window, 4) != 0) {
        return 1;
    }
    let mut cloaked = 0;
    if DwmGetWindowAttribute(window, 14, &mut cloaked, 4) != 0 {
        *visible = -1;
    } else if cloaked == 0 {
        *visible = 1;
    }
    1
}

fn read_process(
    process: &Process,
    pid: u32,
    prior: Option<&i64>,
    batch: &mut Batch,
    buffer: &mut Vec<u16>,
) -> Option<()> {
    let (mut created, mut exit, mut kernel, mut user) = (0, 0, 0, 0);
    let mut memory = MemoryCounters::default();
    if process.0 == 0
        || unsafe { GetProcessTimes(process.0, &mut created, &mut exit, &mut kernel, &mut user) }
            == 0
        || unsafe {
            K32GetProcessMemoryInfo(process.0, &mut memory, size_of::<MemoryCounters>() as u32)
        } == 0
    {
        return None;
    }
    let (path, chars) = if prior == Some(&created) {
        (std::ptr::null(), 0)
    } else {
        let name = image_path(process.0, buffer)?;
        let info = (name.as_ptr(), name.len() as u32);
        batch.names.push(name);
        info
    };
    batch.rows.push(Reading {
        created,
        processor: kernel + user,
        working: memory.working as i64,
        pid,
        window: -1,
        path,
        chars,
        reserved: 0,
    });
    Some(())
}

fn sample(prior: &[Identity]) -> Result<Snapshot, u32> {
    let mut session = 0;
    let mut status = MemoryStatus {
        size: size_of::<MemoryStatus>() as u32,
        ..Default::default()
    };
    let mut clock = Clock::default();
    let (mut total, mut used) = (0, 0);
    unsafe {
        if ProcessIdToSessionId(GetCurrentProcessId(), &mut session) == 0 {
            return Err(GetLastError().max(1));
        }
        if GlobalMemoryStatusEx(&mut status) != 0 && status.available <= status.total {
            total = status.total;
            used = total - status.available;
        }
        QueryPerformanceCounter(&mut clock.qpc);
        GetSystemTimeAsFileTime((&mut clock.filetime as *mut i64).cast());
        let (mut kernel, mut user) = (0, 0);
        // GetSystemTimes only sees this thread's processor group. On larger
        // machines leave the global percentage unknown rather than undercount.
        if GetActiveProcessorGroupCount() == 1
            && GetSystemTimes(&mut clock.idle, &mut kernel, &mut user) != 0
        {
            clock.total = kernel + user;
        }
    }
    let mut ids = vec![0_u32; 512];
    loop {
        let bytes = (ids.len() * 4) as u32;
        let mut needed = 0;
        if unsafe { K32EnumProcesses(ids.as_mut_ptr(), bytes, &mut needed) } == 0 {
            return Err(unsafe { GetLastError() }.max(1));
        }
        if needed < bytes {
            ids.truncate((needed / 4) as usize);
            break;
        }
        if ids.len() >= 1 << 22 {
            return Err(8);
        }
        ids.resize(ids.len() * 2, 0);
    }
    let previous: HashMap<_, _> = prior.iter().map(|p| (p.pid, p.created)).collect();
    let mut batch = Box::<Batch>::default();
    let mut windows = Windows::default();
    let mut buffer = vec![0; 512];
    let mut unavailable = 0;
    for pid in ids {
        if pid == 0 {
            continue;
        }
        let process = Process(unsafe { OpenProcess(0x1000, 0, pid) });
        let mut owner = 0;
        if unsafe { ProcessIdToSessionId(pid, &mut owner) } == 0 || owner != session {
            continue;
        }
        if read_process(&process, pid, previous.get(&pid), &mut batch, &mut buffer).is_some() {
            windows.owners.insert(pid, 0);
        } else {
            unavailable += 1;
        }
    }
    if unsafe { EnumWindows(visit, &mut windows as *mut Windows as isize) } != 0
        && windows.enumerated
    {
        for row in &mut batch.rows {
            row.window = windows.owners.get(&row.pid).copied().unwrap_or(-1);
        }
    }
    Ok(Snapshot {
        clock,
        memory_total: total,
        memory_used: used,
        rows: batch.rows.as_ptr(),
        count: batch.rows.len() as i32,
        unavailable,
        lease: Box::into_raw(batch),
    })
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Member {
    created: i64,
    processor: i64,
    baseline: i64,
    working: i64,
    group: u32,
    window: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Usage {
    memory: i64,
    cpu: f64,
    window: i32,
    reserved: u32,
}

fn summarize(
    before: Clock,
    now: Clock,
    frequency: i64,
    members: &[Member],
    groups: &mut [Usage],
) -> f64 {
    let elapsed =
        if before.total > 0 && now.qpc > before.qpc && now.qpc - before.qpc <= frequency * 10 {
            now.total - before.total
        } else {
            0
        };
    groups.fill(Usage::default());
    for row in members {
        let Some(group) = groups.get_mut(row.group as usize) else {
            continue;
        };
        group.memory += row.working;
        if group.window != 1 && row.window != 0 {
            group.window = row.window;
        }
        if group.cpu < 0.0 {
            continue;
        }
        // -1 means the PID has no matching creation time in the previous
        // frame. Count newly born children only within a valid time interval.
        let old = row.baseline;
        if elapsed <= 0
            || row.processor < old
            || (old < 0
                && (before.filetime <= 0
                    || row.created <= before.filetime
                    || row.created > now.filetime
                    || now.filetime - before.filetime > 100_000_000))
        {
            group.cpu = -1.0;
        } else {
            group.cpu = (group.cpu + 100.0 * (row.processor - old.max(0)) as f64 / elapsed as f64)
                .min(100.0);
        }
    }
    // Kernel time includes idle time. Unknown data is not a zero sample.
    let idle = now.idle - before.idle;
    if elapsed > 0 && idle >= 0 && idle <= elapsed {
        100.0 * (elapsed - idle) as f64 / elapsed as f64
    } else {
        -1.0
    }
}

#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct Point {
    seconds: f64,
    percent: f64,
}

#[repr(C)]
#[derive(Default)]
pub struct Trace {
    mean: f64,
    peak: f64,
    minimum: f64,
    count: i32,
    cpu_high: i32,
    memory_low: i32,
    memory_high: i32,
}

fn append(points: &mut [Point], count: usize, seconds: f64, percent: f64) -> Trace {
    let mut count = count.min(points.len());
    if !(0.0..=100.0).contains(&percent) || !seconds.is_finite() || points.is_empty() {
        return Trace::default();
    }
    if count > 0 {
        let interval = seconds - points[count - 1].seconds;
        if !(0.0..=10.0).contains(&interval) {
            count = 0;
        } else if interval < 0.25 {
            count -= 1;
        }
    }
    // At most 241 points fit in one minute at the accepted sample cadence.
    let mut expired = 0;
    while expired < count && seconds - points[expired].seconds > 60.0 {
        expired += 1;
    }
    if count == points.len() {
        expired = expired.max(1);
    }
    points.copy_within(expired..count, 0);
    count -= expired;
    points[count] = Point { seconds, percent };
    count += 1;
    let (mut sum, mut peak, mut minimum) = (0.0, percent, percent);
    for p in &points[..count] {
        sum += p.percent;
        peak = peak.max(p.percent);
        minimum = minimum.min(p.percent);
    }
    let cpu_high = if peak <= 8.0 {
        10
    } else if peak <= 17.0 {
        20
    } else if peak <= 35.0 {
        40
    } else if peak <= 55.0 {
        60
    } else if peak <= 75.0 {
        80
    } else {
        100
    };
    let memory_low = (((minimum - 2.0) / 5.0).floor() as i32 * 5).clamp(0, 90);
    let memory_high = (((peak + 2.0) / 5.0).ceil() as i32 * 5).clamp(memory_low + 10, 100);
    Trace {
        mean: sum / count as f64,
        peak,
        minimum,
        count: count as i32,
        cpu_high,
        memory_low,
        memory_high,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_layout_x64() {
        assert_eq!(size_of::<Reading>(), 48);
        assert_eq!(size_of::<Snapshot>(), 72);
        assert_eq!(size_of::<MemoryStatus>(), 64);
        assert_eq!(size_of::<MemoryCounters>(), 72);
        assert_eq!(size_of::<Member>(), 40);
        assert_eq!(size_of::<Usage>(), 24);
        assert_eq!(size_of::<Trace>(), 40);
    }

    #[test]
    fn grouped_cpu_and_reused_pid() {
        let previous = Clock {
            qpc: 10,
            idle: 50,
            total: 100,
            filetime: 500,
        };
        let current = Clock {
            qpc: 20,
            idle: 90,
            total: 200,
            filetime: 600,
        };
        let mut rows = [
            Member {
                created: 300,
                processor: 40,
                baseline: 20,
                working: 1 << 34,
                group: 0,
                window: -1,
            },
            Member {
                created: 501,
                processor: 10,
                baseline: -1,
                working: 123,
                group: 0,
                window: 1,
            },
        ];
        let mut groups = [Usage::default()];
        assert_eq!(summarize(previous, current, 10, &rows, &mut groups), 60.0);
        assert_eq!(groups[0].cpu, 30.0);
        assert_eq!(groups[0].memory, (1 << 34) + 123);
        assert_eq!(groups[0].window, 1);
        rows[1].created = 500;
        summarize(previous, current, 10, &rows, &mut groups);
        assert_eq!(groups[0].cpu, -1.0);
    }

    #[test]
    fn trace_interval_and_resets() {
        let mut points = [Point::default(); 241];
        let mut trace = Trace::default();
        for i in 0..500 {
            trace = append(&mut points, trace.count as usize, i as f64 * 0.25, 51.2);
        }
        assert_eq!(trace.count, 241);
        assert_eq!((trace.memory_low, trace.memory_high), (45, 55));
        assert_eq!(points[240].seconds - points[0].seconds, 60.0);
        trace = append(&mut points, 241, 150.0, 30.0);
        assert_eq!((trace.count, trace.cpu_high), (1, 40));
        assert_eq!(append(&mut points, 1, 152.0, f64::NAN).count, 0);
    }

    #[test]
    fn native_sample_owns_current_process_and_reuses_name() {
        let pid = unsafe { GetCurrentProcessId() };
        let snap = sample(&[]).unwrap();
        let batch = unsafe { Box::from_raw(snap.lease) };
        let this = batch.rows.iter().find(|p| p.pid == pid).unwrap();
        assert!(this.chars > 0 && this.created > 0 && this.working > 0);
        let known = [Identity {
            created: this.created,
            pid,
            reserved: 0,
        }];
        let next = sample(&known).unwrap();
        let cached = unsafe { Box::from_raw(next.lease) };
        assert!(cached.rows.iter().any(|p| p.pid == pid && p.path.is_null()));
    }

    #[test]
    fn frame_reuses_owned_path_only_for_the_same_instance() {
        let pid = unsafe { GetCurrentProcessId() };
        let (first, _) = frame(&Previous::default()).unwrap();
        let key = *first.items.keys().find(|k| k.0 == pid).unwrap();
        let path = &first.items[&key].path;
        let (mut second, report) = frame(&first).unwrap();
        assert!(Arc::ptr_eq(path, &second.items[&key].path));
        assert!(report.apps.iter().any(|r| r.members.contains(&key)));

        let mut old = second.items.remove(&key).unwrap();
        old.path = Arc::from(r"D:\expired.exe");
        let expired = (pid, key.1 - 1);
        second.items.insert(expired, old);
        let (fresh, _) = frame(&second).unwrap();
        assert_eq!(&fresh.items[&key].path, path);
        assert!(!fresh.items.contains_key(&expired));
    }

    #[test]
    fn empty_cached_path_is_requeried() {
        let pid = unsafe { GetCurrentProcessId() };
        let (mut prior, _) = frame(&Previous::default()).unwrap();
        let key = *prior.items.keys().find(|k| k.0 == pid).unwrap();
        prior.items.get_mut(&key).unwrap().path = Arc::from("");
        let (next, _) = frame(&prior).unwrap();
        assert!(!next.items[&key].path.is_empty());
    }
}
#[derive(Default, Clone)]
pub struct Row {
    pub path: String,
    pub name: String,
    pub cpu: f64,
    pub bytes: i64,
    pub members: Vec<(u32, i64)>,
    pub visible: bool,
}
#[derive(Default)]
pub struct Report {
    pub apps: Vec<Row>,
    pub cpu: f64,
    pub total: i64,
    pub used: i64,
}
struct CachedProcess {
    processor: i64,
    path: Arc<str>,
}
#[derive(Default)]
pub struct Previous {
    clock: Clock,
    items: HashMap<(u32, i64), CachedProcess>,
}
pub fn frame(prior: &Previous) -> Result<(Previous, Report), u32> {
    #[link(name = "kernel32")]
    extern "system" {
        fn QueryPerformanceFrequency(q: *mut i64) -> i32;
    }
    let known: Vec<_> = prior
        .items
        .iter()
        .filter_map(|(&(pid, created), item)| {
            (created > 0 && !item.path.is_empty()).then_some(Identity {
                created,
                pid,
                reserved: 0,
            })
        })
        .collect();
    let snapshot = sample(&known)?;
    let batch = unsafe { Box::from_raw(snapshot.lease) };
    let mut frequency = 0;
    unsafe {
        QueryPerformanceFrequency(&mut frequency);
    }
    let mut names = HashMap::new();
    let mut report = Report {
        total: snapshot.memory_total,
        used: snapshot.memory_used,
        ..Default::default()
    };
    let mut next = Previous {
        clock: snapshot.clock,
        ..Default::default()
    };
    let mut members = vec![];
    for r in &batch.rows {
        let key = (r.pid, r.created);
        let previous = prior.items.get(&key);
        // Only a matching identity can borrow the previous frame's owned path.
        // A new path must be copied before the snapshot lease is released.
        let path: Arc<str> = match (r.path.is_null(), r.chars) {
            (true, 0) if r.created > 0 => {
                let Some(item) = previous.filter(|p| !p.path.is_empty()) else {
                    continue;
                };
                Arc::clone(&item.path)
            }
            (false, n) if n > 0 => {
                String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(r.path, n as usize) })
                    .into()
            }
            _ => continue,
        };
        let group = *names.entry(path.to_lowercase()).or_insert_with(|| {
            let name = std::path::Path::new(&*path)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            report.apps.push(Row {
                path: path.to_string(),
                name,
                ..Default::default()
            });
            report.apps.len() - 1
        });
        report.apps[group].members.push(key);
        next.items.insert(
            key,
            CachedProcess {
                processor: r.processor,
                path,
            },
        );
        members.push(Member {
            created: r.created,
            processor: r.processor,
            baseline: previous.map_or(-1, |p| p.processor),
            working: r.working,
            group: group as u32,
            window: r.window,
        });
    }
    let mut groups = vec![Usage::default(); report.apps.len()];
    report.cpu = summarize(prior.clock, next.clock, frequency, &members, &mut groups);
    for (row, v) in report.apps.iter_mut().zip(groups) {
        row.bytes = v.memory;
        row.cpu = v.cpu;
        row.visible = v.window != 0;
    }
    Ok((next, report))
}
