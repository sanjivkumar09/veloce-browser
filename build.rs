use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(out) = Command::new("where").arg("rc.exe").output() {
        if out.status.success() {
            if let Some(line) = String::from_utf8_lossy(&out.stdout).lines().next() {
                let p = PathBuf::from(line.trim());
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(kits_bin) {
        let mut versions: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|x| x.path())).collect();
        versions.sort();
        versions.reverse();
        for ver in versions {
            for arch in ["x64", "x86"] {
                let candidate = ver.join(arch).join("rc.exe");
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/branding/veloce.ico");
    println!("cargo:rerun-if-changed=assets/branding/veloce.rc");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join("veloce.res");

    let rc = find_rc_exe().expect("Windows SDK rc.exe not found; cannot embed veloce.ico");
    let status = Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&res_path)
        .arg("assets/branding/veloce.rc")
        .status()
        .expect("Failed to execute rc.exe");
    assert!(status.success(), "rc.exe failed to compile veloce.rc");

    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}
