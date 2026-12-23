use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=locales");
    println!("cargo:rerun-if-changed=assets");
    let built = env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.parse().ok())
        .and_then(chrono::DateTime::from_timestamp_secs)
        .unwrap_or_else(|| std::time::SystemTime::now().into());
    println!(
        "cargo:rustc-env=ZANKYO_BUILD_DATE={}",
        built.format("%Y.%m.%d")
    );
    println!("cargo:rerun-if-changed=packaging/zankyo.rc");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (mut compiler, resource) = if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc" {
        let file = out.join("zankyo.res");
        let mut rc = Command::new("rc.exe");
        rc.args(["/nologo", "/fo"]).arg(&file);
        (rc, file)
    } else {
        let file = out.join("zankyo.o");
        let mut rc = Command::new("x86_64-w64-mingw32-windres");
        rc.args(["-O", "coff", "-o"]).arg(&file);
        (rc, file)
    };
    let status = compiler.arg("packaging/zankyo.rc").status().unwrap();
    assert!(status.success(), "Failed to compile the application icon");
    println!("cargo:rustc-link-arg-bin=zankyo={}", resource.display());
}
