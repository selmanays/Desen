//! A Desen package as a native app bundle: the shell's executable, the
//! package's archive as the bundled copy (`app.dsnpkg`, 09 §7.3), the
//! developer's bindings beside it and outside the design, and the
//! `Info.plist` the platform reads. Signing is the platform's `codesign`.
//! Or as an app package an installed runner opens as its own app, with
//! its own bindings and registry (`desen_shell_native::app_package`).
//!
//! ```text
//! macOS          <Name>.app/Contents/{Info.plist, MacOS/<exe>, Resources/{app.dsnpkg, bindings.json}}
//! iOS            <Name>.app/{Info.plist, <exe>, app.dsnpkg, bindings.json, embedded.mobileprovision}
//! macOS package  <Name>.desen/{app.dsnpkg, bindings.json, desen.json}
//! ```

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use desen_core::base::archive::{Archive, archive_folder};

pub mod preflight;

/// The platform a bundle runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Macos,
    /// A device: iPhone or iPad.
    Ios,
    IosSimulator,
}

impl Platform {
    pub fn parse(text: &str) -> Option<Platform> {
        match text {
            "macos" => Some(Platform::Macos),
            "ios" => Some(Platform::Ios),
            "ios-simulator" => Some(Platform::IosSimulator),
            _ => None,
        }
    }

    fn ios(self) -> bool {
        matches!(self, Platform::Ios | Platform::IosSimulator)
    }

    /// The oldest system its outputs declare (`MinimumOSVersion`,
    /// `LSMinimumSystemVersion`), which no shell slice may exceed.
    pub fn minimum(self) -> &'static str {
        if self.ios() { IOS_MINIMUM } else { MACOS_MINIMUM }
    }
}

/// The oldest systems the shells run on: the macOS shell's display link is
/// macOS 14's; the iOS shell follows traits with iOS 17's registration.
pub const MACOS_MINIMUM: &str = "14.0";
pub const IOS_MINIMUM: &str = "17.0";

/// What the bundle is called and identified by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The executable's file name in the bundle.
    pub executable: String,
}

impl Identity {
    /// An identity whose fields the bundle can carry: a reverse-DNS
    /// identifier, a name without path separators and a dotted version.
    pub fn checked(self) -> Result<Identity, String> {
        let id_ok = !self.id.is_empty()
            && self.id.split('.').count() >= 2
            && self
                .id
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
        if !id_ok {
            return Err(format!("{:?} is not a reverse-DNS bundle identifier", self.id));
        }
        if self.name.trim().is_empty() || self.name.contains(['/', '\0']) || self.name.starts_with('.') {
            return Err(format!("{:?} is not a bundle name", self.name));
        }
        let version_ok = !self.version.is_empty()
            && self.version.split('.').count() <= 3
            && self
                .version
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
        if !version_ok {
            return Err(format!("{:?} is not a bundle version (one to three numbers)", self.version));
        }
        if self.executable.is_empty() || self.executable.contains(['/', '\0']) {
            return Err(format!("{:?} is not an executable name", self.executable));
        }
        Ok(self)
    }
}

/// Where a bundle's files go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub info: PathBuf,
    pub executable_dir: PathBuf,
    pub resources: PathBuf,
}

pub fn layout(platform: Platform, app: &Path) -> Layout {
    if platform.ios() {
        Layout {
            info: app.join("Info.plist"),
            executable_dir: app.to_path_buf(),
            resources: app.to_path_buf(),
        }
    } else {
        let contents = app.join("Contents");
        Layout {
            info: contents.join("Info.plist"),
            executable_dir: contents.join("MacOS"),
            resources: contents.join("Resources"),
        }
    }
}

/// One value of a property list.
#[derive(Debug, Clone, PartialEq)]
pub enum Plist {
    String(String),
    Bool(bool),
    Integer(i64),
    Array(Vec<Plist>),
    Dict(Vec<(String, Plist)>),
}

fn text(value: &str) -> Plist {
    Plist::String(value.into())
}

fn escape(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn write_plist(out: &mut String, value: &Plist, depth: usize) {
    let pad = "\t".repeat(depth);
    match value {
        Plist::String(s) => {
            let _ = writeln!(out, "{pad}<string>{}</string>", escape(s));
        }
        Plist::Bool(b) => {
            let _ = writeln!(out, "{pad}<{}/>", if *b { "true" } else { "false" });
        }
        Plist::Integer(i) => {
            let _ = writeln!(out, "{pad}<integer>{i}</integer>");
        }
        Plist::Array(items) => {
            let _ = writeln!(out, "{pad}<array>");
            for item in items {
                write_plist(out, item, depth + 1);
            }
            let _ = writeln!(out, "{pad}</array>");
        }
        Plist::Dict(entries) => {
            let _ = writeln!(out, "{pad}<dict>");
            for (key, item) in entries {
                let _ = writeln!(out, "{pad}\t<key>{}</key>", escape(key));
                write_plist(out, item, depth + 1);
            }
            let _ = writeln!(out, "{pad}</dict>");
        }
    }
}

/// A property list document in Apple's XML form.
pub fn plist_document(root: &Plist) -> String {
    let mut out = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" ",
        "\"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
        "<plist version=\"1.0\">\n",
    ));
    write_plist(&mut out, root, 0);
    out.push_str("</plist>\n");
    out
}

