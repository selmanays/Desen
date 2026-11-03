//! Compile the SDK protocol references and private Foundation cookie bridge.
//! Request and lifecycle ownership remain in the Rust platform layer.
use std::{env, error::Error, path::PathBuf, process::Command};

fn checked(command: &mut Command) -> Result<(), Box<dyn Error>> {
    let status = command.status()?;
    if !status.success() {
        return Err(format!("Apple protocol bridge command failed: {command:?}").into());
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    const SOURCES: [&str; 5] = [
        "src/platform/http_protocols.m",
        "src/platform/http_cookies.m",
        "src/platform/media/protocols.m",
        "src/platform/file_protocols.m",
        "src/platform/semantics/native_elements.m",
    ];
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/platform/semantics/public_probe.m");
    for source in SOURCES {
        println!("cargo:rerun-if-changed={source}");
    }
    for name in ["DEVELOPER_DIR", "SDKROOT", "MACOSX_DEPLOYMENT_TARGET", "IPHONEOS_DEPLOYMENT_TARGET"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    if env::var("CARGO_CFG_TARGET_VENDOR").as_deref() != Ok("apple") {
        return Ok(());
    }
    let target = env::var("TARGET")?;
    let arch = env::var("CARGO_CFG_TARGET_ARCH")?;
    let arch = match arch.as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        other => return Err(format!("unsupported Apple protocol bridge architecture: {other}").into()),
    };
    let os = env::var("CARGO_CFG_TARGET_OS")?;
    let simulator = env::var("CARGO_CFG_TARGET_ABI").as_deref() == Ok("sim")
        || target.ends_with("-sim")
        || (os == "ios" && arch == "x86_64");
    let (sdk, platform, deployment) = match os.as_str() {
        "macos" => ("macosx", "macosx", "MACOSX_DEPLOYMENT_TARGET"),
        "ios" if simulator => ("iphonesimulator", "ios", "IPHONEOS_DEPLOYMENT_TARGET"),
        "ios" => ("iphoneos", "ios", "IPHONEOS_DEPLOYMENT_TARGET"),
        other => return Err(format!("unsupported Apple protocol bridge platform: {other}").into()),
    };
    // Use rustc's effective target minimum, including an explicit deployment
    // environment. Clang otherwise defaults to the installed SDK's version.
    let rustc = env::var_os("RUSTC").ok_or("Cargo did not provide its Rust compiler")?;
    let minimum = Command::new(rustc)
        .args(["--print", "deployment-target", "--target", &target])
        .env_remove("SDKROOT")
        .output()?;
    if !minimum.status.success() {
        return Err("Rust deployment target is unavailable".into());
    }
    let minimum = String::from_utf8(minimum.stdout)?;
    let (name, version) = minimum.trim().split_once('=').ok_or("invalid Rust deployment target")?;
    if name != deployment {
        return Err("Rust deployment target does not match the selected Apple platform".into());
    }
    if !version.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return Err("invalid deployment target".into());
    }
    let suffix = if simulator { "-simulator" } else { "" };
    let clang_target = format!("{arch}-apple-{platform}{version}{suffix}");
    let root =
        Command::new("xcrun").args(["--sdk", sdk, "--show-sdk-path"]).env_remove("SDKROOT").output()?;
    if !root.status.success() {
        return Err("installed target SDK is unavailable".into());
    }
    let sdk_root = String::from_utf8(root.stdout)?;
    let sdk_root = sdk_root.trim();
    // Rust drives the final link, so include the selected Clang runtime
    // used by Objective-C availability checks on this exact platform.
    let runtime = Command::new("xcrun")
        .args(["--sdk", sdk, "clang", "-target", &clang_target, "-print-libgcc-file-name"])
        .env_remove("SDKROOT")
        .output()?;
    if !runtime.status.success() {
        return Err("installed Clang runtime is unavailable".into());
    }
    let runtime = PathBuf::from(String::from_utf8(runtime.stdout)?.trim());
    if !runtime.is_file() {
        return Err("selected Clang runtime archive is unavailable".into());
    }
    let runtime_name = runtime
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("lib"))
        .and_then(|s| s.strip_suffix(".a"))
        .ok_or("unsupported Clang runtime archive name")?;
    println!(
        "cargo:rustc-link-search=native={}",
        runtime.parent().ok_or("missing Clang runtime directory")?.display()
    );
    // The installed runtime may be a universal archive. Keep it as a named
    // final-link dependency: Apple's linker selects the target architecture;
    // rustc must not try to bundle the fat archive into this crate's rlib.
    println!("cargo:rustc-link-lib=static:-bundle={runtime_name}");
    let out = PathBuf::from(env::var("OUT_DIR")?);
    let archive = out.join("libdesen_http_protocols.a");
    let mut sources = SOURCES.to_vec();
    if env::var_os("CARGO_FEATURE_NATIVE_TESTS").is_some() {
        sources.push("src/platform/semantics/public_probe.m");
    }
    let mut objects = Vec::new();
    for source in sources {
        let object = out
            .join(PathBuf::from(source).file_stem().ok_or("missing native source stem")?)
            .with_extension("o");
        let mut clang = Command::new("xcrun");
        clang
            .args([
                "--sdk",
                sdk,
                "clang",
                "-target",
                &clang_target,
                "-isysroot",
                sdk_root,
                "-fblocks",
                if source == "src/platform/semantics/public_probe.m"
                    || source == "src/platform/semantics/native_elements.m"
                {
                    "-fobjc-arc"
                } else {
                    "-fno-objc-arc"
                },
                "-c",
                source,
                "-o",
            ])
            .arg(&object)
            .env_remove("SDKROOT");
        checked(&mut clang)?;
        objects.push(object);
    }
    let mut ar = Command::new("xcrun");
    ar.args(["--sdk", sdk, "ar", "crs"]).arg(&archive).args(&objects).env_remove("SDKROOT");
    checked(&mut ar)?;
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=desen_http_protocols");
    // This shared SDK translation unit owns native semantic elements. Its
    // target UI framework is already the corresponding shell's platform.
    println!("cargo:rustc-link-lib=framework={}", if os == "macos" { "AppKit" } else { "UIKit" });
    Ok(())
}
