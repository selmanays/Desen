//! `desen-bundle`: a Desen package as a native app bundle (see the
//! library). A development tool of this repository; product builds do not
//! contain it.

use std::path::PathBuf;
use std::process::ExitCode;

use desen_bundle::{
    Identity, PackageRequest, Platform, Request, Signing, Source, assemble_package, assemble_signed,
};

const USAGE: &str = "usage: desen-bundle --platform macos|ios|ios-simulator --shell <exe> \
(--package <dir> | --archive <file>) --id <bundle id> --name <name> [--version <x.y.z>] \
[--bindings <file> [--registry <url>]] [--local-network] [--sign - | --sign <identity> [--profile <file>] [--device <udid>]] \
--out <Name.app>
       desen-bundle --platform macos-package (--package <dir> | --archive <file>) \
[--bindings <file> [--registry <url>]] --out <Name.desen>";

/// What one run makes.
enum Made {
    Bundle(Request, Option<Signing>),
    Package(PackageRequest),
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)).and_then(|made| match made {
        Made::Bundle(request, signing) => {
            assemble_signed(&request, signing.as_ref())?;
            Ok(request.out)
        }
        Made::Package(request) => {
            assemble_package(&request)?;
            Ok(request.out)
        }
    }) {
        Ok(out) => {
            #[allow(clippy::print_stdout)]
            {
                println!("{}", out.display());
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            #[allow(clippy::print_stderr)]
            {
                eprintln!("desen-bundle: {error}\n{USAGE}");
            }
            ExitCode::from(2)
        }
    }
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Made, String> {
    let (mut platform, mut shell, mut source, mut bindings, mut out) = (None, None, None, None, None);
    let mut package = false;
    let (mut id, mut name, mut version, mut identity, mut profile) = (None, None, None, None, None);
    let mut device = None;
    let mut local_network = false;
    let mut registry = None;
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--platform" => {
                let text = value()?;
                package = text == "macos-package";
                if !package {
                    platform =
                        Some(Platform::parse(&text).ok_or_else(|| format!("unknown platform {text:?}"))?);
                }
            }
            "--shell" => shell = Some(PathBuf::from(value()?)),
            "--package" => source = Some(Source::Package(PathBuf::from(value()?))),
            "--archive" => source = Some(Source::Archive(PathBuf::from(value()?))),
            "--bindings" => bindings = Some(PathBuf::from(value()?)),
            "--id" => id = Some(value()?),
            "--name" => name = Some(value()?),
            "--version" => version = Some(value()?),
            "--sign" => identity = Some(value()?),
            "--profile" => profile = Some(PathBuf::from(value()?)),
            "--device" => device = Some(value()?),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--local-network" => local_network = true,
            "--registry" => registry = Some(value()?),
            other => return Err(format!("unknown option {other:?}")),
        }
    }
    let missing = |what: &str| format!("{what} is required");
    if package {
        // A package is no bundle: the runner that opens it is the executable.
        if shell.is_some()
            || id.is_some()
            || name.is_some()
            || version.is_some()
            || identity.is_some()
            || device.is_some()
            || local_network
        {
            return Err(
                "an app package takes only --package or --archive, --bindings, --registry and --out".into()
            );
        }
        return Ok(Made::Package(PackageRequest {
            source: source.ok_or_else(|| missing("--package or --archive"))?,
            bindings,
            registry,
            out: out.ok_or_else(|| missing("--out"))?,
        }));
    }
    let platform = platform.ok_or_else(|| missing("--platform"))?;
    let shell: PathBuf = shell.ok_or_else(|| missing("--shell"))?;
    let executable = shell.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let request = Request {
        platform,
        identity: Identity {
            id: id.ok_or_else(|| missing("--id"))?,
            name: name.ok_or_else(|| missing("--name"))?,
            version: version.unwrap_or_else(|| env!("CARGO_PKG_VERSION").into()),
            executable,
        },
        shell,
        source: source.ok_or_else(|| missing("--package or --archive"))?,
        bindings,
        local_network,
        registry,
        out: out.ok_or_else(|| missing("--out"))?,
    };
    let signing = match (identity, profile) {
        (None, None) if device.is_some() => {
            return Err("--device needs --sign <identity> and --profile".into());
        }
        (None, None) => None,
        (None, Some(_)) => return Err("--profile needs --sign <identity>".into()),
        (Some(identity), profile) if identity == "-" && (profile.is_some() || device.is_some()) => {
            return Err("--sign - (ad hoc) takes no --profile or --device".into());
        }
        (Some(identity), None) if identity == "-" => Some(Signing::AdHoc),
        (Some(identity), profile) => Some(Signing::Identity { identity, profile, device }),
    };
    Ok(Made::Bundle(request, signing))
}