/// The bundle's `Info.plist`. On iOS the scene's delegate is the iOS
/// shell's `DesenSceneDelegate`, and the launch screen is the system's
/// plain one, so the window has the whole screen. `local_network` lets
/// a development build reach plain-HTTP services on this machine (ATS
/// `NSAllowsLocalNetworking`); the shells allow plain HTTP only to
/// loopback anyway.
/// `registry`, when given, is the address the app asks for its release
/// (09 §7.4): deployment data, never in the design.
pub fn info(platform: Platform, identity: &Identity, local_network: bool, registry: Option<&str>) -> Plist {
    let mut entries = vec![
        ("CFBundleIdentifier".to_string(), text(&identity.id)),
        ("CFBundleName".to_string(), text(&identity.name)),
        ("CFBundleDisplayName".to_string(), text(&identity.name)),
        ("CFBundleExecutable".to_string(), text(&identity.executable)),
        ("CFBundlePackageType".to_string(), text("APPL")),
        ("CFBundleInfoDictionaryVersion".to_string(), text("6.0")),
        ("CFBundleVersion".to_string(), text(&identity.version)),
        ("CFBundleShortVersionString".to_string(), text(&identity.version)),
    ];
    if platform.ios() {
        let (supported, platform_name) = match platform {
            Platform::Ios => ("iPhoneOS", "iphoneos"),
            _ => ("iPhoneSimulator", "iphonesimulator"),
        };
        let orientations = |names: &[&str]| Plist::Array(names.iter().map(|n| text(n)).collect());
        entries.extend([
            ("CFBundleSupportedPlatforms".to_string(), Plist::Array(vec![text(supported)])),
            ("DTPlatformName".to_string(), text(platform_name)),
            ("LSRequiresIPhoneOS".to_string(), Plist::Bool(true)),
            ("MinimumOSVersion".to_string(), text(platform.minimum())),
            ("UIDeviceFamily".to_string(), Plist::Array(vec![Plist::Integer(1), Plist::Integer(2)])),
            ("UILaunchScreen".to_string(), Plist::Dict(Vec::new())),
            (
                "UIApplicationSceneManifest".to_string(),
                Plist::Dict(vec![
                    ("UIApplicationSupportsMultipleScenes".to_string(), Plist::Bool(false)),
                    (
                        "UISceneConfigurations".to_string(),
                        Plist::Dict(vec![(
                            "UIWindowSceneSessionRoleApplication".to_string(),
                            Plist::Array(vec![Plist::Dict(vec![
                                ("UISceneConfigurationName".to_string(), text("Default")),
                                ("UISceneDelegateClassName".to_string(), text("DesenSceneDelegate")),
                            ])]),
                        )]),
                    ),
                ]),
            ),
            (
                "UISupportedInterfaceOrientations".to_string(),
                orientations(&[
                    "UIInterfaceOrientationPortrait",
                    "UIInterfaceOrientationLandscapeLeft",
                    "UIInterfaceOrientationLandscapeRight",
                ]),
            ),
            (
                "UISupportedInterfaceOrientations~ipad".to_string(),
                orientations(&[
                    "UIInterfaceOrientationPortrait",
                    "UIInterfaceOrientationPortraitUpsideDown",
                    "UIInterfaceOrientationLandscapeLeft",
                    "UIInterfaceOrientationLandscapeRight",
                ]),
            ),
        ]);
    } else {
        entries.extend([
            ("LSMinimumSystemVersion".to_string(), text(platform.minimum())),
            ("NSHighResolutionCapable".to_string(), Plist::Bool(true)),
        ]);
    }
    if let Some(registry) = registry {
        entries.push(("DesenRegistry".to_string(), text(registry)));
    }
    if local_network {
        entries.push((
            "NSAppTransportSecurity".to_string(),
            Plist::Dict(vec![("NSAllowsLocalNetworking".to_string(), Plist::Bool(true))]),
        ));
    }
    Plist::Dict(entries)
}

/// Where the design comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A package folder, archived now as the engine reads it (09 §7.1).
    Package(PathBuf),
    /// A `.dsnpkg` archive, such as a registry release.
    Archive(PathBuf),
}

impl Source {
    /// The archive's bytes, checked to be one.
    pub fn archive(&self) -> Result<Vec<u8>, String> {
        let bytes = match self {
            Source::Package(dir) => archive_folder(dir)
                .map_err(|e| format!("cannot archive {}: {e:?}", dir.display()))?
                .to_bytes(),
            Source::Archive(file) => {
                fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?
            }
        };
        Archive::read(&bytes).map_err(|e| format!("not a package archive: {e:?}"))?;
        Ok(bytes)
    }
}

