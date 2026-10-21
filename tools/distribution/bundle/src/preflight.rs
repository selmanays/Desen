//! What an output is checked for before it is made: the design is a
//! package the engine loads and the given bindings deploy (09 §7.3,
//! §10.3); the shell is an executable for the platform and architecture
//! the output runs on, needing no newer system than the output declares; a
//! device profile is current, for a device and the named one; and the
//! signature carries entitlements for this bundle only.

use desen_core::check::check_files;
use desen_core::diag::Diagnostic;
use desen_core::engine::load::load_document;
use desen_frame::Load;

use desen_core::base::json::Json;

use crate::{Platform, Plist};

/// The archive loads as a package without check errors and, with the
/// build's bindings, passes the deploy check.
pub fn check_package(archive: &[u8], bindings: Option<&[u8]>) -> Result<(), String> {
    let document = load_document(&Load { archive: archive.to_vec(), hash: None, bindings: None })
        .map_err(|e| format!("the archive does not load ({:?}): {}", e.reason, first(&e.diagnostics)))?;
    let entries = desen_core::base::archive::Archive::read(archive)
        .map_err(|e| format!("not a package archive: {e:?}"))?
        .into_entries()
        .into_iter()
        .map(|entry| (entry.path, entry.bytes))
        .collect::<Vec<_>>();
    let (_, diagnostics) = check_files(&entries);
    if diagnostics.iter().any(Diagnostic::is_error) {
        return Err(format!("the package has check errors: {}", first(&diagnostics)));
    }
    if let Some(bindings) = bindings {
        let deploy = desen_core::binding::deploy_check(bindings, &document.package);
        if deploy.iter().any(Diagnostic::is_error) {
            return Err(format!("the bindings do not deploy this package: {}", first(&deploy)));
        }
    }
    Ok(())
}

fn first(diagnostics: &[Diagnostic]) -> String {
    diagnostics
        .iter()
        .find(|d| d.is_error())
        .map_or_else(String::new, |d| format!("{} {}", d.code, d.message))
}

const MH_MAGIC_64: u32 = 0xfeed_facf;
const FAT_MAGIC: u32 = 0xcafe_babe;
const MH_EXECUTE: u32 = 2;
const CPU_ARM64: u32 = 0x0100_000c;
const CPU_X86_64: u32 = 0x0100_0007;
const LC_BUILD_VERSION: u32 = 0x32;
const PLATFORM_MACOS: u32 = 1;
const PLATFORM_IOS: u32 = 2;
const PLATFORM_IOS_SIMULATOR: u32 = 7;

