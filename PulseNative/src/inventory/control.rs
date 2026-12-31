//! Inline login preferences. Only preferences of an existing, re-identified
//! registration are mutable. Never edit another application's command line.
use super::*;
use std::hash::{Hash, Hasher};

const STATE: &str = "State";
const ONCE: &str = "UserEnabledStartupOnce";
const POLICY: &str = "此启动项由系统策略管理";
const UNKNOWN: &str = "无法确认启动记录格式，已保留原状态";
const ACCESS: &str = "Windows 未允许修改此启动项，已保留原状态";
const REVERTED: &str = "校验失败，已恢复原设置";
type Action<T> = Result<T, &'static str>;
static UNDO: Mutex<Option<(Entry, Entry)>> = Mutex::new(None);

fn dword(n: u32) -> Value {
    Value {
        kind: 4,
        raw: n.to_le_bytes().to_vec(),
    }
}

pub(super) fn package_policy_allows() -> bool {
    let path = r"Software\Microsoft\Windows\CurrentVersion\Policies\System";
    [
        "EnableFullTrustStartupTasks",
        "EnableUwpStartupTasks",
        "SupportFullTrustStartupTasks",
        "SupportUwpStartupTasks",
    ]
    .iter()
    .all(|name| match value(MACHINE, path, name) {
        Ok(None) => true,
        Ok(Some(val)) => val.number() == Some(if name.starts_with("Enable") { 2 } else { 1 }),
        Err(_) => false,
    })
}

impl Entry {
    // Reorder-safe UI key. Raw commands and private paths stay out of hit IDs.
    pub fn control_id(&self) -> String {
        let mut h = std::hash::DefaultHasher::new();
        self.hash(&mut h);
        format!("item:{:016x}", h.finish())
    }
    pub fn machine(&self) -> bool {
        self.machine
    }
    pub fn blocked(&self) -> Option<&'static str> {
        if matches!(self.origin, Origin::Mock) {
            return None;
        }
        if self.key.is_empty() || self.enabled.is_none() {
            return Some(UNKNOWN);
        }
        if self.machine && self.key.eq_ignore_ascii_case("SecurityHealth") {
            return Some("Windows 安全通知受保护，保留当前状态");
        }
        let code = approval_code(self.approval.as_ref());
        match &self.origin {
            Origin::Package(family, _, allowed) => {
                let s = self.approval.as_ref().and_then(Value::number);
                if !allowed || matches!(s, Some(3 | 4)) {
                    return Some(POLICY);
                }
                let safe = |id: &str| {
                    !id.is_empty() && !id.contains(['\\', '/', '\0']) && !matches!(id, "." | "..")
                };
                if !self.machine
                    && safe(family)
                    && safe(&self.key)
                    && matches!(s, Some(0..=2))
                    && matches!(self.once.as_ref().and_then(Value::number), Some(0 | 1))
                {
                    None
                } else {
                    Some(UNKNOWN)
                }
            }
            Origin::Run(..) if self.group == "Run" || (self.machine && self.group == "Run32") => {
                desktop_rule(code)
            }
            Origin::Link(..) if self.group == "StartupFolder" => desktop_rule(code),
            _ => Some(UNKNOWN),
        }
    }
    fn package(&self) -> bool {
        matches!(self.origin, Origin::Package(..))
    }
    fn next(&self) -> Action<Entry> {
        if let Some(reason) = self.blocked() {
            return Err(reason);
        }
        let enable = !self.enabled.ok_or(UNKNOWN)?;
        let mut next = self.clone();
        next.enabled = Some(enable);
        if self.package() {
            next.approval = Some(dword(if enable { 2 } else { 1 }));
            if enable {
                next.once = Some(dword(1));
            }
        } else {
            next.approval = Some(approval(enable));
        }
        Ok(next)
    }
}
fn desktop_rule(code: Option<u32>) -> Option<&'static str> {
    match code {
        Some(2 | 3) => None,
        Some(6 | 7) => Some("Windows 特殊审批记录，保留当前状态"),
        _ => Some(UNKNOWN),
    }
}

fn current(e: &Entry) -> bool {
    let mut entries = Vec::new();
    match e.origin {
        Origin::Run(_, view) => runs(&mut entries, if e.machine { MACHINE } else { USER }, view),
        Origin::Link(..) => folder(&mut entries, !e.machine),
        Origin::Package(..) => packages(&mut entries),
        Origin::Mock => return false,
    }
    entries.iter().filter(|v| *v == e).count() == 1
}

