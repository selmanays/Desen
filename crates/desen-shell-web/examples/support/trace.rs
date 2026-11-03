//! Pure developer trace observation shared by native public-shell exporters.
use desen_core::base::json::Json;
use desen_core::base::sha256::{Sha256, to_hex};
use desen_frame::{Message, MessageBody};
use desen_shell_web::shell::Shell;
use desen_shell_web::wire::{Output, decode_output, encode_message};
use std::error::Error;
pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn object<const N: usize>(fields: [(&str, Json); N]) -> Json {
    Json::Object(fields.into_iter().map(|(name, value)| (name.to_string(), value)).collect())
}

pub fn digest(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(bytes);
    to_hex(&hash.finish())
}

pub fn bytes_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    text
}

pub fn step(shell: &mut Shell, steps: &mut Vec<Json>, stage: &str, message: Message) -> Result<Output> {
    let input = encode_message(&message);
    let encoded = shell.send_encoded(&input).to_vec();
    capture(shell, steps, stage, Json::String(bytes_hex(&input)), &encoded)
}

pub fn capture(
    shell: &Shell,
    steps: &mut Vec<Json>,
    stage: &str,
    input: Json,
    encoded: &[u8],
) -> Result<Output> {
    let output = decode_output(encoded)?;
    match &output {
        Output::Load(result) if !result.ok || !result.diagnostics.is_empty() => {
            return Err(format!("load failed: {result:?}").into());
        }
        Output::Tick(tick) if !tick.diagnostics.is_empty() => {
            return Err(format!("runtime diagnostics: {:?}", tick.diagnostics).into());
        }
        Output::Rejected(reason) => return Err(format!("wire rejected: {reason}").into()),
        _ => {}
    }
    let size = shell.size();
    let pixels = if size.width > 0 && size.height > 0 {
        let expected = (size.width as usize)
            .checked_mul(size.height as usize)
            .and_then(|count| count.checked_mul(4))
            .ok_or("pixel length overflow")?;
        if shell.pixels().len() != expected {
            return Err("native shell has no complete current pixel buffer".into());
        }
        object([
            ("width", Json::Number(f64::from(size.width))),
            ("height", Json::Number(f64::from(size.height))),
            ("sha256", Json::String(digest(shell.pixels()))),
        ])
    } else {
        Json::Null
    };
    steps.push(object([
        ("stage", Json::String(stage.to_string())),
        ("input", input),
        ("output", Json::String(bytes_hex(encoded))),
        ("pixels", pixels),
    ]));
    Ok(output)
}

pub fn settle(shell: &mut Shell, steps: &mut Vec<Json>, stage: &str, t: &mut f64) -> Result<bool> {
    let mut painted = false;
    for _ in 0..16 {
        *t += 16.0;
        let output = step(shell, steps, stage, Message { t: *t, body: MessageBody::Tick })?;
        let Output::Tick(output) = output else {
            return Err("tick must answer with a tick".into());
        };
        if output.frame.is_none() {
            return Ok(painted);
        }
        painted = true;
    }
    Err("the frames did not settle within 16 ticks".into())
}
