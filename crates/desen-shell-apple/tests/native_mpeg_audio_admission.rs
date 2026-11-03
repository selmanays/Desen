//! Existing PreparedMedia/MediaClient public API; harness=false.
//! Generated MPEG Layer III silence is a decoder control, not claimed played
//! until Root runs this actual platform test and records native observations.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]
static REJECTION_CHECKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(target_vendor = "apple")]
fn main() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::{
        foundation::{NSDate, NSRunLoop},
        media::{MediaClient, PreparedMedia},
        objc::{Message, autoreleasepool, sel, send},
    };
    use desen_shell_native::files::Files;
    use std::time::{Duration, Instant};
    fn settings() -> MediaSettings {
        MediaSettings { playing: false, time: None, looping: false, muted: true, volume: 0.0, rate: 1.0 }
    }
    fn open(id: u64, bytes: Vec<u8>) -> MediaOpen {
        MediaOpen {
            id,
            kind: MediaKind::Audio,
            settings: settings(),
            source: MediaSource::Content {
                name: "not-a-format-hint.bin".into(),
                mime_type: "application/octet-stream".into(),
                bytes,
            },
        }
    }
    fn frames() -> Vec<u8> {
        let mut bytes = Vec::new();
        for _ in 0..8 {
            let mut frame = vec![0; 417];
            frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0]);
            bytes.extend(frame);
        }
        bytes
    }
    fn tag(payload: &[u8]) -> Vec<u8> {
        let n = payload.len();
        let mut out = b"ID3\x04\0\0".to_vec();
        out.extend([(n >> 21) as u8 & 127, (n >> 14) as u8 & 127, (n >> 7) as u8 & 127, n as u8 & 127]);
        out.extend_from_slice(payload);
        out
    }
    fn rejected(bytes: Vec<u8>, label: &str) {
        if std::env::var("DESEN_MEDIA_REJECTION_CASE").is_ok_and(|selected| selected != label) {
            return;
        }
        REJECTION_CHECKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        assert!(
            PreparedMedia::new(open(1, bytes), &Files::new()).is_err(),
            "{label}: structurally invalid/referential input reached the native decoder"
        );
    }
    rejected(b"#EXTM3U\nhttps://ungranted.invalid/private\n".to_vec(), "playlist");
    let mut b = tag(&[]);
    b[9] = 100;
    b.extend(frames());
    b.truncate(15);
    rejected(b, "tag extent beyond actual source");
    let mut b = frames();
    b[2] = 0xfc;
    rejected(b, "reserved sample rate and bitrate");
    let mut b = frames();
    b[1] = 0xeb;
    rejected(b, "reserved MPEG version");
    let mut b = frames();
    b[1] = 0xf9;
    rejected(b, "reserved layer");
    let mut b = frames();
    b.pop();
    rejected(b, "truncated last encoded frame");
    let mut b = frames();
    b.extend_from_slice(b"#EXTM3U\nhttps://ungranted.invalid/private\n");
    rejected(b, "valid MP3 followed by a different representation");
    let mut b = frames();
    b[4] = 0xff;
    b[5] = 0x80;
    rejected(b, "first frame depends on absent reservoir");
    let mut b = frames();
    b[417] = 0;
    rejected(b, "lost actual next-frame boundary");
    let mut b = tag(&[]);
    b[5] = 0x10;
    b.extend_from_slice(b"3DI\x04\0\x10\0\0\0\x01");
    b.extend(frames());
    rejected(b, "footer disagrees with original tag header");
    if let Ok(selected) = std::env::var("DESEN_MEDIA_REJECTION_CASE") {
        assert_eq!(
            REJECTION_CHECKS.load(std::sync::atomic::Ordering::Relaxed),
            1,
            "unknown selected rejection: {selected}"
        );
        println!("selected pre-decoder rejection passed: {selected}");
        return Ok(());
    }
    println!("mpeg-admission: ten actual pre-decoder rejection assertions");

    // Metadata is deliberately not passed to the platform decoder. It may
    // contain link-like text, but cannot grant any fetch or file access.
    let payload = b"WXXX\0\0\0\x24\0\0\0\0https://ungranted.invalid/private";
    let mut tagged = tag(payload);
    tagged.extend(frames());
    let mut tail = [0; 128];
    tail[..3].copy_from_slice(b"TAG");
    tagged.extend(tail);
    assert!(
        PreparedMedia::new(open(2, tagged.clone()), &Files::new()).is_ok(),
        "MP3 structure is recognized from bytes, without a MIME/name hint"
    );
    let mut client = MediaClient::new().map_err(|error| error.to_string())?;
    client.open(open(2, tagged), &Files::new()).map_err(|error| error.to_string())?;
    let start = Instant::now();
    let mut ready = false;
    while !ready {
        for reply in client.poll().data {
            assert!(reply.current());
            if let DataPart::Update { value: ReplyValue::Record(fields) } = reply.data.part {
                for (name, value) in fields {
                    if name == "status"
                        && let ReplyValue::Text(status) = value
                    {
                        assert_ne!(
                            status, "error",
                            "actual platform MP3 decoder rejected the structural control"
                        );
                        ready |= status == "ready";
                    }
                }
            }
        }
        assert!(start.elapsed() < Duration::from_secs(15), "actual MP3 never became paused-ready");
        autoreleasepool(|| {
            let loop_ = NSRunLoop::main().unwrap();
            let date = NSDate::from_now(0.01).unwrap();
            // SAFETY: live main-thread run-loop/date implement this bounded SDK wait.
            unsafe {
                send::<_, ()>(loop_.as_object(), sel!(c"runUntilDate:"), (date.as_object(),));
            }
        });
    }
    assert_eq!(client.observed(2).ok_or("actual MP3 observation")?.reference_restrictions, 0xffff);
    client.close_all();
    println!("mpeg-admission: generated Layer III control actually paused-ready; ForbidAll retained");
    Ok(())
}
#[cfg(not(target_vendor = "apple"))]
fn main() {
    panic!("actual Apple decoder acceptance is unavailable, never a platformless PASS");
}
