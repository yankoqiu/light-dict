fn main() {
    #[cfg(windows)]
    if std::env::var_os("CARGO_FEATURE_DESKTOP").is_some() {
        println!("cargo:rerun-if-changed=assets/icon.rc");
        println!("cargo:rerun-if-changed=assets/light-dict.ico");
        println!("cargo:rerun-if-changed=assets/ocr/LICENSE.txt");
        println!("cargo:rerun-if-changed=assets/ocr/NOTICE.txt");
        embed_resource::compile_for("assets/icon.rc", ["light-dict"], embed_resource::NONE)
            .manifest_required()
            .expect("compile LightDict application icon");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
        || std::env::var_os("CARGO_FEATURE_DESKTOP").is_none()
    {
        return;
    }
    let src = "src/platform/macos/native.m";
    println!("cargo:rerun-if-changed={src}");
    let dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        _ => panic!("unsupported macOS architecture"),
    };
    assert!(
        std::process::Command::new("xcrun")
            .args([
                "clang",
                "-arch",
                arch,
                "-mmacosx-version-min=14.0",
                "-fobjc-arc",
                "-fblocks",
                "-O2",
                "-c",
                src,
                "-o"
            ])
            .arg(dir.join("native.o"))
            .status()
            .unwrap()
            .success()
    );
    assert!(
        std::process::Command::new("xcrun")
            .args(["ar", "rcs"])
            .arg(dir.join("liblightdict.a"))
            .arg(dir.join("native.o"))
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-lib=static=lightdict");
    for f in [
        "AppKit",
        "AVFoundation",
        "ApplicationServices",
        "ScreenCaptureKit",
        "ServiceManagement",
        "Vision",
        "CoreGraphics",
        "Foundation",
    ] {
        println!("cargo:rustc-link-lib=framework={f}");
    }
}
