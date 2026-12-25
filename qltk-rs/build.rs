use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for ent in entries {
        let p = ent.path();
        if p.is_dir() {
            collect_files(root, &p, out);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(root) {
                let web_path = rel.to_string_lossy().replace('\\', "/");
                out.push((web_path, p));
            }
        }
    }
}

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

    // 1. Embed all frontend/ static files
    let frontend_dir = repo_root.join("frontend");
    println!("cargo:rerun-if-changed={}", frontend_dir.display());
    let mut files = Vec::new();
    collect_files(&frontend_dir, &frontend_dir, &mut files);

    let mut code = String::from("pub fn lookup_frontend_asset(path: &str) -> Option<(&'static [u8], &'static str)> {\n    match path {\n");
    for (web_path, abs_path) in &files {
        println!("cargo:rerun-if-changed={}", abs_path.display());
        let mime = if web_path.ends_with(".html") {
            "text/html; charset=utf-8"
        } else if web_path.ends_with(".css") {
            "text/css; charset=utf-8"
        } else if web_path.ends_with(".js") {
            "application/javascript; charset=utf-8"
        } else if web_path.ends_with(".png") {
            "image/png"
        } else if web_path.ends_with(".svg") {
            "image/svg+xml"
        } else if web_path.ends_with(".ico") {
            "image/x-icon"
        } else if web_path.ends_with(".json") {
            "application/json; charset=utf-8"
        } else {
            "application/octet-stream"
        };
        let esc = abs_path.to_string_lossy().replace('\\', "\\\\");
        code.push_str(&format!(
            "        {:?} => Some((include_bytes!(\"{}\"), {:?})),\n",
            web_path, esc, mime
        ));
    }
    code.push_str("        _ => None,\n    }\n}\n");

    let ico_path = repo_root.join("build").join("windows").join("icon.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());
    if ico_path.is_file() {
        let esc = ico_path.to_string_lossy().replace('\\', "\\\\");
        code.push_str(&format!(
            "pub const APP_ICON_BYTES: &[u8] = include_bytes!(\"{}\");\n",
            esc
        ));
    } else {
        code.push_str("pub const APP_ICON_BYTES: &[u8] = &[];\n");
    }

    let emblem_path = repo_root.join("internal").join("store").join("assets").join("emblem.png");
    println!("cargo:rerun-if-changed={}", emblem_path.display());
    if emblem_path.is_file() {
        let esc = emblem_path.to_string_lossy().replace('\\', "\\\\");
        code.push_str(&format!(
            "pub const EMBEDDED_EMBLEM_PNG: &[u8] = include_bytes!(\"{}\");\n",
            esc
        ));
    } else {
        code.push_str("pub const EMBEDDED_EMBLEM_PNG: &[u8] = &[];\n");
    }

    fs::write(out_dir.join("embedded_assets.rs"), code).unwrap();

    // 2. Compile Win32 icon + Common Controls v6 manifest resource (Windows only)
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if let Some(windres) = find_windres() {
            let manifest_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="3.0.0.0" processorArchitecture="amd64" name="ModX.HTeam.AutoUpSM" type="win32"/>
  <description>MOD X - H TEAM Auto Up SM (Full Rust)</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;
            let manifest_file = out_dir.join("app.manifest");
            fs::write(&manifest_file, manifest_xml).unwrap();
            let mut rc = String::new();
            if ico_path.is_file() {
                let ico_rc = ico_path.to_string_lossy().replace('\\', "/");
                rc.push_str(&format!("1 ICON \"{}\"\n", ico_rc));
            }
            let man_rc = manifest_file.to_string_lossy().replace('\\', "/");
            rc.push_str(&format!("1 24 \"{}\"\n", man_rc));
            let rc_file = out_dir.join("app.rc");
            let res_obj = out_dir.join("app_res.o");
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
