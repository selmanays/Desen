//! Candidate placement: apple/tests/native_media_admission.rs, harness=false.
//! Existing PreparedMedia API is used on BASE: malformed sources reach an
//! actual pre-decoder rejection assertion, never a missing-module import.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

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

    fn controls() -> MediaSettings {
        MediaSettings { playing: false, time: None, looping: false, muted: true, volume: 0.0, rate: 1.0 }
    }
    fn request(id: u64, bytes: Vec<u8>) -> MediaOpen {
        MediaOpen {
            id,
            kind: MediaKind::Video,
            settings: controls(),
            source: MediaSource::Content {
                name: "misleading.mp4".into(),
                mime_type: "video/mp4".into(),
                bytes,
            },
        }
    }
    fn rejected(bytes: Vec<u8>, label: &str) {
        if let Ok(selected) = std::env::var("DESEN_MEDIA_REJECTION_CASE")
            && selected != label
        {
            return;
        }
        assert!(
            PreparedMedia::new(request(1, bytes), &Files::new()).is_err(),
            "{label}: untrusted source reached native decoder preparation"
        );
    }
    let original = include_bytes!("fixtures/media.mov").to_vec();
    rejected(
        b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nhttps://outside.invalid/private\n".to_vec(),
        "playlist disguised as mp4",
    );
    rejected(
        b"<?xml version='1.0'?><MPD><BaseURL>file:///private</BaseURL></MPD>".to_vec(),
        "manifest disguised as mp4",
    );
    let mut external = original.clone();
    let entry = external
        .windows(12)
        .position(|b| b == b"\0\0\0\x0calis\0\0\0\x01")
        .ok_or("actual native fixture self-contained dref")?;
    external[entry + 11] = 0;
    rejected(external, "external alias dref flag");
    let mut wrong_reference = original.clone();
    let codec = wrong_reference.windows(4).position(|b| b == b"BGRA").ok_or("actual fixture BGRA sample")?;
    wrong_reference[codec + 10..codec + 12].copy_from_slice(&2u16.to_be_bytes());
    rejected(wrong_reference, "sample uses ungranted data reference index");
    let mut trailing = original.clone();
    trailing.extend_from_slice(b"#EXTM3U\nhttps://outside.invalid/segment\n");
    rejected(trailing, "valid movie followed by another media representation");
    let mut reference_movie = original.clone();
    let at =
        reference_movie.windows(4).position(|b| b == b"tapt").ok_or("actual fixture aperture container")?;
    reference_movie[at..at + 4].copy_from_slice(b"rmra");
    rejected(reference_movie, "QuickTime reference movie atom");
    let mut wav = include_bytes!("fixtures/media.wav").to_vec();
    wav.extend_from_slice(b"url ");
    wav.extend_from_slice(&12u32.to_le_bytes());
    wav.extend_from_slice(b"https://bad/");
    let riff = (wav.len() - 8) as u32;
    wav[4..8].copy_from_slice(&riff.to_le_bytes());
    rejected(wav, "WAVE alternate resource chunk");
    assert!(
        PreparedMedia::new(request(2, original), &Files::new()).is_ok(),
        "real BGRA QuickTime fixture remains admitted"
    );
    assert!(
        PreparedMedia::new(
            request(3, include_bytes!("fixtures/media-legacy-rgb24.mov").to_vec()),
            &Files::new()
        )
        .is_ok()
    );
    assert!(
        PreparedMedia::new(
            MediaOpen { kind: MediaKind::Audio, ..request(4, include_bytes!("fixtures/media.wav").to_vec()) },
            &Files::new()
        )
        .is_ok()
    );
    println!(
        "media-admission: seven actual pre-decoder policy assertions and existing native positive formats"
    );

    if std::env::var_os("DESEN_MEDIA_REJECTION_CASE").is_some() {
        return Ok(());
    }

    // This repository-owned H264 movie contains a real encoded red frame.
    // An operator may select another actual codec fixture explicitly.
    let path =
        std::env::var_os("DESEN_MEDIA_MP4_FIXTURE").map(std::path::PathBuf::from).unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../desen-shell/tests/fixtures/media-h264.mp4")
        });
    let mut files = Files::new();
    let file = files
        .record(std::path::Path::new(&path), Some("application/octet-stream".into()))
        .map_err(|e| e.0)?;
    let mut client = MediaClient::new().map_err(|e| e.to_string())?;
    client
        .open(
            MediaOpen {
                id: 10,
                kind: MediaKind::Video,
                source: MediaSource::File(file),
                settings: controls(),
            },
            &files,
        )
        .map_err(|e| e.to_string())?;
    let started = Instant::now();
    let mut ready = false;
    let mut first_frame = false;
    while !ready || !first_frame {
        let poll = client.poll();
        for reply in poll.data {
            assert!(reply.current());
            if let DataPart::Update { value: ReplyValue::Record(fields) } = reply.data.part {
                for (name, value) in fields {
                    if name == "status"
                        && let ReplyValue::Text(status) = value
                    {
                        assert_ne!(status, "error");
                        ready |= status == "ready";
                    }
                }
            }
        }
        for frame in poll.frames {
            assert_eq!((frame.image.width, frame.image.height), (16, 16));
            assert_eq!(frame.image.pixels.len(), 16 * 16 * 4);
            let center = &frame.image.pixels[(8 * 16 + 8) * 4..][..4];
            assert!(
                center[0] > 190 && center[1] < 60 && center[2] < 60 && center[3] == 255,
                "actual H264 first frame must decode the authored red sample"
            );
            first_frame = true;
        }
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "real MP4 did not become paused-ready with a decoded frame"
        );
        autoreleasepool(|| {
            let run_loop = NSRunLoop::main().unwrap();
            let date = NSDate::from_now(0.01).unwrap();
            // SAFETY: main-thread SDK run-loop/date are live for this bounded native wait.
            unsafe {
                send::<_, ()>(run_loop.as_object(), sel!(c"runUntilDate:"), (date.as_object(),));
            }
        });
    }
    assert_eq!(client.observed(10).ok_or("live native media observation")?.reference_restrictions, 0xffff);
    client.close_all();
    println!(
        "media-admission: real local H264 MP4 accepted, decoded pixels observed, native ForbidAll retained"
    );
    Ok(())
}
#[cfg(not(target_vendor = "apple"))]
fn main() {
    panic!("this is actual AVFoundation acceptance, not a non-Apple PASS");
}