fn le(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn be(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// A system version as a build version encodes it, `xxxx.yy.zz` in
/// nibbles, from `major.minor[.patch]`.
fn version(text: &str) -> Option<u32> {
    let mut parts = text.split('.').map(|part| part.parse::<u32>().ok());
    let (major, minor, patch) = (parts.next()??, parts.next()??, parts.next().unwrap_or(Some(0))?);
    (parts.next().is_none() && major <= 0xffff && minor <= 0xff && patch <= 0xff)
        .then_some((major << 16) | (minor << 8) | patch)
}

fn shown(encoded: u32) -> String {
    let (major, minor) = (encoded >> 16, (encoded >> 8) & 0xff);
    match encoded & 0xff {
        0 => format!("{major}.{minor}"),
        patch => format!("{major}.{minor}.{patch}"),
    }
}

/// What a thin executable's build version says: the platform it is for
/// and the oldest system version it runs on.
struct BuildVersion {
    cpu: u32,
    platform: u32,
    minimum: u32,
}

/// One 64-bit Mach-O executable, checked whole before anything is read
/// from it: its load commands lie within `sizeofcmds` after the header,
/// each at least 8 bytes and 8-byte aligned, adding up to it, and its build
/// version holds its tools. Returns its CPU and what its (one) build
/// version names.
fn thin(bytes: &[u8]) -> Result<BuildVersion, String> {
    if le(bytes, 0) != Some(MH_MAGIC_64) {
        return Err("not a 64-bit Mach-O executable".into());
    }
    let header = |at| le(bytes, at).ok_or_else(|| "a truncated Mach-O header".to_string());
    let cpu = header(4)?;
    if header(12)? != MH_EXECUTE {
        return Err("a Mach-O file that is not an executable".into());
    }
    let (count, size) = (header(16)? as usize, header(20)? as usize);
    let end = 32usize
        .checked_add(size)
        .filter(|end| *end <= bytes.len())
        .ok_or("load commands past the file's end")?;
    let mut at = 32usize;
    let mut platform = None;
    for _ in 0..count {
        let command = le(bytes, at).filter(|_| at + 8 <= end).ok_or("a load command past sizeofcmds")?;
        let length = le(bytes, at + 4).ok_or("a truncated load command")? as usize;
        if length < 8 || !length.is_multiple_of(8) || at + length > end {
            return Err(format!("a malformed load command of {length} bytes"));
        }
        if command == LC_BUILD_VERSION {
            let tools =
                le(bytes, at + 20).filter(|_| length >= 24).ok_or("a malformed build version")? as usize;
            if length < 24 + tools * 8 || platform.is_some() {
                return Err("a malformed or repeated build version".into());
            }
            let word = |field| le(bytes, at + field).ok_or("a truncated build version");
            platform = Some((word(8)?, word(12)?));
        }
        at += length;
    }
    if at != end {
        return Err("load commands that do not fill sizeofcmds".into());
    }
    let (platform, minimum) = platform.ok_or("a Mach-O executable without a build version")?;
    Ok(BuildVersion { cpu, platform, minimum })
}

/// The shell is an executable for `platform`: a Mach-O whose build version
/// names that platform, for an architecture it runs (arm64, or x86_64 on
/// a Mac or the simulator), and whose oldest system is at most the one the
/// output declares (`Platform::minimum`): an older one runs there too, a
/// newer one would be installed where it does not start. A universal
/// file's table must be whole — each slice within the file, apart from the
/// others, of the CPU its entry names — and every slice must be such an
/// executable.
pub fn check_executable(platform: Platform, bytes: &[u8]) -> Result<(), String> {
    let (wanted, cpus): (u32, &[u32]) = match platform {
        Platform::Macos => (PLATFORM_MACOS, &[CPU_ARM64, CPU_X86_64]),
        Platform::Ios => (PLATFORM_IOS, &[CPU_ARM64]),
        Platform::IosSimulator => (PLATFORM_IOS_SIMULATOR, &[CPU_ARM64, CPU_X86_64]),
    };
    let fail = |problem: String| format!("the shell is not an executable for {platform:?}: {problem}");
    let declared = version(platform.minimum())
        .ok_or_else(|| fail(format!("no system version {}", platform.minimum())))?;
    let fits = |slice: &[u8]| -> Result<u32, String> {
        let BuildVersion { cpu, platform: found, minimum } = thin(slice)?;
        if found != wanted || !cpus.contains(&cpu) {
            return Err(format!("a slice for platform {found}, CPU {cpu:#x}"));
        }
        if minimum > declared {
            return Err(format!(
                "a slice for CPU {cpu:#x} needs system {}, newer than the {} the output declares",
                shown(minimum),
                shown(declared)
            ));
        }
        Ok(cpu)
    };
    if be(bytes, 0) != Some(FAT_MAGIC) {
        return fits(bytes).map(|_| ()).map_err(fail);
    }
    let count = be(bytes, 4).ok_or_else(|| fail("a truncated universal header".into()))? as usize;
    if count == 0 {
        return Err(fail("a universal file without slices".into()));
    }
    let table_end = 8 + count * 20;
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for i in 0..count {
        let entry = |field: usize| {
            be(bytes, 8 + i * 20 + field * 4).ok_or_else(|| fail("a truncated universal table".into()))
        };
        let (cpu, offset, size) = (entry(0)?, entry(2)? as usize, entry(3)? as usize);
        let end =
            offset.checked_add(size).filter(|end| *end <= bytes.len() && offset >= table_end && size > 0);
        let end = end.ok_or_else(|| fail(format!("slice {i} lies outside the file")))?;
        if ranges.iter().any(|(start, stop)| offset < *stop && *start < end) {
            return Err(fail(format!("slice {i} overlaps another")));
        }
        ranges.push((offset, end));
        let found = fits(&bytes[offset..end]).map_err(|problem| fail(format!("slice {i}: {problem}")))?;
        if found != cpu {
            return Err(fail(format!("slice {i} is not the CPU its entry names")));
        }
    }
    Ok(())
}

/// Seconds since 1970 of a `YYYY-MM-DDTHH:MM:SSZ` date, as `plutil`
/// writes a profile's `ExpirationDate`.
pub fn unix_seconds(date: &str) -> Option<u64> {
    let bytes = date.as_bytes();
    if bytes.len() != 20 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[10] != b'T' || bytes[19] != b'Z' {
        return None;
    }
    let number = |range: std::ops::Range<usize>| date.get(range)?.parse::<u64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    // Days from 1970-01-01 to the civil date (proleptic Gregorian).
    let (y, m) = if month <= 2 { (year - 1, month + 9) } else { (year, month - 3) };
    let era = y / 400;
    let year_of_era = y - era * 400;
    let day_of_year = (153 * m + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = (era * 146_097 + day_of_era).checked_sub(719_468)?;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// A profile that has not expired at `now` (seconds since 1970).
pub fn check_current(expires: &str, now: u64) -> Result<(), String> {
    let end =
        unix_seconds(expires).ok_or_else(|| format!("the profile's expiry {expires:?} does not read"))?;
    if end <= now {
        return Err(format!("the profile expired on {expires}"));
    }
    Ok(())
}

/// The profile's entitlements (as JSON) for the bundle `id` only. The
/// application identifier becomes `<prefix>.<id>`, the prefix being the
/// profile's own application identifier prefix (not assumed to be the
/// team identifier); each keychain access group with a wildcard becomes
/// that same identifier when the wildcard covers it. A wildcard that does
/// not cover this bundle, or one in any other entitlement, cannot be
/// narrowed: the bundle is not signed.
pub fn narrow_entitlements(entitlements: &Json, id: &str) -> Result<Plist, String> {
    let Json::Object(members) = entitlements else {
        return Err("the profile's entitlements are no dictionary".into());
    };
    let Some(Json::String(app_id)) = entitlements.get("application-identifier") else {
        return Err("the profile names no application identifier".into());
    };
    let (prefix, _) = app_id.split_once('.').ok_or("the application identifier has no prefix")?;
    let wanted = format!("{prefix}.{id}");
    let covers = |pattern: &str| match pattern.strip_suffix('*') {
        Some(start) => wanted.starts_with(start),
        None => pattern == wanted,
    };
    let narrowed = |key: &str, value: &str| -> Result<String, String> {
        if value.contains('*') && !covers(value)
            || !value.contains('*') && key == "application-identifier" && value != wanted
        {
            return Err(format!("the profile's {key} {value:?} is not for {wanted}"));
        }
        Ok(if value.contains('*') { wanted.clone() } else { value.to_string() })
    };
    let plist = |key: &str, value: &Json| -> Result<Plist, String> {
        match (key, value) {
            ("application-identifier", Json::String(value)) => narrowed(key, value).map(Plist::String),
            ("keychain-access-groups", Json::Array(groups)) => groups
                .iter()
                .map(|group| match group {
                    Json::String(group) => narrowed(key, group).map(Plist::String),
                    _ => Err(format!("the profile's {key} holds a non-text group")),
                })
                .collect::<Result<_, _>>()
                .map(Plist::Array),
            (_, value) => plain(key, value),
        }
    };
    members
        .iter()
        .map(|(key, value)| Ok((key.clone(), plist(key, value)?)))
        .collect::<Result<_, String>>()
        .map(Plist::Dict)
}

/// A value of another entitlement as it is, unless it holds a wildcard.
fn plain(key: &str, value: &Json) -> Result<Plist, String> {
    match value {
        Json::String(text) if text.contains('*') => {
            Err(format!("the profile's {key} {text:?} is a wildcard this tool cannot narrow"))
        }
        Json::String(text) => Ok(Plist::String(text.clone())),
        Json::Bool(on) => Ok(Plist::Bool(*on)),
        Json::Number(n) if n.fract() == 0.0 => Ok(Plist::Integer(*n as i64)),
        Json::Array(items) => {
            items.iter().map(|item| plain(key, item)).collect::<Result<_, _>>().map(Plist::Array)
        }
        Json::Object(members) => members
            .iter()
            .map(|(k, v)| Ok((k.clone(), plain(key, v)?)))
            .collect::<Result<_, String>>()
            .map(Plist::Dict),
        _ => Err(format!("the profile's {key} holds a value this tool cannot carry")),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use desen_core::base::archive::{Archive, Entry};

    use super::*;

    /// A 64-bit Mach-O executable for `cpu` whose build version names
    /// `platform` and system 14.0.
    pub(crate) fn macho(cpu: u32, platform: u32) -> Vec<u8> {
        macho_for(cpu, platform, 0x000e_0000)
    }

    /// The same, needing at least system `minimum` (`xxxx.yy.zz` nibbles).
    pub(crate) fn macho_for(cpu: u32, platform: u32, minimum: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        for word in [MH_MAGIC_64, cpu, 0, MH_EXECUTE, 2, 24 + 16, 0, 0] {
            bytes.extend(word.to_le_bytes());
        }
        // A segment-less command, then the build version.
        for word in [0x2a_u32, 16, 0, 0] {
            bytes.extend(word.to_le_bytes());
        }
        for word in [LC_BUILD_VERSION, 24, platform, minimum, 0, 0] {
            bytes.extend(word.to_le_bytes());
        }
        bytes
    }

    fn universal(slices: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend(FAT_MAGIC.to_be_bytes());
        bytes.extend((slices.len() as u32).to_be_bytes());
        let mut offset = 8 + 20 * slices.len();
        for slice in slices {
            for word in [le(slice, 4).unwrap(), 0, offset as u32, slice.len() as u32, 0] {
                bytes.extend(word.to_be_bytes());
            }
            offset += slice.len();
        }
        for slice in slices {
            bytes.extend(slice);
        }
        bytes
    }

    #[test]
    fn a_shell_runs_on_the_platform_and_architecture_of_its_output() {
        assert!(check_executable(Platform::Macos, &macho(CPU_ARM64, PLATFORM_MACOS)).is_ok());
        assert!(check_executable(Platform::Macos, &macho(CPU_X86_64, PLATFORM_MACOS)).is_ok());
        assert!(check_executable(Platform::Ios, &macho(CPU_ARM64, PLATFORM_IOS)).is_ok());
        assert!(check_executable(Platform::IosSimulator, &macho(CPU_ARM64, PLATFORM_IOS_SIMULATOR)).is_ok());
        for (platform, bytes) in [
            (Platform::Ios, macho(CPU_ARM64, PLATFORM_IOS_SIMULATOR)),
            (Platform::IosSimulator, macho(CPU_ARM64, PLATFORM_IOS)),
            (Platform::Macos, macho(CPU_ARM64, PLATFORM_IOS)),
            (Platform::Ios, macho(CPU_X86_64, PLATFORM_IOS)),
            (Platform::Macos, b"\x7fELF-not-really".to_vec()),
            (Platform::Macos, b"shell".to_vec()),
            (Platform::Macos, macho(CPU_ARM64, PLATFORM_MACOS)[..40].to_vec()),
        ] {
            assert!(check_executable(platform, &bytes).is_err(), "{platform:?}");
        }
        let both = universal(&[macho(CPU_X86_64, PLATFORM_MACOS), macho(CPU_ARM64, PLATFORM_MACOS)]);
        assert!(check_executable(Platform::Macos, &both).is_ok());
        assert!(check_executable(Platform::Ios, &both).is_err());
    }

    #[test]
    fn a_shell_needs_no_newer_system_than_its_output_declares() {
        let (v13, v14, v14_1, v15) = (0x000d_0000, 0x000e_0000, 0x000e_0100, 0x000f_0000);
        let (v17, v17_0_1, v18) = (0x0011_0000, 0x0011_0001, 0x0012_0000);
        // The declared minimum or an older one runs.
        for (platform, bytes) in [
            (Platform::Macos, macho_for(CPU_ARM64, PLATFORM_MACOS, v14)),
            (Platform::Macos, macho_for(CPU_X86_64, PLATFORM_MACOS, v13)),
            (Platform::Ios, macho_for(CPU_ARM64, PLATFORM_IOS, v17)),
            (Platform::Ios, macho_for(CPU_ARM64, PLATFORM_IOS, v14)),
            (Platform::IosSimulator, macho_for(CPU_ARM64, PLATFORM_IOS_SIMULATOR, v17)),
            (Platform::IosSimulator, macho_for(CPU_X86_64, PLATFORM_IOS_SIMULATOR, v14)),
        ] {
            assert!(check_executable(platform, &bytes).is_ok(), "{platform:?}");
        }
        // A newer one, even by a minor or patch version, would not start where the output installs.
        for (platform, bytes) in [
            (Platform::Macos, macho_for(CPU_ARM64, PLATFORM_MACOS, v15)),
            (Platform::Macos, macho_for(CPU_X86_64, PLATFORM_MACOS, v14_1)),
            (Platform::Ios, macho_for(CPU_ARM64, PLATFORM_IOS, v18)),
            (Platform::Ios, macho_for(CPU_ARM64, PLATFORM_IOS, v17_0_1)),
            (Platform::IosSimulator, macho_for(CPU_ARM64, PLATFORM_IOS_SIMULATOR, v18)),
        ] {
            let refused = check_executable(platform, &bytes).unwrap_err();
            assert!(refused.contains("newer than the"), "{platform:?}: {refused}");
        }
        // In a universal file every slice must fit, also when only one asks too much.
        let mac = universal(&[
            macho_for(CPU_X86_64, PLATFORM_MACOS, v13),
            macho_for(CPU_ARM64, PLATFORM_MACOS, v14),
        ]);
        assert!(check_executable(Platform::Macos, &mac).is_ok());
        for slices in [
            [macho_for(CPU_X86_64, PLATFORM_MACOS, v14), macho_for(CPU_ARM64, PLATFORM_MACOS, v15)],
            [macho_for(CPU_X86_64, PLATFORM_MACOS, v15), macho_for(CPU_ARM64, PLATFORM_MACOS, v14)],
        ] {
            assert!(check_executable(Platform::Macos, &universal(&slices)).is_err());
        }
        let simulator = universal(&[
            macho_for(CPU_X86_64, PLATFORM_IOS_SIMULATOR, v17),
            macho_for(CPU_ARM64, PLATFORM_IOS_SIMULATOR, v18),
        ]);
        assert!(check_executable(Platform::IosSimulator, &simulator).is_err());
        assert_eq!((version("17.0"), version("14.0.1"), version("17")), (Some(v17), Some(0x000e_0001), None));
        assert_eq!((shown(v17), shown(v17_0_1)), ("17.0".to_string(), "17.0.1".to_string()));
    }

    fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        Archive::from_entries(
            files
                .iter()
                .map(|(path, text)| Entry { path: (*path).into(), bytes: text.as_bytes().to_vec() })
                .collect(),
        )
        .unwrap()
        .to_bytes()
    }

    #[test]
    fn the_design_is_a_package_the_engine_loads_and_the_bindings_deploy() {
        let manifest =
            "desen 1\n\npackage acme/notes\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
        let page = "page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n  interaction.pointer.click: invoke submit(order: \"x\")\n";
        let contract = "action submit(order: text): none\n";
        let good =
            archive(&[("package.dsn", manifest), ("pages/home.dsn", page), ("contract.dsn", contract)]);
        assert_eq!(check_package(&good, None), Ok(()));
        let bound = br#"{"desen":1,"package":"acme/notes","api":"https://api.example","actions":{"submit":{"post":"/orders"}}}"#;
        assert_eq!(check_package(&good, Some(bound)), Ok(()));
        let unbound = br#"{"desen":1,"package":"acme/notes","api":"https://api.example","actions":{}}"#;
        assert!(check_package(&good, Some(unbound)).unwrap_err().contains("the bindings do not deploy"));
        let broken = archive(&[
            ("package.dsn", manifest),
            ("pages/home.dsn", "page home\n\nthing home\n  geometry.size: $missing\n"),
        ]);
        assert!(check_package(&broken, None).is_err(), "a check error");
        assert!(check_package(&archive(&[("package.dsn", "package\n  name: \"p\"\n")]), None).is_err());
    }

    #[test]
    fn a_profile_is_current_and_its_wildcard_is_this_bundle_only() {
        assert_eq!(unix_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix_seconds("2026-08-19T12:00:00Z"), Some(1_787_140_800));
        assert_eq!(unix_seconds("2026-08-19"), None);
        let now = unix_seconds("2026-10-19T00:00:00Z").unwrap();
        assert!(check_current("2026-08-19T12:00:00Z", now).unwrap_err().contains("expired"));
        assert_eq!(check_current("2027-08-19T12:00:00Z", now), Ok(()));
        let narrow =
            |text: &str| narrow_entitlements(&desen_core::base::json::parse(text).unwrap(), "run.desen.app");
        let narrowed = |text: &str| crate::plist_document(&narrow(text).unwrap());
        // An explicit application identifier with a wildcard keychain group.
        let explicit = narrowed(
            r#"{"application-identifier":"PFX9.run.desen.app","com.apple.developer.team-identifier":"TEAM1","keychain-access-groups":["PFX9.*"],"get-task-allow":true}"#,
        );
        assert_eq!(explicit.matches("<string>PFX9.run.desen.app</string>").count(), 2, "{explicit}");
        assert!(
            !explicit.contains('*')
                && explicit.contains("<string>TEAM1</string>")
                && explicit.contains("<true/>")
        );
        // A wildcard application identifier and a wider keychain wildcard; the prefix is the profile's, not the team's.
        let wildcard = narrowed(
            r#"{"application-identifier":"PFX9.run.desen.*","com.apple.developer.team-identifier":"TEAM1","keychain-access-groups":["PFX9.*","PFX9.run.desen.app.shared"]}"#,
        );
        assert_eq!(wildcard.matches("<string>PFX9.run.desen.app</string>").count(), 2, "{wildcard}");
        assert!(wildcard.contains("<string>PFX9.run.desen.app.shared</string>") && !wildcard.contains('*'));
        for refused in [
            r#"{"application-identifier":"PFX9.other.*"}"#,
            r#"{"application-identifier":"PFX9.run.desen.other"}"#,
            r#"{"application-identifier":"PFX9.*","keychain-access-groups":["OTHER.*"]}"#,
            r#"{"application-identifier":"PFX9.*","com.apple.developer.associated-domains":["*"]}"#,
            r#"{"keychain-access-groups":["PFX9.*"]}"#,
        ] {
            assert!(narrow(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_mach_o_header_is_whole_before_it_is_read() {
        let good = macho(CPU_ARM64, PLATFORM_MACOS);
        assert!(check_executable(Platform::Macos, &good).is_ok());
        // A second command whose size is 0, a file cut inside its commands, commands that miss sizeofcmds.
        let mut zero = good.clone();
        zero[32 + 4..32 + 8].copy_from_slice(&0u32.to_le_bytes());
        let mut short_tools = good.clone();
        short_tools[48 + 20..48 + 24].copy_from_slice(&1u32.to_le_bytes());
        let mut extra = good.clone();
        extra[20..24].copy_from_slice(&48u32.to_le_bytes());
        extra.extend([0u8; 8]);
        for (label, bytes) in [
            ("zero size", zero),
            ("cut", good[..60].to_vec()),
            ("tools past the command", short_tools),
            ("unfilled", extra),
        ] {
            assert!(check_executable(Platform::Macos, &bytes).is_err(), "{label}");
        }
        // Every slice of a universal file runs on the platform; its table is whole.
        let mixed = universal(&[macho(CPU_ARM64, PLATFORM_MACOS), macho(CPU_X86_64, PLATFORM_IOS)]);
        assert!(check_executable(Platform::Macos, &mixed).is_err(), "an iOS slice in a Mac shell");
        let mut lying = universal(&[macho(CPU_ARM64, PLATFORM_MACOS)]);
        lying[8..12].copy_from_slice(&CPU_X86_64.to_be_bytes());
        assert!(check_executable(Platform::Macos, &lying).is_err(), "an entry naming another CPU");
        let mut past = universal(&[macho(CPU_ARM64, PLATFORM_MACOS)]);
        let at = 8 + 12;
        past[at..at + 4].copy_from_slice(&10_000u32.to_be_bytes());
        assert!(check_executable(Platform::Macos, &past).is_err(), "a slice past the file");
    }
}
