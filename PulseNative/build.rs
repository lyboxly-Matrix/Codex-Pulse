use std::{path::PathBuf, process::Command};
fn main() {
    let root =
        PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10");
    let version = std::fs::read_dir(root.join("bin"))
        .unwrap()
        .filter_map(|v| v.ok())
        .map(|v| v.path())
        .filter(|p| p.join("x64/rc.exe").is_file())
        .max()
        .expect("Windows SDK required");
    let inc = root.join("Include").join(version.file_name().unwrap());
    let res = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("pulse.res");
    assert!(Command::new(version.join("x64/rc.exe"))
        .arg("/nologo")
        .arg("/i")
        .arg(inc.join("um"))
        .arg("/i")
        .arg(inc.join("shared"))
        .arg("/fo")
        .arg(&res)
        .arg("pulse.rc")
        .status()
        .unwrap()
        .success());
    println!(
        "cargo:rustc-link-arg-bin=codex-pulse-native={}",
        res.display()
    );
    println!("cargo:rerun-if-changed=pulse.rc");
    println!("cargo:rerun-if-changed=assets/Pulse.ico");
}
