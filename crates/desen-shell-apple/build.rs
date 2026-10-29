//! This owner compiles only the SDK Objective-C protocol reference bridge.
//! Runtime methods and behavior remain in the existing Rust platform layer.
use std::{env, error::Error, path::PathBuf, process::Command};

fn checked(command: &mut Command) -> Result<(), Box<dyn Error>> {
    let status = command.status()?;
    if !status.success() {
        return Err(format!("Apple protocol bridge command failed: {command:?}").into());
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    const SOURCE: &str = "src/platform/http_protocols.m";
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={SOURCE}");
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
    let out = PathBuf::from(env::var("OUT_DIR")?);
    let object = out.join("http_protocols.o");
    let archive = out.join("libdesen_http_protocols.a");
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
            "-fno-objc-arc",
            "-c",
            SOURCE,
            "-o",
        ])
        .arg(&object)
        .env_remove("SDKROOT");
    checked(&mut clang)?;
    let mut ar = Command::new("xcrun");
    ar.args(["--sdk", sdk, "ar", "crs"]).arg(&archive).arg(&object).env_remove("SDKROOT");
    checked(&mut ar)?;
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=desen_http_protocols");
    Ok(())
}
