use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(out) = Command::new("rc.exe").arg("/?").output() {
        if out.status.success() || !out.stdout.is_empty() || !out.stderr.is_empty() {
            return Some(PathBuf::from("rc.exe"));
        }
    }

    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(kits_bin) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.join("x64").join("rc.exe").is_file())
            .collect();
        versions.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
        if let Some(best) = versions.first() {
            return Some(best.join("x64").join("rc.exe"));
        }
    }

    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/pats.ico");
    println!("cargo:rerun-if-changed=assets/pats-unread.ico");
    println!("cargo:rerun-if-changed=assets/pats-standby.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR not set"));
    let out_res = out_dir.join("app.res");
    let rc_path = Path::new("assets/app.rc");

    let rc_exe = find_rc_exe().expect("Windows SDK rc.exe not found");
    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&out_res)
        .arg(rc_path)
        .status()
        .expect("failed to execute rc.exe");

    assert!(status.success(), "rc.exe failed with status: {status}");
    println!("cargo:rustc-link-arg-bin=agy-notif-bar={}", out_res.display());
}