fn open_preference(e: &Entry) -> Result<Key, i32> {
    if isolated() || e.blocked().is_some() {
        return Err(5);
    }
    let (base, path) = match &e.origin {
        Origin::Package(family, ..) => (USER, format!(r"{APPS}\{family}\{}", e.key)),
        Origin::Run(..) | Origin::Link(..) if e.machine => {
            (MACHINE, format!(r"{APPROVED}\{}", e.group))
        }
        Origin::Run(..) | Origin::Link(..) => {
            return Key::edit_user(&format!(r"{APPROVED}\{}", e.group)).ok_or(5)
        }
        Origin::Mock => return Err(5),
    };
    let mut handle = 0;
    let status = unsafe { RegOpenKeyExW(base, wide(&path).as_ptr(), 0, 3 | VIEW64, &mut handle) };
    if status != 0 {
        return Err(status);
    }
    Ok(Key(handle))
}

// Keep comparison and rollback independent of registry I/O for failure tests.
trait Store {
    fn matches(&self, name: &str, want: Option<&Value>) -> bool;
    fn write(&self, name: &str, v: Option<&Value>) -> bool;
}
impl Store for Key {
    fn matches(&self, name: &str, want: Option<&Value>) -> bool {
        self.get(name).is_ok_and(|v| v.as_ref() == want)
    }
    fn write(&self, name: &str, v: Option<&Value>) -> bool {
        self.put(name, v)
    }
}
fn commit(
    k: &impl Store,
    before: &Entry,
    after: &Entry,
    verify: impl Fn(&Entry) -> bool,
) -> Action<()> {
    let name = if before.package() { STATE } else { &before.key };
    let matches = |e: &Entry| {
        k.matches(name, e.approval.as_ref()) && (!e.package() || k.matches(ONCE, e.once.as_ref()))
    };
    if !matches(before) {
        return Err(DRIFT);
    }
    let pair = before.once != after.once;
    if pair && !k.write(ONCE, after.once.as_ref()) {
        return Err(ACCESS);
    }
    let ready = || {
        k.matches(name, before.approval.as_ref())
            && (!after.package() || k.matches(ONCE, after.once.as_ref()))
    };
    let wrote = ready() && k.write(name, after.approval.as_ref());
    if wrote && matches(after) && verify(after) {
        return Ok(());
    }
    // Never overwrite an intervening change by another app or Windows.
    if wrote && matches(after) {
        k.write(name, before.approval.as_ref());
    }
    if pair && ready() {
        k.write(ONCE, before.once.as_ref());
    }
    if matches(before) && verify(before) {
        Err(if wrote { REVERTED } else { ACCESS })
    } else {
        Err(FAILED)
    }
}

// The helper receives one bounded hex string, never a registry key, file
// path or command. Match an existing all-users registration, including its
// exact previous state. The prefix preserves the original FILETIME on undo.
fn token(e: &Entry, desired: Option<&Value>) -> Action<String> {
    if !e.machine || e.package() || e.blocked().is_some() || matches!(e.origin, Origin::Mock) {
        return Err(DRIFT);
    }
    let code = approval_code(desired);
    if !matches!(code, Some(2 | 3)) || e.enabled != Some(code == Some(3)) {
        return Err(DRIFT);
    }
    let raw = desired.map_or(&[0u8; 12][..], |v| v.raw.as_slice());
    let digest = util::sha256(format!("{e:?}|{raw:?}").as_bytes());
    let suffix = digest.get(..40).ok_or(FAILED)?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect::<String>() + &suffix.to_ascii_lowercase())
}
fn target(s: &str) -> Action<Option<Value>> {
    if !elevation::valid_token(s) {
        return Err(DRIFT);
    }
    let raw = (0..24)
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect::<Vec<_>>();
    if raw == [0; 12] {
        return Ok(None);
    }
    let val = Value { kind: BINARY, raw };
    if !matches!(approval_code(Some(&val)), Some(2 | 3)) {
        return Err(DRIFT);
    }
    Ok(Some(val))
}
pub fn confirm_startup(s: &str) -> i32 {
    if isolated() {
        return 2;
    }
    let Ok(desired) = target(s) else { return 2 };
    if !elevation::pending(s) {
        return 2;
    }
    let _com = Apartment::new();
    let mut entries = Vec::new();
    runs(&mut entries, MACHINE, VIEW64);
    runs(&mut entries, MACHINE, VIEW32);
    folder(&mut entries, false);
    let mut found = entries
        .iter()
        .filter(|e| token(e, desired.as_ref()).is_ok_and(|v| v == s));
    let Some(e) = found.next() else { return 2 };
    if found.next().is_some() {
        return 2;
    }
    match apply(e, desired, None, false) {
        Ok(_) => 0,
        Err(DRIFT) => 2,
        Err(_) => 1,
    }
}

