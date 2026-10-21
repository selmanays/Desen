//! The macOS path shows what the web shell shows. The playground's first
//! frame at 640 × 400 points, density 1 and 2, goes through both:
//! - macOS: the session (load, launch from fixed readings, tick), then the
//!   image the layer would be given;
//! - web: `desen_shell_web::shell::Shell` with the same archive, the same
//!   launch and the same times.
//!
//! The macOS image is premultiplied (Quartz takes it so); un-premultiplied
//! it must equal the web shell's straight-alpha pixels byte for byte.

// Test helpers outside `#[test]` functions may unwrap.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use desen_core::engine::Engine;
use desen_frame::{ColorScheme, Contrast, Direction, Insets, Launch, Message, MessageBody, Size, Viewport};
use desen_render_cpu::Renderer;
use desen_shell::pixels::unpremultiply;
use desen_shell_macos::frame_bytes::FrameImage;
use desen_shell_macos::runtime::environment::Readings;
use desen_shell_macos::runtime::load::Archives;
use desen_shell_macos::runtime::session::Session;
use desen_shell_macos::runtime::storage::DataDir;
use desen_shell_macos::runtime::{DEVICE, TEXT_SCALE};
use desen_shell_web::shell::Shell;
use desen_shell_web::wire::{Output, decode_output};
#[path = "support/cloud.rs"]
mod cloud;

const SEED: u64 = 0x5eed;

fn archive() -> Vec<u8> {
    let dir = std::env::var_os("DESEN_APP_TEST_SOURCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../project/desen.package"));
    desen_core::base::archive::archive_folder(&dir).unwrap().to_bytes()
}

fn readings(density: f64) -> Readings {
    Readings {
        device: DEVICE,
        viewport: Viewport {
            width: 640.0,
            height: 400.0,
            safe_area: Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
        },
        density,
        color_scheme: ColorScheme::Light,
        locale: "en-US".into(),
        direction: Direction::Ltr,
        time_zone: "Europe/Istanbul".into(),
        text_scale: TEXT_SCALE,
        reduced_motion: false,
        reduced_transparency: false,
        contrast: Contrast::Standard,
        window_focused: true,
        fullscreen: false,
        suspended: false,
    }
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn mac_image(density: f64) -> FrameImage {
    let data =
        TempDir(std::env::temp_dir().join(format!("desen-macos-pixels-{density}-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&data.0);
    let chosen = archive();
    let bindings = cloud::bindings(&chosen);
    let mut cloud = bindings.as_ref().map(|_| cloud::Cloud::anonymous());
    let archives = Archives { given: Some(chosen), bundled: None, build: None, app: None };
    let mut session = Session::open_with_bindings(1.0, archives, DataDir::new(data.0.clone()), bindings);
    session.set_readings(2.0, readings(density));
    assert!(session.launch(2.0, SEED));
    let mut t = 3.0;
    let ticked = loop {
        let ticked = session.tick(t);
        assert!(ticked.frame.is_some(), "the first frame");
        let replies = cloud.as_mut().map_or_else(Vec::new, |cloud| {
            ticked
                .requests
                .iter()
                .flat_map(|request| match request {
                    desen_shell::host::ShellRequest::Http(request) => cloud.respond(request),
                    _ => Vec::new(),
                })
                .collect::<Vec<_>>()
        });
        if replies.is_empty() {
            break ticked;
        }
        for response in replies {
            t += 1.0;
            session.response(t, response);
        }
        t += 16.0;
        assert!(t < 300.0, "the fixture API settles");
    };
    assert!(session.take_problems().is_empty());
    FrameImage::new(session.pixels(), session.frame_size(), ticked.density).expect("an image")
}

fn web_pixels(density: f64) -> (Size, Vec<u8>) {
    let mut shell = Shell::new(Box::new(Engine::new()), Box::new(Renderer::new()), Box::new(Renderer::new()));
    let chosen = archive();
    let bindings = cloud::bindings(&chosen);
    let mut cloud = bindings.as_ref().map(|_| cloud::Cloud::anonymous());
    let load = Message {
        t: 1.0,
        body: MessageBody::Load(desen_frame::Load { archive: chosen, hash: None, bindings }),
    };
    let Output::Load(result) = decode_output(shell.send(load)).unwrap() else { panic!("a load result") };
    assert!(result.ok);
    // The launch the session builds: the readings' environment, no stored
    // values, no deep link, no cursors.
    let launch = Launch {
        seed: SEED,
        environment: readings(density).values(),
        storage: Vec::new(),
        deep_link: None,
        cursors: Vec::new(),
    };
    shell.send(Message { t: 2.0, body: MessageBody::Launch(launch) });
    let mut t = 3.0;
    loop {
        let Output::Tick(report) = decode_output(shell.tick(t)).unwrap() else { panic!("a tick") };
        assert!(report.frame.is_some());
        let replies = cloud.as_mut().map_or_else(Vec::new, |cloud| {
            report
                .requests
                .iter()
                .flat_map(|request| match request {
                    desen_shell::host::ShellRequest::Http(request) => cloud.respond(request),
                    _ => Vec::new(),
                })
                .collect::<Vec<_>>()
        });
        if replies.is_empty() {
            break;
        }
        for response in replies {
            t += 1.0;
            shell.send(Message { t, body: MessageBody::Response(response) });
        }
        t += 16.0;
        assert!(t < 300.0, "the fixture API settles");
    }
    (shell.size(), shell.pixels().to_vec())
}

fn compare(density: f64) {
    let mac = mac_image(density);
    let (size, web) = web_pixels(density);
    let expected = ((640.0 * density) as usize, (400.0 * density) as usize);
    assert_eq!((mac.width, mac.height), expected);
    assert_eq!((size.width as usize, size.height as usize), expected);
    assert_eq!(mac.scale, density);
    let straight: Vec<u8> =
        mac.bytes.chunks_exact(4).flat_map(|p| unpremultiply([p[0], p[1], p[2], p[3]])).collect();
    assert_eq!(straight.len(), web.len());
    let first_difference = straight.iter().zip(&web).position(|(a, b)| a != b);
    assert_eq!(first_difference, None, "the images differ at byte {first_difference:?}");
    assert!(web.chunks_exact(4).any(|p| p[..3] != web[..3]), "a frame with content, not one colour");
}

#[test]
fn the_first_frame_matches_the_web_shell_at_density_1() {
    compare(1.0);
}

#[test]
fn the_first_frame_matches_the_web_shell_at_density_2() {
    compare(2.0);
}
