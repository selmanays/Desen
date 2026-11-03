//! Existing PreparedMedia/MediaClient API; harness=false, actual Apple only.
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
    fn crc8(bytes: &[u8]) -> u8 {
        let mut crc = 0u8;
        for byte in bytes {
            crc ^= *byte;
            for _ in 0..8 {
                crc = (crc << 1) ^ if crc & 128 != 0 { 7 } else { 0 };
            }
        }
        crc
    }
    fn crc16(bytes: &[u8]) -> u16 {
        let mut crc = 0u16;
        for byte in bytes {
            crc ^= u16::from(*byte) << 8;
            for _ in 0..8 {
                crc = (crc << 1) ^ if crc & 32768 != 0 { 0x8005 } else { 0 };
            }
        }
        crc
    }
    fn fixture() -> Vec<u8> {
        let mut out = b"fLaC\x80\0\0\x22".to_vec();
        let mut info = [0; 34];
        info[..2].copy_from_slice(&16u16.to_be_bytes());
        info[2..4].copy_from_slice(&16u16.to_be_bytes());
        let config = (48_000u64 << 44) | (15u64 << 36) | 16;
        info[10..18].copy_from_slice(&config.to_be_bytes());
        out.extend(info);
        let mut frame = vec![255, 248, 0x6a, 8, 0, 15];
        frame.push(crc8(&frame));
        frame.extend([0, 0, 0]);
        let crc = crc16(&frame);
        frame.extend(crc.to_be_bytes());
        out.extend(frame);
        out
    }
    fn extra(kind: u8, payload: &[u8]) -> Vec<u8> {
        let original = fixture();
        let mut out = original[..42].to_vec();
        out[4] &= 127;
        out.push(128 | kind);
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes()[1..]);
        out.extend_from_slice(payload);
        out.extend_from_slice(&original[42..]);
        out
    }
    // A separately verified platform-playable control. The original tiny
    // fixture and every pre-decoder rejection below remain unchanged.
    fn positive_fixture() -> Vec<u8> {
        let mut out = fixture();
        out[8..10].copy_from_slice(&256u16.to_be_bytes());
        out[10..12].copy_from_slice(&256u16.to_be_bytes());
        let config = (48_000u64 << 44) | (15u64 << 36) | 256;
        out[18..26].copy_from_slice(&config.to_be_bytes());
        out[47] = 255;
        let header_crc = crc8(&out[42..48]);
        out[48] = header_crc;
        let frame_crc = crc16(&out[42..52]);
        out[52..54].copy_from_slice(&frame_crc.to_be_bytes());
        out
    }
    fn extra_from(original: &[u8], kind: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = original[..42].to_vec();
        out[4] &= 127;
        out.push(128 | kind);
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes()[1..]);
        out.extend_from_slice(payload);
        out.extend_from_slice(&original[42..]);
        out
    }
    fn settings() -> MediaSettings {
        MediaSettings { playing: false, time: None, looping: false, muted: true, volume: 0.0, rate: 1.0 }
    }
    fn request(id: u64, bytes: Vec<u8>) -> MediaOpen {
        MediaOpen {
            id,
            kind: MediaKind::Audio,
            source: MediaSource::Content {
                name: "not-a-format-hint.bin".into(),
                mime_type: "application/octet-stream".into(),
                bytes,
            },
            settings: settings(),
        }
    }
    fn rejected(bytes: Vec<u8>, label: &str) {
        if std::env::var("DESEN_MEDIA_REJECTION_CASE").is_ok_and(|selected| selected != label) {
            return;
        }
        REJECTION_CHECKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        assert!(
            PreparedMedia::new(request(1, bytes), &Files::new()).is_err(),
            "{label}: malformed metadata/foreign representation reached native decoder preparation"
        );
    }
    let mut b = fixture();
    b[7] = 33;
    rejected(b, "STREAMINFO length");
    let mut b = fixture();
    b[4] = 0x81;
    rejected(b, "first metadata is not STREAMINFO");
    let mut b = fixture();
    b[8..10].copy_from_slice(&15u16.to_be_bytes());
    rejected(b, "forbidden minimum block");
    let mut b = fixture();
    b[10..12].copy_from_slice(&15u16.to_be_bytes());
    rejected(b, "maximum less than minimum");
    let mut b = fixture();
    b[18..21].fill(0);
    rejected(b, "zero sample rate for audio");
    let mut b = fixture();
    b[20] &= 0xf0;
    b[21] &= 0x0f;
    rejected(b, "bit depth below four");
    let original = fixture();
    rejected(extra(0, &original[8..42]), "duplicate STREAMINFO");
    rejected(extra(127, &[]), "forbidden metadata type");
    let mut b = fixture();
    b[4] &= 127;
    b.truncate(42);
    b.extend_from_slice(b"#EXTM3U\nNONE\n");
    rejected(b, "playlist hidden behind missing last-block bit");
    let mut b = fixture();
    b[42..].fill(0);
    rejected(b, "no first FLAC audio header");
    let mut b = fixture();
    b[48] ^= 1;
    rejected(b, "first audio header CRC");
    rejected(extra(6, &[0; 3]), "PICTURE internal extent");
    if let Ok(selected) = std::env::var("DESEN_MEDIA_REJECTION_CASE") {
        assert_eq!(
            REJECTION_CHECKS.load(std::sync::atomic::Ordering::Relaxed),
            1,
            "unknown selected rejection: {selected}"
        );
        println!("selected pre-decoder rejection passed: {selected}");
        return Ok(());
    }
    println!("flac-admission: twelve old-public pre-decoder policy assertions");

    let uri = b"https://ungranted.invalid/cover";
    let mut picture = 3u32.to_be_bytes().to_vec();
    picture.extend(3u32.to_be_bytes());
    picture.extend(b"-->");
    picture.extend(0u32.to_be_bytes());
    picture.extend([0; 16]);
    picture.extend((uri.len() as u32).to_be_bytes());
    picture.extend(uri);
    let bytes = extra_from(&positive_fixture(), 6, &picture);
    assert!(
        PreparedMedia::new(request(2, bytes.clone()), &Files::new()).is_ok(),
        "safe normalized source strips URI-bearing metadata without dropping actual audio"
    );
    let mut client = MediaClient::new().map_err(|e| e.to_string())?;
    client.open(request(2, bytes), &Files::new()).map_err(|e| e.to_string())?;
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
                        assert_ne!(status, "error", "actual platform rejected the generated FLAC control");
                        ready |= status == "ready";
                    }
                }
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "generated FLAC did not become actually paused-ready"
        );
        autoreleasepool(|| {
            let loop_ = NSRunLoop::main().unwrap();
            let date = NSDate::from_now(0.01).unwrap();
            // SAFETY: live main-thread SDK run-loop/date perform this bounded wait.
            unsafe {
                send::<_, ()>(loop_.as_object(), sel!(c"runUntilDate:"), (date.as_object(),));
            }
        });
    }
    assert_eq!(client.observed(2).ok_or("actual FLAC observation")?.reference_restrictions, 0xffff);
    client.close_all();
    println!("flac-admission: actual generated constant-subframe control paused-ready; ForbidAll retained");
    Ok(())
}
#[cfg(not(target_vendor = "apple"))]
fn main() {
    panic!("actual FLAC platform decoder control unavailable; never a platformless PASS");
}