pub(super) fn apply(
    e: &Entry,
    desired: Option<Value>,
    once: Option<Value>,
    allow_prompt: bool,
) -> Action<Entry> {
    if isolated() {
        return Err(PROTECTED);
    }
    if let Some(reason) = e.blocked() {
        return Err(reason);
    }
    if !current(e) {
        return Err(DRIFT);
    }
    let mut after = e.clone();
    after.approval = desired;
    after.once = once;
    after.enabled = if e.package() {
        after
            .approval
            .as_ref()
            .and_then(Value::number)
            .and_then(|v| state(true, v))
    } else {
        approval_code(after.approval.as_ref()).and_then(|v| state(false, v))
    };
    if after.blocked().is_some() || after.enabled == e.enabled {
        return Err(DRIFT);
    }
    match open_preference(e) {
        Ok(k) => commit(&k, e, &after, current)?,
        Err(5) if e.machine && allow_prompt => {
            elevation::request(&token(e, after.approval.as_ref())?)?;
            if !current(&after) {
                return Err(FAILED);
            }
        }
        Err(ERROR_NOT_FOUND) => return Err(DRIFT),
        _ => return Err(ACCESS),
    }
    Ok(after)
}

pub fn can_undo() -> bool {
    UNDO.lock().is_ok_and(|v| v.is_some())
}
pub fn toggle(e: &Entry) -> String {
    if isolated() {
        return PROTECTED.into();
    }
    let _com = Apartment::new();
    let Ok(_guard) = CHANGE.lock() else {
        return FAILED.into();
    };
    let desired = match e.next() {
        Ok(v) => v,
        Err(r) => return r.into(),
    };
    let after = match apply(e, desired.approval, desired.once, true) {
        Ok(v) => v,
        Err(r) => return r.into(),
    };
    let action = if after.enabled == Some(true) {
        "启用"
    } else {
        "禁用"
    };
    if let Ok(mut slot) = UNDO.lock() {
        *slot = Some((after, e.clone()));
    }
    format!("{} 已{action} · 下次登录生效", e.name)
}
pub fn undo() -> String {
    if isolated() {
        return PROTECTED.into();
    }
    let _com = Apartment::new();
    let Ok(_guard) = CHANGE.lock() else {
        return FAILED.into();
    };
    let Ok(mut slot) = UNDO.lock() else {
        return FAILED.into();
    };
    let Some((e, before)) = slot.as_ref() else {
        return "没有可撤销的更改".into();
    };
    match apply(e, before.approval.clone(), before.once.clone(), true) {
        Ok(saved) => {
            *slot = None;
            format!("已撤销 · {}", saved.name)
        }
        Err(reason) => reason.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    struct Memory {
        values: RefCell<HashMap<String, Value>>,
        fail_at: Cell<usize>,
        writes: Cell<usize>,
    }
    impl Memory {
        fn new(e: &Entry) -> Self {
            let mut data = HashMap::new();
            if let Some(a) = &e.approval {
                data.insert(
                    if e.package() {
                        STATE.into()
                    } else {
                        e.key.clone()
                    },
                    a.clone(),
                );
            }
            if let Some(a) = &e.once {
                data.insert(ONCE.into(), a.clone());
            }
            Self {
                values: RefCell::new(data),
                fail_at: Cell::new(0),
                writes: Cell::new(0),
            }
        }
    }
    impl Store for Memory {
        fn matches(&self, name: &str, v: Option<&Value>) -> bool {
            self.values.borrow().get(name) == v
        }
        fn write(&self, name: &str, v: Option<&Value>) -> bool {
            self.writes.set(self.writes.get() + 1);
            if self.writes.get() == self.fail_at.get() {
                return false;
            }
            if let Some(v) = v {
                self.values.borrow_mut().insert(name.into(), v.clone());
            } else {
                self.values.borrow_mut().remove(name);
            }
            true
        }
    }
    fn package(code: u32, once: u32) -> Entry {
        let mut e = mock("示例", "打包应用", "", false);
        e.key = "StartupTask".into();
        e.origin = Origin::Package("Demo_12345".into(), r"D:\示例".into(), true);
        e.enabled = state(true, code);
        e.approval = Some(dword(code));
        e.once = Some(dword(once));
        e
    }
    fn machine() -> Entry {
        let mut e = mock("示例", "所有用户", "", true);
        e.key = "Demo".into();
        e.group = "Run".into();
        e.origin = Origin::Run(
            Value {
                kind: 1,
                raw: vec![0; 2],
            },
            VIEW64,
        );
        e
    }
    #[test]
    fn existing_package_pairs_and_undo() {
        for (code, once) in [(0, 0), (1, 1), (2, 0), (2, 1)] {
            let e = package(code, once);
            let k = Memory::new(&e);
            let next = e.next().unwrap();
            assert_eq!(next.approval, Some(dword(if code == 2 { 1 } else { 2 })));
            assert_eq!(next.once, Some(dword(if code == 2 { once } else { 1 })));
            commit(&k, &e, &next, |_| true).unwrap();
            commit(&k, &next, &e, |_| true).unwrap();
            assert!(k.matches(STATE, e.approval.as_ref()) && k.matches(ONCE, e.once.as_ref()));
        }
    }
    #[test]
    fn package_rejects_policy_and_invalid_values() {
        for code in [3, 4, 5, 99] {
            assert!(package(code, 1).next().is_err())
        }
        let mut e = package(0, 0);
        e.origin = Origin::Package("Pkg".into(), "".into(), false);
        assert_eq!(e.next().unwrap_err(), POLICY);
        let mut e = package(2, 0);
        e.key = r"Other\Subkey".into();
        assert!(e.next().is_err());
        assert!(package(0, 5).next().is_err());
        assert!(open_preference(&package(2, 1)).is_err());
    }
    #[test]
    fn rollback_on_second_write_or_failed_verification() {
        let e = package(0, 0);
        let next = e.next().unwrap();
        for fail in [0, 1, 2] {
            let k = Memory::new(&e);
            k.fail_at.set(fail);
            assert!(commit(&k, &e, &next, |v| v == &e).is_err());
            assert!(k.matches(STATE, e.approval.as_ref()) && k.matches(ONCE, e.once.as_ref()));
        }
        let k = Memory::new(&e);
        assert_eq!(
            commit(&k, &e, &next, |_| {
                k.values.borrow_mut().insert(STATE.into(), dword(3));
                false
            }),
            Err(FAILED)
        );
        assert!(k.matches(STATE, Some(&dword(3))));
    }
    #[test]
    fn no_writes_after_drift_and_undo_restores_absence() {
        let e = machine();
        let next = e.next().unwrap();
        let k = Memory::new(&e);
        assert_eq!(commit(&k, &next, &e, |_| true), Err(DRIFT));
        assert_eq!(k.writes.get(), 0);
        commit(&k, &e, &next, |_| true).unwrap();
        commit(&k, &next, &e, |_| true).unwrap();
        assert!(k.values.borrow().is_empty());
    }
    #[test]
    #[ignore = "optional, read-only compatibility check against the current Windows profile"]
    fn check_registered_items_read_only() {
        assert!(isolated());
        let _com = Apartment::new();
        let items = read();
        for source in [
            "当前用户",
            "启动文件夹",
            "打包应用",
            "所有用户",
            "全机 32 位",
            "公共启动项",
        ] {
            let rows: Vec<_> = items.iter().filter(|item| item.source == source).collect();
            let enabled: Vec<_> = rows
                .iter()
                .copied()
                .filter(|item| item.blocked().is_none())
                .collect();
            let mut ok = 0;
            for row in &enabled {
                let change = row.next().unwrap();
                if current(row)
                    && row.control_id() != change.control_id()
                    && (!row.machine || token(row, change.approval.as_ref()).is_ok())
                {
                    ok += 1;
                }
            }
            println!(
                "{source} total={} eligible={} rechecked={ok}",
                rows.len(),
                enabled.len()
            );
            assert_eq!(ok, enabled.len());
        }
    }
    #[test]
    fn elevated_request_bound_to_existing_registration_and_direction() {
        let e = machine();
        let next = e.next().unwrap();
        let s = token(&e, next.approval.as_ref()).unwrap();
        assert_eq!(target(&s).unwrap(), next.approval);
        assert_eq!(target(&token(&next, None).unwrap()).unwrap(), None);
        assert!(token(&e, None).is_err());
        let mut other = e.clone();
        other.key = "B".into();
        assert_ne!(token(&other, next.approval.as_ref()).unwrap(), s);
        other.key = "SecurityHealth".into();
        assert!(other.blocked().is_some());
        assert!(token(&package(1, 1), Some(&approval(true))).is_err());
        assert!(target(&"f".repeat(64)).is_err());
        assert_eq!(confirm_startup(&s), 2);
        assert!(open_preference(&e).is_err());
    }
}
