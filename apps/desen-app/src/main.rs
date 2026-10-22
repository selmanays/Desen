#![forbid(unsafe_code)]
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use desen_app_server::ai::{self, http::Factory};
use desen_app_server::{App, Config, CookieSecurity, http::Server};
use desen_core::base::json::{self, Json};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!(
                "desen-app-server: {message}\nusage: desen-app-server serve --root DIR --origin URL [--port N] [--local-http-cookie] [--registry-root DIR --registry-url URL] [--personal-ai-owner EMAIL [--chatgpt-local] [--claude-code PATH]]\n       desen-app-server create-account --root DIR --email EMAIL --name NAME --password-stdin\n       desen-app-server assign-role --root DIR --email EMAIL --role user|superadmin\n       desen-app-server assign-publication-owner --root DIR --registry-root DIR --email EMAIL --identity OWNER/NAME\n       desen-app-server adopt-project --root DIR --email EMAIL --source PROJECT_DIR --project-id HEX32 --name NAME [--metadata FILE]"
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
        if matches!(flag.as_str(), "--local-http-cookie" | "--password-stdin" | "--chatgpt-local") {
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
                | "--source"
                | "--project-id"
                | "--metadata"
                | "--personal-ai-owner"
                | "--claude-code"
        ) {
            return Err(format!("unknown option {flag}"));
        }
        let value = args.get(at + 1).ok_or_else(|| format!("{flag} needs a value"))?;
        if values.insert(flag.as_str(), value.as_str()).is_some() {
            return Err(format!("{flag} was repeated"));
        }
        at += 2;
    }
    if command != "serve"
        && (values.contains_key("--personal-ai-owner")
            || values.contains_key("--claude-code")
            || flags.contains(&"--chatgpt-local"))
    {
        return Err("personal AI options require serve".into());
    }
    let root = PathBuf::from(*values.get("--root").ok_or("--root is required")?);
    match command {
        "serve" => {
            if values.contains_key("--email")
                || values.contains_key("--name")
                || values.contains_key("--identity")
                || values.contains_key("--role")
                || values.contains_key("--source")
                || values.contains_key("--project-id")
                || values.contains_key("--metadata")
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
            let mut app = App::open(&root, config).map_err(|error| error.to_string())?;
            let chatgpt = flags.contains(&"--chatgpt-local");
            let claude = values.get("--claude-code").map(|value| PathBuf::from(*value));
            if chatgpt || claude.is_some() {
                let email =
                    values.get("--personal-ai-owner").ok_or("personal AI needs --personal-ai-owner")?;
                let (owner, ai_root) =
                    app.local_ai_configuration(email).map_err(|error| error.to_string())?;
                app = app.with_ai_backend(personal_ai(&ai_root, owner, chatgpt, claude)?);
            } else if values.contains_key("--personal-ai-owner") {
                return Err("--personal-ai-owner needs --chatgpt-local or --claude-code".into());
            }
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
                || values.contains_key("--source")
                || values.contains_key("--project-id")
                || values.contains_key("--metadata")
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
        "adopt-project" => {
            if !flags.is_empty()
                || values.keys().any(|key| {
                    !matches!(
                        *key,
                        "--root" | "--email" | "--source" | "--project-id" | "--name" | "--metadata"
                    )
                })
            {
                return Err("unexpected project adoption option".into());
            }
            let email = values.get("--email").ok_or("--email is required")?;
            let source = values.get("--source").ok_or("--source is required")?;
            let project_id = values.get("--project-id").ok_or("--project-id is required")?;
            let name = values.get("--name").ok_or("--name is required")?;
            let mut metadata = if let Some(path) = values.get("--metadata") {
                let information = std::fs::symlink_metadata(path).map_err(|error| error.to_string())?;
                if !information.is_file() || information.len() > 4096 {
                    return Err("adoption metadata must be an ordinary file of at most 4096 bytes".into());
                }
                let mut bytes = Vec::new();
                std::fs::File::open(path)
                    .map_err(|error| error.to_string())?
                    .take(4097)
                    .read_to_end(&mut bytes)
                    .map_err(|error| error.to_string())?;
                if bytes.len() > 4096 {
                    return Err("adoption metadata exceeds its size limit".into());
                }
                json::parse_bytes(&bytes).map_err(|error| error.to_string())?
            } else {
                Json::Object(Vec::new())
            };
            let Json::Object(fields) = &mut metadata else {
                return Err("adoption metadata must be an object".into());
            };
            if fields.iter().any(|(key, value)| key == "name" && value != &Json::String((*name).into())) {
                return Err("metadata name must match --name".into());
            }
            if !fields.iter().any(|(key, _)| key == "name") {
                fields.push(("name".into(), Json::String((*name).into())));
            }
            let result = App::adopt_project(root, email, source, project_id, &metadata)
                .map_err(|error| error.to_string())?;
            println!("{}", result.to_text());
            Ok(())
        }
        _ => Err("unknown command".into()),
    }
}

fn personal_ai(
    root: &std::path::Path,
    owner: String,
    chatgpt: bool,
    claude: Option<PathBuf>,
) -> Result<ai::http::Backend, String> {
    let chatgpt: Option<Arc<dyn Factory>> = if chatgpt {
        Some(Arc::new(
            ai::openai::ChatGpt::new(ai::openai::Config {
                root: root.join("chatgpt"),
                owner: owner.clone(),
                redirect_uri: "http://127.0.0.1:8000/app/v1/ai/auth/chatgpt/callback".into(),
                limits: ai::openai::Limits {
                    attempts: 8,
                    connections: 1,
                    login_lifetime: Duration::from_secs(300),
                    connect_timeout: Duration::from_secs(10),
                    request_timeout: Duration::from_secs(30),
                    body_bytes: 1024 * 1024,
                    stream_bytes: 16 * 1024 * 1024,
                    output_items: 4096,
                },
            })
            .map_err(|_| "ChatGPT personal connection configuration is unavailable")?,
        ))
    } else {
        None
    };
    let claude: Option<Arc<dyn Factory>> = if let Some(executable) = claude {
        Some(Arc::new(
            ai::claude::ClaudeCode::new(ai::claude::Config {
                executable,
                root: root.join("claude"),
                owner,
                limits: ai::claude::ProcessLimits {
                    processes: 4,
                    login_flows: 8,
                    connections: 1,
                    frame_bytes: 1024 * 1024,
                    output_bytes: 16 * 1024 * 1024,
                    frames: 4096,
                    operation_timeout: Duration::from_secs(30),
                    login_timeout: Duration::from_secs(300),
                    generation_timeout: Duration::from_secs(300),
                    poll_interval: Duration::from_millis(20),
                },
            })
            .map_err(|_| "Claude Code personal connection configuration is unavailable")?,
        ))
    } else {
        None
    };
    // These are App host admission and memory limits, not provider quota or
    // promises about the models available to a subscription.
    ai::http::Backend::new(
        ai::Limits { jobs: 4, jobs_per_scope: 2, steps: 128, bytes: 16 * 1024 * 1024 },
        ai::http::EditorLimits { contexts: 16, contexts_per_session: 4, lease: Duration::from_secs(60) },
        Arc::new(ai::providers::Providers::new(chatgpt, claude)),
    )
    .map_err(|_| "AI host limits are invalid".into())
}
