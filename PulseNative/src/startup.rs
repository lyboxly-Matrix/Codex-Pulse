//! Pure interpretation of startup metadata. No registry writes or process
//! control here. An unknown record is always distinct from 'disabled'.
pub fn pulse_startup_state(package: i32, code: u32) -> i32 {
    match (package, code) {
        (0, 2 | 6) | (1, 2 | 4) => 1,
        (0, 3 | 7) | (1, 0 | 1 | 3) => 0,
        _ => -1,
    }
}
pub fn executable(s: &str) -> Option<&str> {
    let s = s.trim_start();
    let raw = if let Some(q) = s.strip_prefix('"') {
        let (path, rest) = q.split_once('"')?;
        if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
            return None;
        }
        path
    } else {
        let n = s.as_bytes().windows(4).enumerate().find_map(|(i, w)| {
            if i == 0 || !w.eq_ignore_ascii_case(b".exe") {
                return None;
            }
            let after = &s[i + 4..];
            (after.is_empty() || after.starts_with(char::is_whitespace)).then_some(i + 4)
        })?;
        let path = &s[..n];
        if path.contains(" -") || path.contains(" /") {
            return None;
        }
        path
    };
    if raw.contains(['\0', '\n', '\r'])
        || !raw
            .as_bytes()
            .last_chunk::<4>()?
            .eq_ignore_ascii_case(b".exe")
    {
        return None;
    }
    Some(raw)
}
pub fn safe_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.len() < 7 || !bytes[0].is_ascii_alphabetic() || &bytes[1..3] != b":\\" {
        return false;
    }
    if path[3..].contains([':', '?', '*', '%', '"', '<', '>', '|', '/'])
        || bytes.iter().any(|&c| c < 32)
    {
        return false;
    }
    let Some(file) = path.rsplit('\\').next() else {
        return false;
    };
    let hosts = [
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "wscript.exe",
        "cscript.exe",
        "rundll32.exe",
        "regsvr32.exe",
        "mshta.exe",
        "explorer.exe",
        "dllhost.exe",
        "conhost.exe",
        "svchost.exe",
    ];
    !hosts.iter().any(|host| file.eq_ignore_ascii_case(host))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrapper_and_argument_guards() {
        assert_eq!(
            executable(r#"  "D:\目录 1\🪟.exe" -x"#),
            Some(r"D:\目录 1\🪟.exe")
        );
        assert_eq!(
            executable(r"D:\local folder\App.EXE /quiet"),
            Some(r"D:\local folder\App.EXE")
        );
        assert_eq!(executable(r#" "D:\x.exe"bad"#), None);
        assert_eq!(executable(r"D:\start.bat -hidden a.exe"), None);
        for bad in [
            r"\\host\share\x.exe",
            r"C:\tmp\CMD.EXE",
            r"D:\x:other.exe",
            r"C:\*\x.exe",
        ] {
            assert!(!safe_path(bad));
        }
    }
    #[test]
    fn same_code_different_registration() {
        assert_eq!(pulse_startup_state(1, 4), 1);
        assert_eq!(pulse_startup_state(0, 4), -1);
        assert_eq!(pulse_startup_state(0, 7), 0);
        assert_eq!(pulse_startup_state(1, 7), -1);
    }
}
