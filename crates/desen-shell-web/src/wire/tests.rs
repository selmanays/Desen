use std::path::PathBuf;

use desen_frame::*;

use super::codec::Code;
use super::samples::{messages, outputs};
use super::*;

#[test]
fn every_sample_message_round_trips() {
    for (name, message) in messages() {
        let bytes = encode_message(&message);
        assert_eq!(bytes[0], WIRE_VERSION, "{name}");
        assert_eq!(decode_message(&bytes).as_ref(), Ok(&message), "{name}");
    }
}

#[test]
fn every_sample_output_round_trips() {
    for (name, output) in outputs() {
        let bytes = encode_output(&output);
        assert_eq!(decode_output(&bytes).as_ref(), Ok(&output), "{name}");
    }
}

#[test]
fn every_truncation_is_an_error_not_a_panic() {
    for (name, message) in messages() {
        let bytes = encode_message(&message);
        for end in 0..bytes.len() {
            assert!(decode_message(&bytes[..end]).is_err(), "{name} truncated at {end}");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(decode_message(&longer), Err(WireError::Trailing), "{name}");
    }
    for (name, output) in outputs() {
        let bytes = encode_output(&output);
        for end in 0..bytes.len() {
            assert!(decode_output(&bytes[..end]).is_err(), "{name} truncated at {end}");
        }
    }
}

#[test]
fn corrupted_bytes_never_panic() {
    // A deterministic walk over single-byte corruptions of every sample.
    for (_, message) in messages() {
        let bytes = encode_message(&message);
        for index in 0..bytes.len() {
            for value in [0u8, 1, 2, 0x7f, 0x80, 0xff] {
                let mut corrupted = bytes.clone();
                corrupted[index] = value;
                let _ = decode_message(&corrupted);
            }
        }
    }
    for (_, output) in outputs() {
        let bytes = encode_output(&output);
        for index in 0..bytes.len() {
            for value in [0u8, 1, 0x80, 0xff] {
                let mut corrupted = bytes.clone();
                corrupted[index] = value;
                let _ = decode_output(&corrupted);
            }
        }
    }
}

#[test]
fn deeply_nested_reply_values_are_rejected() {
    let mut value = ReplyValue::None;
    for _ in 0..MAX_NESTING {
        value = ReplyValue::List(vec![value]);
    }
    let message =
        Message { t: 0.0, body: MessageBody::Data(DataReply { request: 1, part: DataPart::End { value } }) };
    assert_eq!(decode_message(&encode_message(&message)), Err(WireError::Nesting));
}

#[test]
fn unknown_tags_and_bits_are_rejected() {
    let tick = encode_message(&Message { t: 0.0, body: MessageBody::Tick });
    let mut bad = tick.clone();
    bad[9] = 42;
    assert_eq!(decode_message(&bad), Err(WireError::Tag { what: "message", tag: 42 }));

    let mut version = tick.clone();
    version[0] = 9;
    assert_eq!(decode_message(&version), Err(WireError::Version(9)));

    // Version 3 had no edit-menu or select-all token: its buffers are
    // refused whole, both ways.
    let mut old = tick;
    old[0] = 3;
    assert_eq!(decode_message(&old), Err(WireError::Version(3)));
    let mut old = encode_output(&Output::Tick(TickReport::default()));
    old[0] = 3;
    assert_eq!(decode_output(&old), Err(WireError::Version(3)));

    // Input 1, pointer, phase down, pointer 1, mouse, no button, buttons 0x20.
    let mut bytes = vec![WIRE_VERSION];
    bytes.extend(0f64.to_le_bytes());
    bytes.extend([2, 1, 0, 0, 1, 0, 0, 0x20]);
    assert_eq!(decode_message(&bytes), Err(WireError::Bits { what: "pointer buttons", bits: 0x20 }));
}

#[test]
fn pointer_buttons_decode_as_an_ordered_set() {
    let pointer = |buttons: Vec<PointerButton>| Message {
        t: 0.0,
        body: MessageBody::Input(Input {
            id: 1,
            kind: InputKind::Pointer(PointerInput {
                kind: PointerPhase::Move,
                pointer: 1,
                pointer_type: PointerType::Mouse,
                button: None,
                buttons,
                position: Point::default(),
                pressure: 0.0,
                modifiers: Modifiers::default(),
            }),
        }),
    };
    let unordered = pointer(vec![PointerButton::Middle, PointerButton::Primary, PointerButton::Middle]);
    let ordered = pointer(vec![PointerButton::Primary, PointerButton::Middle]);
    assert_eq!(decode_message(&encode_message(&unordered)), Ok(ordered));
}

fn check_codes<T: Code + PartialEq + std::fmt::Debug>(all: &[T]) {
    for (index, value) in all.iter().enumerate() {
        assert_eq!(usize::from(value.code()), index, "{value:?}");
        assert_eq!(T::from_code(value.code()), Some(*value));
    }
    assert_eq!(T::from_code(all.len() as u8), None);
}

#[test]
fn codes_match_declaration_order() {
    use PointerButton as B;
    check_codes(&[
        PointerPhase::Down,
        PointerPhase::Move,
        PointerPhase::Up,
        PointerPhase::Cancel,
        PointerPhase::Leave,
    ]);
    check_codes(&[B::Primary, B::Secondary, B::Middle, B::Back, B::Forward]);
    check_codes(&[Os::Macos, Os::Windows, Os::Linux, Os::Ios, Os::Android, Os::Other]);
    check_codes(&[
        Cursor::Auto,
        Cursor::Default,
        Cursor::Pointer,
        Cursor::IBeam,
        Cursor::VerticalIBeam,
        Cursor::Crosshair,
        Cursor::Move,
        Cursor::Grab,
        Cursor::Grabbing,
        Cursor::NotAllowed,
        Cursor::Wait,
        Cursor::Progress,
        Cursor::Help,
        Cursor::ContextMenu,
        Cursor::Copy,
        Cursor::Alias,
        Cursor::ZoomIn,
        Cursor::ZoomOut,
        Cursor::ResizeHorizontal,
        Cursor::ResizeVertical,
        Cursor::ResizeDiagonalDown,
        Cursor::ResizeDiagonalUp,
        Cursor::ResizeColumn,
        Cursor::ResizeRow,
        Cursor::Rotate,
        Cursor::Hidden,
        Cursor::Custom,
    ]);
    check_codes(&[Permission::Granted, Permission::Denied, Permission::Prompt, Permission::Unsupported]);
    check_codes(&[
        LoadFailure::Hash,
        LoadFailure::Archive,
        LoadFailure::Header,
        LoadFailure::Engine,
        LoadFailure::Check,
    ]);
    check_codes(&[EditCommand::Cut, EditCommand::Copy, EditCommand::Paste, EditCommand::SelectAll]);
    check_codes(&[Severity::Error, Severity::Warning, Severity::Info]);
    check_codes(&[HttpMethod::Get, HttpMethod::Post, HttpMethod::Put, HttpMethod::Patch, HttpMethod::Delete]);
    check_codes(&[HttpStream::Sse, HttpStream::Ndjson, HttpStream::WebSocket]);
}

/// The http request's tag is the one after every earlier request's, so the
/// tags of the requests before it stay what they were.
#[test]
fn the_http_request_takes_the_next_request_tag() {
    let tick = |request: ShellRequest| {
        let report = TickReport { requests: vec![request], ..TickReport::default() };
        encode_output(&Output::Tick(report))
    };
    // Version, tick tag, no frame, one request, then the request's tag.
    let tag = |bytes: &[u8]| bytes[4];
    assert_eq!(tag(&tick(ShellRequest::ImageFetch { id: 1, url: String::new() })), 14);
    for request in super::samples::http_requests() {
        assert_eq!(tag(&tick(request)), 15);
    }
}

#[test]
fn a_directory_request_round_trips_after_the_existing_tags() {
    let output = Output::Tick(TickReport {
        requests: vec![ShellRequest::DirectoryOpen { id: 300 }],
        ..TickReport::default()
    });
    let bytes = encode_output(&output);
    assert_eq!(bytes[4], 16);
    assert_eq!(decode_output(&bytes), Ok(output));
}

#[test]
fn unknown_http_body_and_part_tags_are_rejected() {
    let report = |request| Output::Tick(TickReport { requests: vec![request], ..TickReport::default() });
    let requests = super::samples::http_requests();
    // The minimal GET: the body's option byte follows its one header.
    let plain = encode_output(&report(requests[0].clone()));
    let url = "http://127.0.0.1:8787/api/tasks";
    let body_at = 5 + 1 + 1 + 1 + url.len() + 1 + 1 + "Accept".len() + 1 + "application/json".len();
    assert_eq!(plain[body_at], 0, "no body");
    let mut bad = plain[..body_at].to_vec();
    bad.extend([1, 2, 0]);
    bad.extend(&plain[body_at + 1..]);
    assert_eq!(decode_output(&bad), Err(WireError::Tag { what: "http body", tag: 2 }));

    // The multipart PUT: the first part's content tag follows its type.
    let multipart = encode_output(&report(requests[2].clone()));
    let at = multipart.windows(b"application/json".len()).position(|w| w == b"application/json").unwrap()
        + b"application/json".len();
    assert_eq!(multipart[at], 0, "a bytes part");
    let mut bad = multipart.clone();
    bad[at] = 2;
    assert_eq!(decode_output(&bad), Err(WireError::Tag { what: "body part", tag: 2 }));
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The JSON the JavaScript test reads: every sample's name and bytes.
fn fixtures_json() -> String {
    let mut out = format!("{{\n  \"version\": {WIRE_VERSION},\n  \"messages\": [\n");
    let messages: Vec<String> = messages()
        .iter()
        .map(|(name, m)| format!("    {{ \"name\": \"{name}\", \"hex\": \"{}\" }}", hex(&encode_message(m))))
        .collect();
    out.push_str(&messages.join(",\n"));
    out.push_str("\n  ],\n  \"outputs\": [\n");
    let outputs: Vec<String> = outputs()
        .iter()
        .map(|(name, o)| format!("    {{ \"name\": \"{name}\", \"hex\": \"{}\" }}", hex(&encode_output(o))))
        .collect();
    out.push_str(&outputs.join(",\n"));
    out.push_str("\n  ]\n}\n");
    out
}

/// Keeps `web/tests/fixtures.json` equal to the Rust encoding. Set
/// `DESEN_UPDATE_FIXTURES=1` to rewrite it after a deliberate change.
#[test]
fn web_fixtures_match_the_rust_encoding() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web/tests/fixtures.json");
    let expected = fixtures_json();
    let update = std::env::var_os("DESEN_UPDATE_FIXTURES").is_some();
    match std::fs::read_to_string(&path) {
        Ok(current) if current == expected => {}
        Ok(_) if !update => panic!(
            "{} is stale; rerun with DESEN_UPDATE_FIXTURES=1 and `node crates/desen-shell-web/web/tests/wire.test.mjs`",
            path.display()
        ),
        _ => std::fs::write(&path, expected).unwrap(),
    }
}

#[test]
fn store_requests_append_tag_and_preserve_snapshot_bytes() {
    for operation in [
        StoreOperation::Create,
        StoreOperation::Open,
        StoreOperation::Read,
        StoreOperation::Write,
        StoreOperation::History,
        StoreOperation::Export,
    ] {
        let output = Output::Tick(TickReport {
            requests: vec![ShellRequest::Store {
                id: 300,
                operation,
                store: Some("capability".into()),
                prefix: Some("document.desen".into()),
                revision: Some("head".into()),
                label: Some("Save point".into()),
                files: vec![StoreFile { path: "assets/font.bin".into(), bytes: vec![0, 255, 1] }],
            }],
            ..TickReport::default()
        });
        let bytes = encode_output(&output);
        assert_eq!(bytes[4], 17);
        assert_eq!(decode_output(&bytes), Ok(output));
        for end in 0..bytes.len() {
            assert!(decode_output(&bytes[..end]).is_err());
        }
    }
    let message = Message {
        t: 1.0,
        body: MessageBody::Data(DataReply {
            request: 1,
            part: DataPart::Error { kind: DataErrorKind::Conflict, message: "The head changed.".into() },
        }),
    };
    assert_eq!(decode_message(&encode_message(&message)), Ok(message));
}

mod accessibility;