/// Everything a bundle is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub platform: Platform,
    pub identity: Identity,
    pub shell: PathBuf,
    pub source: Source,
    pub bindings: Option<PathBuf>,
    pub local_network: bool,
    /// The registry the app asks for its release; it needs the bindings.
    pub registry: Option<String>,
    pub out: PathBuf,
}

/// Makes the bundle at `request.out`, unsigned: assembled in this run's
/// own scratch folder, then put in place as [`place`] does.
pub fn assemble(request: &Request) -> Result<(), String> {
    assemble_signed(request, None)
}

/// Makes the bundle at `request.out`: assembled in this run's own scratch
/// folder beside it, signed and verified there when `signing` is given,
/// and only then put in place, so a failed run leaves the previous bundle
/// (or nothing) where it was.
pub fn assemble_signed(request: &Request, signing: Option<&Signing>) -> Result<(), String> {
    let identity = request.identity.clone().checked()?;
    if request.out.extension().is_none_or(|e| e != "app") {
        return Err(format!("{} must end in .app", request.out.display()));
    }
    if request.registry.is_some() && request.bindings.is_none() {
        return Err("--registry needs --bindings: the release is looked up for the build's bindings".into());
    }
    let archive = request.source.archive()?;
    let bindings = match &request.bindings {
        Some(path) => Some(fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?),
        None => None,
    };
    let shell =
        fs::read(&request.shell).map_err(|e| format!("cannot read {}: {e}", request.shell.display()))?;
    preflight::check_package(&archive, bindings.as_deref())?;
    preflight::check_executable(request.platform, &shell)?;
    let scratch = Scratch::named(&request.out, "staging")?;
    let staged = scratch.path().join(request.out.file_name().unwrap_or_default());
    let parts = layout(request.platform, &staged);
    let fail = |e: std::io::Error| format!("cannot write {}: {e}", staged.display());
    for dir in [&parts.executable_dir, &parts.resources] {
        fs::create_dir_all(dir).map_err(fail)?;
    }
    let registry = request.registry.as_deref();
    fs::write(
        &parts.info,
        plist_document(&info(request.platform, &identity, request.local_network, registry)),
    )
    .map_err(fail)?;
    let executable = parts.executable_dir.join(&identity.executable);
    fs::write(&executable, shell).map_err(fail)?;
    set_executable(&executable).map_err(fail)?;
    fs::write(parts.resources.join("app.dsnpkg"), archive).map_err(fail)?;
    fs::write(parts.resources.join("THIRD-PARTY-NOTICES.txt"), desen_core::text::bundled::FONT_NOTICES)
        .map_err(fail)?;
    if let Some(bindings) = bindings {
        fs::write(parts.resources.join("bindings.json"), bindings).map_err(fail)?;
    }
    if let Some(signing) = signing {
        let work = scratch.path().join("signing");
        fs::create_dir(&work).map_err(|e| format!("cannot create {}: {e}", work.display()))?;
        sign(request.platform, &staged, signing, &identity.id, &work)?;
        run(Command::new("codesign").args(["--verify", "--strict", "--deep"]).arg(&staged))
            .map_err(|e| format!("the signed bundle does not verify: {e}"))?;
    }
    place(&staged, &request.out, scratch, is_bundle, rename)
}

/// What an app package is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageRequest {
    pub source: Source,
    pub bindings: Option<PathBuf>,
    /// The registry the package asks for its release; it needs the bindings.
    pub registry: Option<String>,
    pub out: PathBuf,
}

/// Makes the app package at `request.out` (`<Name>.desen`): assembled and
/// opened as a runner opens it in this run's own scratch folder, then put
/// in place as [`place`] does.
pub fn assemble_package(request: &PackageRequest) -> Result<(), String> {
    assemble_package_with(request, rename)
}

fn assemble_package_with(
    request: &PackageRequest,
    rename: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    use desen_shell_native::app_package::{ARCHIVE, AppPackage, BINDINGS, CONFIG, config};
    if request.out.extension().is_none_or(|e| e != "desen") {
        return Err(format!("{} must end in .desen", request.out.display()));
    }
    if request.registry.is_some() && request.bindings.is_none() {
        return Err("--registry needs --bindings: the release is looked up for the build's bindings".into());
    }
    let archive = request.source.archive()?;
    // The package's deployment data names the app its archive is.
    let identity =
        desen_shell::update::package_of(&archive).ok_or("the archive's manifest names no package")?;
    let bindings = match &request.bindings {
        Some(path) => Some(fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?),
        None => None,
    };
    preflight::check_package(&archive, bindings.as_deref())?;
    let scratch = Scratch::named(&request.out, "staging")?;
    let staged = scratch.path().join(request.out.file_name().unwrap_or_default());
    let fail = |e: std::io::Error| format!("cannot write {}: {e}", staged.display());
    fs::create_dir(&staged).map_err(fail)?;
    fs::write(staged.join(ARCHIVE), archive).map_err(fail)?;
    if let Some(bindings) = bindings {
        fs::write(staged.join(BINDINGS), bindings).map_err(fail)?;
    }
    fs::write(staged.join(CONFIG), config(&identity, request.registry.as_deref())).map_err(fail)?;
    // What a runner would refuse (bindings for another package) is never put in place.
    AppPackage::open(&staged).map_err(|problem| problem.0)?;
    place(&staged, &request.out, scratch, is_package, rename)
}

fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::rename(from, to)
}

/// Whether `path` is a bundle this tool made: an app's folder.
fn is_bundle(path: &Path) -> bool {
    path.join("Info.plist").is_file() || path.join("Contents").join("Info.plist").is_file()
}

/// Whether `path` is an app package this tool made.
fn is_package(path: &Path) -> bool {
    path.join(desen_shell_native::app_package::CONFIG).is_file()
}

/// Puts the staged output at `out`. An earlier output there, which must be
/// a real folder of the same kind, moves into this run's scratch first
/// and goes with it; if the new one cannot be put in place, it moves back.
/// Nothing else beside `out` is touched. When even that fails, the scratch
/// is kept and the error says where the earlier output is.
fn place(
    staged: &Path,
    out: &Path,
    scratch: Scratch,
    ours: fn(&Path) -> bool,
    rename: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    let earlier = match fs::symlink_metadata(out) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("cannot read {}: {e}", out.display())),
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() && ours(out) => {
            let aside = scratch.path().join("earlier");
            rename(out, &aside).map_err(|e| format!("cannot move {} aside: {e}", out.display()))?;
            Some(aside)
        }
        Ok(_) => return Err(format!("{} is in the way and is not an output of this tool", out.display())),
    };
    match (rename(staged, out), earlier) {
        (Ok(()), _) => Ok(()),
        (Err(e), None) => Err(format!("cannot put {} in place: {e}", out.display())),
        (Err(e), Some(aside)) => match rename(&aside, out) {
            Ok(()) => Err(format!("cannot put {} in place: {e}; the earlier one is back", out.display())),
            Err(back) => {
                let kept = scratch.keep();
                Err(format!(
                    "cannot put {} in place: {e}; the earlier one could not move back ({back}) and is at {}",
                    out.display(),
                    kept.join("earlier").display()
                ))
            }
        },
    }
}

fn sibling(app: &Path, suffix: &str) -> PathBuf {
    let mut name = app.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".{suffix}"));
    app.with_file_name(name)
}

#[cfg(unix)]
fn set_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// A folder of this run's own beside an output: made new (never one that
/// was there), and removed with all it holds when dropped, unless kept.
#[derive(Debug)]
pub struct Scratch {
    path: PathBuf,
    kept: bool,
}

impl Scratch {
    /// The scratch a signing run uses beside the bundle `app`.
    pub fn beside(app: &Path) -> Result<Scratch, String> {
        Scratch::named(app, "signing")
    }

