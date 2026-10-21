//! The iOS shell is linked for the oldest iOS it runs on: iOS 17, whose
//! trait registration it uses (desen-bundle's `IOS_MINIMUM` states the
//! same in the bundle). The setting lives here, so every build of the crate
//! links with it and a change to it relinks.

const IOS_MINIMUM: &str = "17.0";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios") {
        println!("cargo:rustc-env=IPHONEOS_DEPLOYMENT_TARGET={IOS_MINIMUM}");
    }
}
