//! Main-thread real AVFoundation acceptance. No window, network, fake
//! decoder, synthetic success or source pixels substituted for decoded ones.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]
#[cfg(target_vendor = "apple")]
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_initWeak(
        location: *mut *mut desen_shell_apple::platform::ffi::Object,
        object: *mut desen_shell_apple::platform::ffi::Object,
    ) -> *mut desen_shell_apple::platform::ffi::Object;
    fn objc_loadWeakRetained(
        location: *mut *mut desen_shell_apple::platform::ffi::Object,
    ) -> *mut desen_shell_apple::platform::ffi::Object;
    fn objc_destroyWeak(location: *mut *mut desen_shell_apple::platform::ffi::Object);
}

#[cfg(target_vendor = "apple")]
fn main() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::ffi::Object;
    use desen_shell_apple::platform::{
        foundation::{NSDate, NSRunLoop},
        media::{MediaClient, MediaReply, Poll},
        objc::{ClassRef, Id, Message, autoreleasepool, sel, send},
    };
    use desen_shell_native::files::Files;
    use std::path::Path;
    use std::time::{Duration, Instant};
    fn spin() {
        autoreleasepool(|| {
            let run_loop = NSRunLoop::main().unwrap();
            let date = NSDate::from_now(0.01).unwrap();
            unsafe {
                send::<_, ()>(run_loop.as_object(), sel!(c"runUntilDate:"), (date.as_object(),));
            }
        });
    }
    fn status(reply: &MediaReply) -> Option<&str> {
        let DataPart::Update { value: ReplyValue::Record(fields) } = &reply.data.part else { return None };
        fields.iter().find_map(|(k, v)| {
            if k == "status" {
                if let ReplyValue::Text(s) = v { Some(s.as_str()) } else { None }
            } else {
                None
            }
        })
    }
    fn wait(client: &mut MediaClient, mut accepts: impl FnMut(&Poll) -> bool) -> Poll {
        let began = Instant::now();
        let mut last_status = None;
        loop {
            let poll = autoreleasepool(|| client.poll());
            if let Some(value) = poll.data.iter().filter_map(status).next_back() {
                last_status = Some(value.to_owned());
            }
            for frame in &poll.frames {
                println!(
                    "native video frame: presentation_ms={}, size={}x{}",
                    frame.presentation_ms, frame.image.width, frame.image.height
                );
            }
            assert!(poll.data.iter().all(MediaReply::current), "client returned stale native facts");
            if accepts(&poll) {
                return poll;
            }
            if began.elapsed() >= Duration::from_secs(15) {
                println!(
                    "native video wait origin: last_status={last_status:?}, observed={:?}",
                    client.observed(102)
                );
            }
            assert!(
                began.elapsed() < Duration::from_secs(15),
                "real native media did not reach the required state"
            );
            spin();
        }
    }
    struct WeakMark(Box<std::cell::Cell<*mut Object>>);
    impl WeakMark {
        fn as_ptr(&self) -> *mut *mut Object {
            self.0.as_ptr()
        }
    }
    impl Drop for WeakMark {
        fn drop(&mut self) {
            // SAFETY: this is the initialized stable weak slot; unregister
            // it before its Box storage is freed.
            unsafe { objc_destroyWeak(self.as_ptr()) };
        }
    }
    struct WeakObjects(Vec<WeakMark>);
    impl WeakObjects {
        fn alive(&self) -> Vec<usize> {
            self.0
                .iter()
                .enumerate()
                .filter_map(|(index, slot)| {
                    // SAFETY: each stable Box slot was initialized once by
                    // objc_initWeak and remains registered until our Drop.
                    let object = unsafe { objc_loadWeakRetained(slot.as_ptr()) };
                    // SAFETY: loadWeakRetained returned nil or exactly one
                    // +1 receipt. Drop it now, before any run-loop wait.
                    let owner = unsafe { Id::<Object>::from_owned(object) }?;
                    drop(owner);
                    Some(index)
                })
                .collect()
        }
    }
    fn weak(objects: Vec<*mut Object>) -> WeakObjects {
        let mut slots = Vec::with_capacity(objects.len());
        for object in objects {
            let slot = Box::new(std::cell::Cell::new(std::ptr::null_mut()));
            // SAFETY: a fresh stable slot and an actual live native object
            // retained by MediaClient or the control owner below.
            let recorded = unsafe { objc_initWeak(slot.as_ptr(), object) };
            assert_eq!(recorded, object, "record the exact live native object");
            slots.push(WeakMark(slot));
        }
        WeakObjects(slots)
    }
    fn wait_released(table: &WeakObjects) {
        let began = Instant::now();
        loop {
            let alive = table.alive();
            let count = alive.len();
            if count == 0 {
                return;
            }
            if began.elapsed() >= Duration::from_secs(15) {
                println!("native retained object indices: {alive:?}");
            }
            assert!(
                began.elapsed() < Duration::from_secs(15),
                "native media objects remain retained after close: {count}"
            );
            spin();
        }
    }
    fn settings() -> MediaSettings {
        MediaSettings { playing: false, time: None, looping: false, muted: true, volume: 0.0, rate: 1.0 }
    }
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut files = Files::new();
    let audio = files.record(&fixture.join("media.wav"), Some("audio/wav".into())).map_err(|e| e.0)?;
    let video = files.record(&fixture.join("media.mov"), Some("video/quicktime".into())).map_err(|e| e.0)?;
    autoreleasepool(|| -> Result<(), String> {
        MediaClient::check_platform()?;
        // Prove the observer does not itself hold an autoreleased owner in
        // this enclosing pool. No wait or media lifecycle is involved.
        let object_class = ClassRef::get(c"NSObject").map_err(|error| error.to_string())?;
        // SAFETY: NSObject +new returns one owned object; the exact +1 is
        // adopted and explicitly dropped after its weak liveness check.
        let object: Id<Object> = unsafe { Id::from_owned(send(object_class.as_object(), sel!(c"new"), ())) }
            .ok_or("native weak observation control")?;
        let control = weak(vec![object.as_ptr()]);
        assert_eq!(control.alive(), [0], "the observer sees the actual live control object");
        drop(object);
        assert!(control.alive().is_empty(), "weak observation must not retain its control object");
        let mut client = MediaClient::new().map_err(|e| e.to_string())?;
        let mut controls = settings();
        client
            .open(
                MediaOpen {
                    id: 101,
                    kind: MediaKind::Audio,
                    source: MediaSource::File(audio.clone()),
                    settings: controls,
                },
                &files,
            )
            .map_err(|e| e.to_string())?;
        let ready = wait(&mut client, |poll| poll.data.iter().any(|reply| status(reply) == Some("ready")));
        let stale = ready.data.into_iter().find(|reply| status(reply) == Some("ready")).unwrap();
        let observed = client.observed(101).unwrap();
        assert_eq!(observed.reference_restrictions, 0xffff);
        assert_eq!(
            (observed.rate, observed.volume, observed.muted, observed.item_status),
            (0.0, 0.0, true, 1)
        );
        controls.time = Some(150.0);
        controls.volume = 0.25;
        controls.rate = 1.5;
        client.update(101, controls).map_err(|e| e.to_string())?;
        assert!(!stale.current(), "an actual control revision invalidates prior facts");
        wait(&mut client, |poll| poll.data.iter().any(|reply| status(reply) == Some("ready")));
        assert_eq!(client.observed(101).unwrap().time_ms, Some(150.0));
        let frozen = client.observed(101).unwrap().time_ms;
        for _ in 0..5 {
            spin();
        }
        assert_eq!(
            client.observed(101).unwrap().time_ms,
            frozen,
            "pause preserves the actual native timebase"
        );
        controls.playing = true;
        controls.time = None;
        controls.rate = 2.0;
        client.update(101, controls).map_err(|e| e.to_string())?;
        wait(&mut client, |poll| poll.data.iter().any(|reply| status(reply) == Some("playing")));
        let observed = client.observed(101).unwrap();
        assert_eq!((observed.rate, observed.volume, observed.muted), (2.0, 0.25, true));
        wait(&mut client, |poll| {
            poll.data.iter().any(|reply| {
                let DataPart::Update { value: ReplyValue::Record(fields) } = &reply.data.part else {
                    return false;
                };
                fields.iter().any(|(key, value)| {
                    key == "time" && matches!(value,ReplyValue::Number(time)if *time>150.0)
                })
            })
        });
        controls.playing = false;
        controls.time = Some(250.0);
        client.update(101, controls).map_err(|e| e.to_string())?;
        controls.time = Some(700.0);
        client.update(101, controls).map_err(|e| e.to_string())?;
        wait(&mut client, |poll| poll.data.iter().any(|reply| status(reply) == Some("ready")));
        assert_eq!(
            client.observed(101).unwrap().time_ms,
            Some(700.0),
            "the later actual seek wins over its cancelled predecessor"
        );
        controls.time = Some(950.0);
        controls.playing = true;
        controls.rate = 4.0;
        client.update(101, controls).map_err(|e| e.to_string())?;
        wait(&mut client, |poll| poll.data.iter().any(|reply| status(reply) == Some("ended")));
        assert_eq!(client.observed(101).unwrap().rate, 0.0, "real item-end action paused the player");
        controls.time = None;
        controls.playing = false;
        client.update(101, controls).map_err(|e| e.to_string())?;
        controls.playing = true;
        client.update(101, controls).map_err(|e| e.to_string())?;
        wait(&mut client, |poll| poll.data.iter().any(|reply| status(reply) == Some("playing")));
        assert!(
            client.observed(101).unwrap().time_ms.is_some_and(|time| time < 1000.0),
            "false-to-true restarts an ended item"
        );
        controls.time = Some(950.0);
        controls.looping = true;
        client.update(101, controls).map_err(|e| e.to_string())?;
        let before = client.observed(101).unwrap().end_receipts;
        let began = Instant::now();
        while client.observed(101).unwrap().end_receipts == before {
            let poll = autoreleasepool(|| client.poll());
            assert!(
                poll.data.iter().all(|reply| status(reply) != Some("ended")),
                "looping never reports ended"
            );
            assert!(began.elapsed() < Duration::from_secs(15), "no actual loop endpoint notification");
            spin();
        }
        wait(&mut client, |poll| {
            assert!(poll.data.iter().all(|reply| status(reply) != Some("ended")));
            poll.data.iter().any(|reply| status(reply) == Some("playing"))
        });
        let table = weak(client.native_objects(101));
        client.close(101);
        assert!(client.poll().data.is_empty());
        wait_released(&table);
        let mut video_controls = settings();
        video_controls.time = Some(200.0);
        client
            .open(
                MediaOpen {
                    id: 102,
                    kind: MediaKind::Video,
                    source: MediaSource::File(video.clone()),
                    settings: video_controls,
                },
                &files,
            )
            .map_err(|e| e.to_string())?;
        let mut poll =
            wait(&mut client, |poll| poll.frames.iter().any(|frame| frame.presentation_ms == 200.0));
        let decoded = poll.frames.pop().unwrap();
        assert!(decoded.current());
        assert_eq!((decoded.image.width, decoded.image.height), (4, 4));
        assert_eq!(
            decoded.image.pixels,
            [0, 0, 255, 255].repeat(16),
            "real AVFoundation decoded the authored blue sample"
        );
        // The source is a real protocol Frame fixture; all pixels come from
        // the native decoder above. No mock core/decoder is used as evidence.
        let mut root = Layer::plain(1001);
        root.parts.push(Part {
            id: 1002,
            kind: PartKind::Image(ImagePart {
                image: 102,
                source: Rect::new(0.0, 0.0, 4.0, 4.0),
                dest: Rect::new(0.0, 0.0, 4.0, 4.0),
                sampling: Sampling::Smooth,
                addressing: desen_frame::ImageAddress::Clamp,
            }),
        });
        let scene = Frame {
            size: Size { width: 4, height: 4 },
            root,
            resources: Resources {
                add: vec![Resource::Media(MediaResource { id: 102, width: 4, height: 4 })],
                remove: vec![],
            },
            damage: vec![Rect::new(0.0, 0.0, 4.0, 4.0)],
        };
        let mut renderer = desen_render_cpu::Renderer::new();
        let mut target = vec![0u8; 64];
        renderer.render(&scene, &mut target).map_err(|e| e.to_string())?;
        let report = renderer
            .render_media(&scene, decoded.image.clone(), &mut target)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(target, [0, 0, 255, 255].repeat(16));
        assert!(!report.skipped.contains(desen_render_cpu::Skipped::IMAGE));
        let table = weak(client.native_objects(102));
        client.close(102);
        assert!(!decoded.current());
        wait_released(&table);
        // Close before composition/readiness; late real callbacks must not
        // revive the owner, emit an input or present an acquired video frame.
        client
            .open(
                MediaOpen {
                    id: 103,
                    kind: MediaKind::Video,
                    source: MediaSource::File(video.clone()),
                    settings: settings(),
                },
                &files,
            )
            .map_err(|e| e.to_string())?;
        let table = weak(client.native_objects(103));
        client.close(103);
        for _ in 0..5 {
            spin();
            let poll = client.poll();
            assert!(poll.data.is_empty() && poll.frames.is_empty());
        }
        wait_released(&table);
        let mut forged = audio.clone();
        forged.name = "changed.wav".into();
        assert!(
            client
                .open(
                    MediaOpen {
                        id: 104,
                        kind: MediaKind::Audio,
                        source: MediaSource::File(forged),
                        settings: settings()
                    },
                    &files
                )
                .is_err(),
            "native file metadata cannot forge a held grant"
        );
        let rejected = client.open(
            MediaOpen {
                id: 105,
                kind: MediaKind::Audio,
                source: MediaSource::Content {
                    name: "broken.wav".into(),
                    mime_type: "audio/wav".into(),
                    bytes: b"not a media file".to_vec(),
                },
                settings: settings(),
            },
            &files,
        );
        assert!(rejected.is_err(), "malformed bytes must be rejected before native decoder allocation");
        assert!(client.native_objects(105).is_empty(), "rejected bytes must not allocate a native decoder");
        assert!(client.observed(105).is_none(), "a rejected open has no live decoder observation");
        assert!(client.poll().data.is_empty(), "the shell reports the open error; no decoder owns a reply");
        client.close_all();
        assert!(client.poll().data.is_empty());
        assert!(
            client
                .open(
                    MediaOpen {
                        id: 106,
                        kind: MediaKind::Audio,
                        source: MediaSource::File(audio.clone()),
                        settings: settings()
                    },
                    &files
                )
                .is_err()
        );
        println!("native_media: actual AVFoundation lifecycle and decoded-frame checks completed");
        Ok(())
    })
}
#[cfg(not(target_vendor = "apple"))]
fn main() -> Result<(), String> {
    Err("native_media requires an actual Apple platform".into())
}