    /// A new folder `<out>.<purpose>-<pid>-<n>` beside `out`.
    pub fn named(out: &Path, purpose: &str) -> Result<Scratch, String> {
        for attempt in 0u32..100 {
            let path = sibling(out, &format!("{purpose}-{}-{attempt}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Scratch { path, kept: false }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("cannot create {}: {e}", path.display())),
            }
        }
        Err(format!("no free scratch folder beside {}", out.display()))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Leaves the folder where it is and returns it.
    fn keep(mut self) -> PathBuf {
        self.kept = true;
        self.path.clone()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.kept {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// How a bundle is signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signing {
    /// Ad hoc: the simulator and this Mac run it.
    AdHoc,
    /// A signing identity from the keychain, for a device with its
    /// provisioning profile, whose entitlements the signature carries,
    /// and the device it is installed on when named.
    Identity { identity: String, profile: Option<PathBuf>, device: Option<String> },
}

/// What a provisioning profile allows, as `security cms -D` decodes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub application_identifier: String,
    pub expires: String,
    pub devices: Vec<String>,
    /// The profile's `Entitlements` dictionary as JSON.
    pub entitlements: String,
}

/// Whether `profile` allows the bundle `id`: its application identifier
/// is `<team>.<id>` or a wildcard that covers it.
pub fn profile_allows(application_identifier: &str, id: &str) -> bool {
    let Some((_, pattern)) = application_identifier.split_once('.') else { return false };
    match pattern.strip_suffix('*') {
        Some(prefix) => id.starts_with(prefix),
        None => pattern == id,
    }
}

fn run(command: &mut Command) -> Result<Vec<u8>, String> {
    let output = command.output().map_err(|e| format!("cannot run {command:?}: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "{command:?} failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}

fn plutil_extract(plist: &Path, key: &str, format: &str) -> Result<String, String> {
    let out = run(Command::new("plutil").args(["-extract", key, format, "-o", "-"]).arg(plist))?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Reads a provisioning profile with the system's tools.
pub fn read_profile(path: &Path, scratch: &Path) -> Result<Profile, String> {
    let decoded = run(Command::new("security").args(["cms", "-D", "-i"]).arg(path))?;
    let plist = scratch.join("profile.plist");
    fs::write(&plist, decoded).map_err(|e| format!("cannot write {}: {e}", plist.display()))?;
    let devices = plutil_extract(&plist, "ProvisionedDevices", "json").unwrap_or_else(|_| "[]".into());
    Ok(Profile {
        application_identifier: plutil_extract(&plist, "Entitlements.application-identifier", "raw")?,
        expires: plutil_extract(&plist, "ExpirationDate", "raw")?,
        devices: devices
            .trim_matches(['[', ']'])
            .split(',')
            .map(|d| d.trim().trim_matches('"').to_string())
            .filter(|d| !d.is_empty())
            .collect(),
        entitlements: plutil_extract(&plist, "Entitlements", "json")?,
    })
}

/// Signs the bundle with `codesign`. A device bundle embeds its profile
/// and carries the profile's entitlements.
pub fn sign(
    platform: Platform,
    app: &Path,
    signing: &Signing,
    id: &str,
    scratch: &Path,
) -> Result<(), String> {
    // What a signature cannot be is refused before anything is written.
    match signing {
        Signing::AdHoc if platform == Platform::Ios => {
            return Err("a device bundle is signed with an identity and its profile, not ad hoc".into());
        }
        Signing::Identity { identity, profile, device } => {
            if identity == "-" && (profile.is_some() || device.is_some()) {
                return Err("ad hoc signing takes no profile or device".into());
            }
            if device.is_some() && (platform != Platform::Ios || profile.is_none()) {
                return Err("a device is named for a device bundle with its profile".into());
            }
        }
        Signing::AdHoc => {}
    }
    let mut command = Command::new("codesign");
    command.args(["--force", "--timestamp=none", "--generate-entitlement-der"]);
    match signing {
        Signing::AdHoc => {
            command.args(["--sign", "-"]);
        }
        Signing::Identity { identity, profile, device } => {
            if let Some(profile) = profile {
                if platform != Platform::Ios {
                    return Err(
                        "a provisioning profile is for a device bundle, not the simulator or a Mac".into()
                    );
                }
                let read = read_profile(profile, scratch)?;
                if !profile_allows(&read.application_identifier, id) {
                    return Err(format!("the profile is for {}, not {id}", read.application_identifier));
                }
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| format!("the clock reads before 1970: {e}"))?
                    .as_secs();
                preflight::check_current(&read.expires, now)?;
                if let Some(device) = device
                    && !read.devices.iter().any(|known| known.eq_ignore_ascii_case(device))
                {
                    return Err(format!("the profile does not list the device {device}"));
                }
                fs::copy(profile, app.join("embedded.mobileprovision"))
                    .map_err(|e| format!("cannot embed the profile: {e}"))?;
                let entitlements = scratch.join("entitlements.plist");
                let profiled = desen_core::base::json::parse(&read.entitlements)
                    .map_err(|e| format!("the profile's entitlements do not read: {e}"))?;
                let narrowed = preflight::narrow_entitlements(&profiled, id)?;
                fs::write(&entitlements, plist_document(&narrowed))
                    .map_err(|e| format!("cannot write {}: {e}", entitlements.display()))?;
                command.arg("--entitlements").arg(&entitlements);
            } else if platform == Platform::Ios {
                return Err("a device bundle needs its provisioning profile".into());
            }
            command.args(["--sign", identity]);
        }
    }
    command.arg(app);
    run(&mut command).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> Identity {
        Identity {
            id: "run.desen.fixture".into(),
            name: "Desen Fixture".into(),
            version: "1.0.0".into(),
            executable: "desen-shell-ios".into(),
        }
    }

    #[test]
    fn an_ios_bundle_names_the_shell_scene_and_the_whole_screen() {
        let doc = plist_document(&info(Platform::IosSimulator, &identity(), false, None));
        for needle in [
            "<key>CFBundleIdentifier</key>\n\t<string>run.desen.fixture</string>",
            "<key>CFBundleExecutable</key>\n\t<string>desen-shell-ios</string>",
            "<string>DesenSceneDelegate</string>",
            "<key>UILaunchScreen</key>",
            "<string>iPhoneSimulator</string>",
            "<key>MinimumOSVersion</key>\n\t<string>17.0</string>",
        ] {
            assert!(doc.contains(needle), "missing {needle:?} in\n{doc}");
        }
        assert!(!doc.contains("NSAppTransportSecurity"), "no ATS exception unless asked");
        assert!(
            plist_document(&info(Platform::Ios, &identity(), false, None))
                .contains("<string>iPhoneOS</string>")
        );
        let dev =
            plist_document(&info(Platform::IosSimulator, &identity(), true, Some("https://desen.run/")));
        assert!(dev.contains("<key>NSAllowsLocalNetworking</key>\n\t\t<true/>"), "{dev}");
        assert!(dev.contains("<key>DesenRegistry</key>\n\t<string>https://desen.run/</string>"), "{dev}");
        assert!(!doc.contains("DesenRegistry"), "no registry unless given");
    }

    #[test]
    fn a_macos_bundle_has_its_contents_folder() {
        let doc = plist_document(&info(Platform::Macos, &identity(), false, None));
        assert!(doc.contains("<key>LSMinimumSystemVersion</key>\n\t<string>14.0</string>"));
        assert!(!doc.contains("UIApplicationSceneManifest"));
        let parts = layout(Platform::Macos, Path::new("/x/A.app"));
        assert_eq!(parts.executable_dir, Path::new("/x/A.app/Contents/MacOS"));
        assert_eq!(parts.resources, Path::new("/x/A.app/Contents/Resources"));
        let ios = layout(Platform::Ios, Path::new("/x/A.app"));
        assert_eq!(
            (ios.info, ios.resources),
            (PathBuf::from("/x/A.app/Info.plist"), PathBuf::from("/x/A.app"))
        );
    }

    #[test]
    fn text_is_escaped() {
        let doc = plist_document(&text("a & <b>"));
        assert!(doc.contains("<string>a &amp; &lt;b&gt;</string>"));
    }

    #[test]
    fn identities_are_checked() {
        assert!(identity().checked().is_ok());
        for bad in [
            Identity { id: "fixture".into(), ..identity() },
            Identity { id: "run..fixture".into(), ..identity() },
            Identity { id: "run.desen/x".into(), ..identity() },
            Identity { name: "a/b".into(), ..identity() },
            Identity { version: "1.x".into(), ..identity() },
            Identity { version: "1.2.3.4".into(), ..identity() },
            Identity { executable: "../x".into(), ..identity() },
        ] {
            assert!(bad.checked().is_err());
        }
    }

    #[test]
    fn a_device_bundle_is_never_signed_ad_hoc_or_with_a_stray_device() {
        let root = std::env::temp_dir().join(format!("desen-bundle-signing-test-{}", std::process::id()));
        let app = root.join("A.app");
        let profile = Some(root.join("missing.mobileprovision"));
        let device = Some("00000000-0000000000000000".to_string());
        let named = |identity: &str, profile: Option<PathBuf>, device: Option<String>| Signing::Identity {
            identity: identity.into(),
            profile,
            device,
        };
        let cases = [
            (Platform::Ios, Signing::AdHoc, "not ad hoc"),
            (Platform::Ios, named("-", profile.clone(), None), "ad hoc signing takes no profile"),
            (Platform::Ios, named("-", None, device.clone()), "ad hoc signing takes no profile"),
            (Platform::Macos, named("Developer ID", None, device.clone()), "a device is named"),
            (Platform::IosSimulator, named("Apple Development", None, device.clone()), "a device is named"),
            (Platform::Ios, named("Apple Development", None, device), "a device is named"),
        ];
        for (platform, signing, why) in cases {
            let refused = sign(platform, &app, &signing, "run.desen.notes", &root).unwrap_err();
            assert!(refused.contains(why), "{platform:?} {signing:?}: {refused}");
        }
        assert!(!root.exists(), "nothing was written");
    }

    #[test]
    fn a_profile_signs_a_device_bundle_only() {
        let root = std::env::temp_dir().join(format!("desen-bundle-profile-test-{}", std::process::id()));
        let signing = Signing::Identity {
            identity: "Apple Development".into(),
            profile: Some(root.join("missing.mobileprovision")),
            device: None,
        };
        for platform in [Platform::IosSimulator, Platform::Macos] {
            let refused =
                sign(platform, &root.join("A.app"), &signing, "run.desen.notes", &root).unwrap_err();
            assert!(refused.contains("is for a device bundle"), "{platform:?}: {refused}");
        }
    }

    #[test]
    fn a_profile_allows_its_own_identifier_or_a_wildcard() {
        assert!(profile_allows("TEAM.run.desen.app", "run.desen.app"));
        assert!(!profile_allows("TEAM.run.desen.app", "run.desen.other"));
        assert!(profile_allows("TEAM.run.desen.*", "run.desen.other"));
        assert!(profile_allows("TEAM.*", "run.desen.other"));
        assert!(!profile_allows("TEAM.com.selmanay.lutup", "run.desen.app"));
    }

    #[test]
    fn scratch_is_its_own_and_leaves_what_was_there() {
        let root = std::env::temp_dir().join(format!("desen-bundle-scratch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let app = root.join("A.app");
        // What an earlier tool or the user left beside the bundle.
        let sentinel = sibling(&app, &format!("signing-{}-0", std::process::id()));
        fs::create_dir_all(&sentinel).unwrap();
        fs::write(sentinel.join("keep"), b"mine").unwrap();
        let link = root.join("A.app.signing");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&sentinel, &link).unwrap();
        let scratch = Scratch::beside(&app).unwrap();
        assert_ne!(scratch.path(), sentinel.as_path());
        fs::write(scratch.path().join("profile.plist"), b"x").unwrap();
        let made = scratch.path().to_path_buf();
        drop(scratch);
        assert!(!made.exists(), "the run's own folder goes");
        assert_eq!(fs::read(sentinel.join("keep")).unwrap(), b"mine", "what was there stays");
        #[cfg(unix)]
        assert!(fs::symlink_metadata(&link).is_ok(), "a link there stays");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn placing_an_output_touches_nothing_it_did_not_make_and_rolls_back() {
        let root = std::env::temp_dir().join(format!("desen-bundle-place-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let package = root.join("notes");
        fs::create_dir_all(package.join("pages")).unwrap();
        fs::write(
            package.join("package.dsn"),
            "desen 1\n\npackage acme/notes\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
        )
        .unwrap();
        fs::write(
            package.join("pages/home.dsn"),
            "page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n",
        )
        .unwrap();
        let out = root.join("Notes.desen");
        let request = PackageRequest {
            source: Source::Package(package.clone()),
            bindings: None,
            registry: None,
            out: out.clone(),
        };
        // Folders and a link beside the output with the names earlier runs used, which this run did not make.
        for name in ["Notes.desen.partial", "Notes.desen.old"] {
            fs::create_dir_all(root.join(name)).unwrap();
            fs::write(root.join(name).join("desen.json"), b"theirs").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("notes"), root.join("Notes.desen.staging")).unwrap();
        assemble_package(&request).unwrap();
        let first = fs::read(out.join("desen.json")).unwrap();
        assemble_package(&request).unwrap();
        for name in ["Notes.desen.partial", "Notes.desen.old"] {
            assert_eq!(fs::read(root.join(name).join("desen.json")).unwrap(), b"theirs", "{name} stays");
        }
        #[cfg(unix)]
        assert!(fs::symlink_metadata(root.join("Notes.desen.staging")).unwrap().file_type().is_symlink());
        let leftovers = fs::read_dir(&root)
            .unwrap()
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.contains("staging-"))
            .collect::<Vec<_>>();
        assert!(leftovers.is_empty(), "the run's own folders go: {leftovers:?}");

        // A failure to put the new package in place brings the earlier one back.
        let calls = std::cell::Cell::new(0);
        let failing = |from: &Path, to: &Path| {
            calls.set(calls.get() + 1);
            if calls.get() == 2 { Err(std::io::Error::other("injected")) } else { fs::rename(from, to) }
        };
        let error = assemble_package_with(&request, failing).unwrap_err();
        assert!(error.contains("the earlier one is back"), "{error}");
        assert_eq!(fs::read(out.join("desen.json")).unwrap(), first);
        assert!(fs::read(out.join("app.dsnpkg")).is_ok());
        // When it cannot move back either, it stays in the run's kept folder, which the error names.
        let calls = std::cell::Cell::new(0);
        let stuck = |from: &Path, to: &Path| {
            calls.set(calls.get() + 1);
            if calls.get() >= 2 { Err(std::io::Error::other("injected")) } else { fs::rename(from, to) }
        };
        let error = assemble_package_with(&request, stuck).unwrap_err();
        let kept = error.rsplit(" and is at ").next().map(PathBuf::from).unwrap();
        assert!(error.contains("could not move back"), "{error}");
        assert_eq!(fs::read(kept.join("desen.json")).unwrap(), first, "{error}");
        assert!(!out.exists());
        fs::rename(&kept, &out).unwrap();
        fs::remove_dir_all(kept.parent().unwrap()).unwrap();

        // A design that does not check, or bindings it does not deploy with, never becomes a package.
        let broken = root.join("broken");
        fs::create_dir_all(broken.join("pages")).unwrap();
        fs::write(broken.join("package.dsn"), fs::read(package.join("package.dsn")).unwrap()).unwrap();
        fs::write(broken.join("pages/home.dsn"), "page home\n\nthing home\n  geometry.size: $missing\n")
            .unwrap();
        let refused = PackageRequest { source: Source::Package(broken), ..request.clone() };
        assert!(assemble_package(&refused).unwrap_err().contains("check errors"));
        assert_eq!(fs::read(out.join("desen.json")).unwrap(), first, "the earlier package stays");

        // Something else at the output path is not replaced.
        let other = root.join("Other.desen");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("keep"), b"mine").unwrap();
        let refused =
            assemble_package(&PackageRequest { out: other.clone(), ..request.clone() }).unwrap_err();
        assert!(refused.contains("is in the way"), "{refused}");
        assert_eq!(fs::read(other.join("keep")).unwrap(), b"mine");
        #[cfg(unix)]
        {
            let link = root.join("Link.desen");
            std::os::unix::fs::symlink(&out, &link).unwrap();
            assert!(assemble_package(&PackageRequest { out: link.clone(), ..request.clone() }).is_err());
            assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_app_package_carries_its_archive_bindings_and_registry_and_opens_as_its_own_app() {
        let root = std::env::temp_dir().join(format!("desen-bundle-package-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let package = root.join("notes");
        fs::create_dir_all(package.join("pages")).unwrap();
        fs::write(
            package.join("package.dsn"),
            "desen 1\n\npackage acme/notes\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
        )
        .unwrap();
        fs::write(
            package.join("pages/home.dsn"),
            "page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n",
        )
        .unwrap();
        fs::write(root.join("bindings.json"), br#"{"desen":1,"package":"acme/notes"}"#).unwrap();
        let request = PackageRequest {
            source: Source::Package(package.clone()),
            bindings: Some(root.join("bindings.json")),
            registry: Some("https://registry.example/".into()),
            out: root.join("Notes.desen"),
        };
        assemble_package(&request).unwrap();
        let opened = desen_shell_native::app_package::AppPackage::open(&root.join("Notes.desen")).unwrap();
        assert_eq!(opened.identity, "acme/notes");
        assert_eq!(opened.registry.as_deref(), Some("https://registry.example/"));
        assert_eq!(fs::read(&opened.archive).unwrap(), archive_folder(&package).unwrap().to_bytes());
        // A registry without bindings, another extension or no package is refused, and the package stays.
        let config = fs::read_to_string(root.join("Notes.desen/desen.json")).unwrap();
        assert!(config.contains(r#""package":"acme/notes""#), "the archive's own identity: {config}");
        fs::write(root.join("other.json"), br#"{"desen":1,"package":"acme/other"}"#).unwrap();
        for refused in [
            PackageRequest { bindings: None, ..request.clone() },
            PackageRequest { out: root.join("Notes.app"), ..request.clone() },
            PackageRequest { source: Source::Archive(root.join("bindings.json")), ..request.clone() },
            PackageRequest { bindings: Some(root.join("other.json")), ..request.clone() },
        ] {
            assert!(assemble_package(&refused).is_err(), "{refused:?}");
        }
        assert!(desen_shell_native::app_package::AppPackage::open(&root.join("Notes.desen")).is_ok());
        assert!(!root.join("Notes.app").exists() && !root.join("Notes.desen.partial").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn assembling_puts_the_archive_bindings_and_shell_in_place_and_replaces_whole() {
        let root = std::env::temp_dir().join(format!("desen-bundle-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let package = root.join("p.desen");
        fs::create_dir_all(package.join("pages")).unwrap();
        fs::write(
            package.join("package.dsn"),
            "desen 1\n\npackage acme/notes\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n",
        )
        .unwrap();
        fs::write(
            package.join("pages/home.dsn"),
            "page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n",
        )
        .unwrap();
        let shell = crate::preflight::tests::macho(0x0100_000c, 7);
        fs::write(root.join("shell"), &shell).unwrap();
        fs::write(root.join("bindings.json"), br#"{"desen":1,"package":"acme/notes"}"#).unwrap();
        let request = Request {
            platform: Platform::IosSimulator,
            identity: identity(),
            shell: root.join("shell"),
            source: Source::Package(package.clone()),
            bindings: Some(root.join("bindings.json")),
            local_network: false,
            registry: None,
            out: root.join("Fixture.app"),
        };
        assemble(&request).unwrap();
        let app = root.join("Fixture.app");
        let archive = archive_folder(&package).unwrap().to_bytes();
        assert_eq!(fs::read(app.join("app.dsnpkg")).unwrap(), archive);
        assert_eq!(fs::read(app.join("bindings.json")).unwrap(), br#"{"desen":1,"package":"acme/notes"}"#);
        assert_eq!(fs::read(app.join("desen-shell-ios")).unwrap(), shell);
        assert_eq!(
            fs::read(app.join("THIRD-PARTY-NOTICES.txt")).unwrap(),
            include_bytes!("../../../../crates/desen-core/fonts/THIRD-PARTY-NOTICES.txt")
        );
        // A shell for another platform, one needing a newer system than the bundle declares, or no
        // executable at all, is refused before anything changes.
        for wrong in [
            crate::preflight::tests::macho(0x0100_000c, 2),
            crate::preflight::tests::macho_for(0x0100_000c, 7, 0x0012_0000),
            b"\x7fELF-not-really".to_vec(),
        ] {
            fs::write(root.join("wrong-shell"), &wrong).unwrap();
            let refused = Request { shell: root.join("wrong-shell"), ..request.clone() };
            assert!(assemble(&refused).unwrap_err().contains("not an executable"));
            assert_eq!(fs::read(app.join("desen-shell-ios")).unwrap(), shell);
        }
        assert!(fs::read_to_string(app.join("Info.plist")).unwrap().contains("run.desen.fixture"));
        // A registry without bindings is refused before anything changes.
        let unbound =
            Request { bindings: None, registry: Some("https://desen.run/".into()), ..request.clone() };
        assert!(assemble(&unbound).is_err());
        assert!(app.join("bindings.json").exists());
        // A second run without bindings replaces the whole bundle.
        assemble(&Request { bindings: None, ..request.clone() }).unwrap();
        assert!(!app.join("bindings.json").exists());
        assert!(!root.join("Fixture.app.old").exists() && !root.join("Fixture.app.partial").exists());
        // A source that is no package leaves the bundle as it was.
        let broken = Request { source: Source::Archive(root.join("bindings.json")), ..request.clone() };
        assert!(assemble(&broken).is_err());
        assert!(app.join("app.dsnpkg").exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
