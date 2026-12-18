use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn find_windres() -> Option<PathBuf> {
    for cand in [
        PathBuf::from(r"C:\Tools\mingw64\bin\windres.exe"),
        PathBuf::from("windres.exe"),
        PathBuf::from("x86_64-w64-mingw32-windres.exe"),
    ] {
        if cand.is_file() {
            return Some(cand);
        }
    }
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let p = dir.join("windres.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.parent().unwrap().to_path_buf();
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let ico_path = repo_root.join("build").join("windows").join("icon.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if let Some(windres) = find_windres() {
            let mut rc = String::new();
            if ico_path.is_file() {
                let ico_rc = ico_path.to_string_lossy().replace('\\', "/");
                rc.push_str(&format!("1 ICON \"{}\"\n", ico_rc));
            }
            if !rc.is_empty() {
                let rc_file = out_dir.join("viewer.rc");
                let res_obj = out_dir.join("viewer_res.o");
                fs::write(&rc_file, rc).unwrap();
                let status = Command::new(&windres)
                    .args([
                        rc_file.to_str().unwrap(),
                        "-O",
                        "coff",
                        "-o",
                        res_obj.to_str().unwrap(),
                    ])
                    .status();
                if matches!(status, Ok(s) if s.success()) && res_obj.is_file() {
                    println!("cargo:rustc-link-arg={}", res_obj.display());
                }
            }
        }
    }
}
