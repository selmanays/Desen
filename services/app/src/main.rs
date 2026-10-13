#![forbid(unsafe_code)]
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::ExitCode;

use desen_app_server::{App, Config, CookieSecurity, http::Server};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!(
                "desen-app-server: {message}\nusage: desen-app-server serve --root DIR --origin URL [--port N] [--local-http-cookie] [--registry-root DIR --registry-url URL]\n       desen-app-server create-account --root DIR --email EMAIL --name NAME --password-stdin\n       desen-app-server assign-role --root DIR --email EMAIL --role user|superadmin\n       desen-app-server assign-publication-owner --root DIR --registry-root DIR --email EMAIL --identity OWNER/NAME"
            );
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let command = args.first().map(String::as_str).ok_or("a command is required")?;
    let mut values = BTreeMap::new();
    let mut flags = Vec::new();
    let mut at = 1;
    while let Some(flag) = args.get(at) {
        if matches!(flag.as_str(), "--local-http-cookie" | "--password-stdin") {
            if flags.contains(&flag.as_str()) {
                return Err(format!("{flag} was repeated"));
            }
            flags.push(flag.as_str());
            at += 1;
            continue;
        }
        if !matches!(
            flag.as_str(),
            "--root"
                | "--origin"
                | "--port"
                | "--email"
                | "--name"
                | "--registry-root"
                | "--registry-url"
                | "--identity"
                | "--role"
        ) {
            return Err(format!("unknown option {flag}"));
        }
        let value = args.get(at + 1).ok_or_else(|| format!("{flag} needs a value"))?;
        if values.insert(flag.as_str(), value.as_str()).is_some() {
            return Err(format!("{flag} was repeated"));
        }
        at += 2;
    }
    let root = PathBuf::from(*values.get("--root").ok_or("--root is required")?);
    match command {
        "serve" => {
            if values.contains_key("--email")
                || values.contains_key("--name")
                || values.contains_key("--identity")
                || values.contains_key("--role")
                || flags.contains(&"--password-stdin")
            {
                return Err("unexpected serving option".into());
            }
            let mut config = Config::new(values.get("--origin").ok_or("--origin is required")?);
            if flags.contains(&"--local-http-cookie") {
                config.cookie_security = CookieSecurity::LoopbackDevelopment;
            }
            let port = values
                .get("--port")
                .map_or(Ok(8000), |value| value.parse::<u16>())
                .map_err(|_| "invalid port")?;
            let mut app = App::open(root, config).map_err(|error| error.to_string())?;
            match (values.get("--registry-root"), values.get("--registry-url")) {
                (Some(root), Some(url)) => {
                    let registry = desen_registry::Registry::open(root).map_err(|error| error.to_string())?;
                    app = app.with_registry(registry, url).map_err(|error| error.to_string())?;
                }
                (None, None) => {}
                _ => return Err("publication needs both --registry-root and --registry-url".into()),
            }
            let server = Server::bind(app, port).map_err(|error| error.to_string())?;
            println!("desen-app-server: http://{}/", server.local_addr().map_err(|error| error.to_string())?);
            server.run().map_err(|error| error.to_string())
        }
        "create-account" => {
            if values.contains_key("--origin")
                || values.contains_key("--port")
                || values.contains_key("--registry-root")
                || values.contains_key("--registry-url")
                || values.contains_key("--identity")
                || values.contains_key("--role")
                || flags.contains(&"--local-http-cookie")
                || !flags.contains(&"--password-stdin")
            {
                return Err("account provisioning needs --password-stdin".into());
            }
            let email = values.get("--email").ok_or("--email is required")?;
            let name = values.get("--name").ok_or("--name is required")?;
            let mut bytes = Vec::new();
            io::stdin().take(1027).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
            if bytes.ends_with(b"\n") {
                bytes.pop();
                if bytes.ends_with(b"\r") {
                    bytes.pop();
                }
            }
            let password = String::from_utf8(bytes).map_err(|_| "password must be UTF-8")?;
            let account =
                App::create_account(root, email, name, &password).map_err(|error| error.to_string())?;
            println!("{}", account.to_text());
            Ok(())
        }
        "assign-role" => {
            if !flags.is_empty() || values.keys().any(|key| !matches!(*key, "--root" | "--email" | "--role"))
            {
                return Err("unexpected account role option".into());
            }
            let email = values.get("--email").ok_or("--email is required")?;
            let role = values.get("--role").ok_or("--role is required")?;
            let account = App::assign_role(root, email, role).map_err(|error| error.to_string())?;
            println!("{}", account.to_text());
            Ok(())
        }
        "assign-publication-owner" => {
            if !flags.is_empty()
                || values
                    .keys()
                    .any(|key| !matches!(*key, "--root" | "--registry-root" | "--email" | "--identity"))
            {
                return Err("unexpected publication ownership option".into());
            }
            let registry = values.get("--registry-root").ok_or("--registry-root is required")?;
            let email = values.get("--email").ok_or("--email is required")?;
            let identity = values.get("--identity").ok_or("--identity is required")?;
            let result = App::assign_publication_owner(root, registry, email, identity)
                .map_err(|error| error.to_string())?;
            println!("{}", result.to_text());
            Ok(())
        }
        _ => Err("unknown command".into()),
    }
}
