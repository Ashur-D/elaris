use std::env;
use std::ffi::OsStr;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

const SOURCES: &str = "src/platform/macos/swiftui";

fn output(program: &str, args: &[&str]) -> Result<String, String> {
    let result = Command::new(program).args(args).output().map_err(|e| format!("{program}: {e}"))?;
    if !result.status.success() {
        return Err(format!("{program}: {}", String::from_utf8_lossy(&result.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}

fn sources(path: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    println!("cargo::rerun-if-changed={}", path.display());
    if path.is_file() {
        if path.extension() != Some(OsStr::new("swift")) {
            return Err(format!("expected Swift sources, got {}", path.display()));
        }
        files.push(path.to_owned());
    } else {
        let entries = fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            if entry.path().extension() == Some(OsStr::new("swift")) {
                files.push(entry.path());
            }
        }
    }
    Ok(())
}

pub(super) fn compile() -> Result<(), String> {
    if env::var_os("CARGO_CFG_TARGET_OS").as_deref() != Some(OsStr::new("macos"))
        || env::var_os("CARGO_FEATURE_NATIVE_SWIFTUI").is_none()
    {
        return Ok(());
    }
    for var in ["MACOSX_DEPLOYMENT_TARGET", "DEVELOPER_DIR", "SDKROOT", "ELARIS_SWIFTUI_SOURCES"] {
        println!("cargo::rerun-if-env-changed={var}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?);
    let arch = env::var_os("CARGO_CFG_TARGET_ARCH").ok_or("missing CARGO_CFG_TARGET_ARCH")?;
    let arch = if arch == "aarch64" { "arm64" } else { arch.to_str().ok_or("invalid target architecture")? };
    let deployment = env::var_os("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|| "14.4".into());
    let target = format!("{arch}-apple-macosx{}", deployment.to_string_lossy());
    let sdk = output("xcrun", &["--sdk", "macosx", "--show-sdk-path"])?;
    let mut files = Vec::new();
    sources(Path::new(SOURCES), &mut files)?;
    let builtin = files.len();
    if let Some(paths) = env::var_os("ELARIS_SWIFTUI_SOURCES") {
        for path in env::split_paths(&paths).filter(|p| !p.as_os_str().is_empty()) {
            if !path.is_absolute() {
                return Err("ELARIS_SWIFTUI_SOURCES requires absolute paths".into());
            }
            sources(&path, &mut files)?;
        }
    }
    files.sort();
    files.dedup();
    let mut flags = vec![
        "-parse-as-library",
        "-emit-library",
        "-static",
        "-module-name",
        "ElarisSwiftUI",
        "-target",
        &target,
        "-sdk",
        &sdk,
    ];
    if files.len() > builtin {
        flags.extend(["-D", "ELARIS_CUSTOM_VIEWS"]);
    }
    if env::var_os("OPT_LEVEL").as_deref() != Some(OsStr::new("0")) {
        flags.extend(["-O", "-whole-module-optimization"]);
    }

    let mut hash = std::collections::hash_map::DefaultHasher::new();
    output("swiftc", &["--version"])?.hash(&mut hash);
    flags.hash(&mut hash);
    for file in &files {
        file.hash(&mut hash);
        fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?.hash(&mut hash);
    }
    let fingerprint = format!("{:016x}", hash.finish());
    let library = out.join("libElarisSwiftUI.a");
    let cache = out.join("swiftui_bridge.fingerprint");
    if !library.is_file() || !fs::read_to_string(&cache).is_ok_and(|cached| cached == fingerprint) {
        let status = Command::new("swiftc")
            .args(flags)
            .args(files)
            .arg("-o")
            .arg(&library)
            .status()
            .map_err(|e| format!("swiftc: {e}"))?;
        if !status.success() {
            return Err(format!("swiftc failed with {status}"));
        }
        fs::write(cache, fingerprint).map_err(|e| e.to_string())?;
    }
    println!("cargo::rustc-link-search=native={}", out.display());
    println!("cargo::rustc-link-lib=static=ElarisSwiftUI");
    // Optimized SwiftUI can reference Clang's OS-availability helper. Rust's final
    // link uses -nodefaultlibs, so explicitly link the selected Xcode runtime.
    let clang_resource_dir = output("xcrun", &["--sdk", "macosx", "clang", "-print-resource-dir"])?;
    let clang_runtime_dir = Path::new(&clang_resource_dir).join("lib/darwin");
    if !clang_runtime_dir.join("libclang_rt.osx.a").is_file() {
        return Err(format!("missing macOS compiler runtime in {}", clang_runtime_dir.display()));
    }
    println!("cargo::rustc-link-search=native={}", clang_runtime_dir.display());
    println!("cargo::rustc-link-lib=static:-bundle=clang_rt.osx");
    println!("cargo::rustc-link-lib=framework=SwiftUI");
    println!("cargo::rustc-link-lib=framework=AppKit");
    Ok(())
}
