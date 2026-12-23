//! Sound needs the linker to find libasound on Linux. Normally the distribution's
//! ALSA development package (libasound2-dev / alsa-lib-devel) provides
//! "libasound.so". When only the runtime library "libasound.so.2" is installed,
//! point the linker at it through a private symlink so the game still builds.
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let dirs = [
        format!("/usr/lib/{arch}-linux-gnu"),
        "/usr/lib64".to_string(),
        "/usr/lib".to_string(),
        "/lib64".to_string(),
        "/lib".to_string(),
    ];
    if dirs.iter().any(|d| Path::new(d).join("libasound.so").exists()) {
        return;
    }
    let Some(runtime) = dirs.iter().map(|d| Path::new(d).join("libasound.so.2")).find(|p| p.exists()) else {
        println!("cargo:warning=ALSA not found: install libasound2-dev (Debian/Ubuntu) or alsa-lib-devel (Fedora)");
        return;
    };
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let link = out.join("libasound.so");
    let _ = std::fs::remove_file(&link);
    #[cfg(unix)]
    if std::os::unix::fs::symlink(&runtime, &link).is_ok() {
        println!("cargo:rustc-link-search=native={}", out.display());
    }
}
