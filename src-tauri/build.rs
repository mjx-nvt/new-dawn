fn main() {
    // Re-embed sqlx migrations when a file is added or changed (`sqlx::migrate!` reads them at compile time).
    println!("cargo:rerun-if-changed=migrations");
    translate_helper();
    voices_helper();
    pdf_helper();
    tauri_build::build()
}

/// Apple's on-device translation (D-046): `helpers/translate.swift` built for the target as
/// `binaries/newdawn-translate-<triple>`, which Tauri bundles beside the app (`externalBin`) and
/// copies beside the dev binary. The deployment target matches `minimumSystemVersion`; the
/// Translation framework is weak-linked (macOS 15+), the helper checks the rest itself.
fn translate_helper() {
    println!("cargo:rerun-if-changed=helpers/translate.swift");
    let target = std::env::var("TARGET").expect("cargo sets TARGET");
    let arch = match target.split('-').next() {
        Some("aarch64") => "arm64",
        Some(other) => other,
        None => panic!("unexpected target {target}"),
    };
    std::fs::create_dir_all("binaries").expect("creating src-tauri/binaries");
    let out = format!("binaries/newdawn-translate-{target}");
    let status = std::process::Command::new("xcrun")
        .args(["swiftc", "-parse-as-library", "-O", "-target"])
        .arg(format!("{arch}-apple-macos14.2"))
        .args(["-Xlinker", "-weak_framework", "-Xlinker", "Translation"])
        .args(["helpers/translate.swift", "-o", &out])
        .status()
        .expect("running swiftc (Xcode or its command line tools)");
    assert!(status.success(), "building helpers/translate.swift failed");
}

/// The minutes' PDF (D-099): `helpers/pdf.swift` — WebKit's printing of the print page — built
/// like the translation helper as `binaries/newdawn-pdf-<triple>`.
fn pdf_helper() {
    println!("cargo:rerun-if-changed=helpers/pdf.swift");
    let target = std::env::var("TARGET").expect("cargo sets TARGET");
    let arch = match target.split('-').next() {
        Some("aarch64") => "arm64",
        Some(other) => other,
        None => panic!("unexpected target {target}"),
    };
    std::fs::create_dir_all("binaries").expect("creating src-tauri/binaries");
    let out = format!("binaries/newdawn-pdf-{target}");
    let status = std::process::Command::new("xcrun")
        .args(["swiftc", "-O", "-target"])
        .arg(format!("{arch}-apple-macos14.2"))
        .args(["helpers/pdf.swift", "-o", &out])
        .status()
        .expect("running swiftc (Xcode or its command line tools)");
    assert!(status.success(), "building helpers/pdf.swift failed");
}

/// Who spoke (D-094): `helpers/voices` — FluidAudio (the pinned submodule) and its `main.swift` —
/// built with SwiftPM for the target as `binaries/newdawn-voices-<triple>`, bundled and copied
/// like the translation helper. Its build folder stays in `target/`; nothing is downloaded (the
/// package declares no remote dependency or binary).
fn voices_helper() {
    for path in ["helpers/voices/Package.swift", "helpers/voices/Sources", "helpers/voices/FluidAudio/Sources"] {
        println!("cargo:rerun-if-changed={path}");
    }
    assert!(
        std::path::Path::new("helpers/voices/FluidAudio/Sources/FluidAudio").exists(),
        "FluidAudio is missing: run `git submodule update --init` (D-094)"
    );
    let target = std::env::var("TARGET").expect("cargo sets TARGET");
    let arch = match target.split('-').next() {
        Some("aarch64") => "arm64",
        Some(other) => other,
        None => panic!("unexpected target {target}"),
    };
    let triple = format!("{arch}-apple-macosx14.2");
    let swift = |extra: &[&str]| {
        let mut command = std::process::Command::new("xcrun");
        command
            .args(["swift", "build", "-c", "release", "--product", "newdawn-voices"])
            .args(["--package-path", "helpers/voices", "--scratch-path", "target/swift-voices"])
            .args(["--triple", &triple])
            .args(extra);
        command
    };
    let status = swift(&[])
        .status()
        .expect("running swift build (Xcode or its command line tools)");
    assert!(status.success(), "building helpers/voices failed");
    let bin = swift(&["--show-bin-path"]).output().expect("asking swift build for its output");
    let built = std::path::Path::new(String::from_utf8_lossy(&bin.stdout).trim()).join("newdawn-voices");
    std::fs::create_dir_all("binaries").expect("creating src-tauri/binaries");
    std::fs::copy(&built, format!("binaries/newdawn-voices-{target}"))
        .unwrap_or_else(|err| panic!("copying {}: {err}", built.display()));
}
