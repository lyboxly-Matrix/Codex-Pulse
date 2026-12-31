use std::{path::PathBuf, process::Command};
fn main() {
    // The portable EXE and tray ZIP use the same binary. A source build
    // without the optional bundle can still load the adjacent Pond folder.
    println!("cargo:rustc-check-cfg=cfg(bundled_pond)");
    println!("cargo:rerun-if-env-changed=PULSE_POND_DIR");
    if let Some(dir) = std::env::var_os("PULSE_POND_DIR") {
        let dir = PathBuf::from(dir).canonicalize().expect("Invalid PULSE_POND_DIR");
        for file in ["PulsePond.dll", "WebView2Loader.dll", "WebView2-LICENSE.txt", "WebView2-NOTICE.txt"] {
            assert!(dir.join(file).is_file(), "Pond bundle missing {file}");
            println!("cargo:rerun-if-changed={}", dir.join(file).display());
        }
        println!("cargo:rustc-env=POND_RESOURCES={}", dir.display());
        println!("cargo:rustc-cfg=bundled_pond");
    }
    println!("cargo:rerun-if-changed=pulse.rc");
    println!("cargo:rerun-if-changed=assets/Pulse.ico");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        let obj = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("pulse.o");
        println!("cargo:rerun-if-env-changed=WINDRES");
        let rc = std::env::var_os("WINDRES").unwrap_or_else(|| "windres".into());
        assert!(Command::new(rc)
            .args(["-i", "pulse.rc", "-O", "coff", "-o"])
            .arg(&obj)
            .status()
            .expect("GNU builds require windres on PATH, or set WINDRES")
            .success());
        println!(
            "cargo:rustc-link-arg-bin=codex-pulse-native={}",
            obj.display()
        );
        return;
    }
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
}
