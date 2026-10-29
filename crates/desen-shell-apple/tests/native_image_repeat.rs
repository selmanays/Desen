#![cfg(target_os = "macos")]

type TestResult<T> = Result<T, String>;

fn render_frames(frames: &[desen_frame::Frame]) -> TestResult<Vec<Vec<u8>>> {
    let mut renderer = desen_shell_apple::platform::metal::MetalRenderer::new()
        .map_err(|error| format!("actual Metal device: {error:?}"))?;
    frames
        .iter()
        .map(|frame| renderer.render(frame).map_err(|error| format!("actual native submission: {error:?}")))
        .collect()
}
// Existing Engine archive/input/Frame API; no new addressing API in test bodies.
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_frame::*;
fn tick(engine: &mut Engine, t: f64) -> TestResult<TickOutput> {
    let Reply::Tick(out) = engine.send(Message { t, body: MessageBody::Tick }) else {
        return Err("expected an actual Tick reply".to_string());
    };
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    Ok(*out)
}
fn scene(
    width: f64,
    viewport: u32,
    alignment: &str,
    properties: &str,
    exit: bool,
) -> TestResult<(Engine, TickOutput)> {
    let motion = if exit {
        "    existence.mounted: $shown\n    motion.transition.exit.to: { geometry.size.width: 2 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n"
    } else {
        ""
    };
    let source = format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: {viewport}\n  geometry.size.height: 3\n  state.local: {{ $shown = true }}\n  interaction.keyboard.key(\"x\"): set $shown = false\n\n  thing box\n    geometry.size.width: {width}\n    geometry.size.height: 1\n    appearance.fill.image: pattern\n    appearance.fill.image.fit: tile\n    appearance.fill.image.alignment: {alignment}\n{motion}{properties}"
    );
    let archive=Archive::from_entries(vec![Entry{path:"package.dsn".into(),bytes:b"desen 1\n\npackage test/image-repeat\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n".to_vec()},Entry{path:"pages/app.dsn".into(),bytes:source.into_bytes()},Entry{path:"assets/images/pattern.png".into(),bytes:PNG.to_vec()}]).map_err(|error| format!("actual fixture archive: {error:?}"))?.to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        return Err("expected an actual Load reply".to_string());
    };
    assert!(load.ok && load.diagnostics.is_empty(), "{:?}", load.diagnostics);
    let mut environment = default_environment();
    environment.viewport =
        Viewport { width: f64::from(viewport), height: 3.0, safe_area: environment.viewport.safe_area };
    environment.density = 1.0;
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment,
            storage: vec![],
            deep_link: None,
            cursors: vec![],
        }),
    });
    let out = tick(&mut engine, 3.0)?;
    Ok((engine, out))
}
fn images(layer: &Layer) -> Vec<ImagePart> {
    let mut out = Vec::new();
    for part in &layer.parts {
        match &part.kind {
            PartKind::Image(image) => out.push(*image),
            PartKind::Layer(layer) => out.extend(images(layer)),
            _ => {}
        }
    }
    out
}
fn expected(row: &[[u8; 4]], y: usize, width: usize) -> Vec<u8> {
    let mut out = vec![0; width * 3 * 4];
    for (x, pixel) in row.iter().enumerate() {
        out[(y * width + x) * 4..(y * width + x + 1) * 4].copy_from_slice(pixel);
    }
    out
}
const R: [u8; 4] = [255, 0, 0, 255];
const G: [u8; 4] = [0, 255, 0, 255];
const B: [u8; 4] = [0, 0, 255, 255];
#[test]
fn native_tile_repeats_real_pixels_at_natural_size_in_one_part() -> TestResult<()> {
    let (_, out) = scene(8.0, 8, "top-start", "", false)?;
    let f = out.frame.ok_or_else(|| "actual retained Frame required".to_string())?;
    let parts = images(&f.root);
    assert_eq!(parts.len(), 1, "one native image part, not repeated copies");
    assert_eq!((parts[0].source.width, parts[0].dest.width), (8.0, 8.0));
    assert_eq!(render_frames(&[f])?[0], expected(&[R, G, B, R, G, B, R, G], 0, 8));
    Ok(())
}
#[test]
fn centered_tile_alignment_preserves_fractional_phase_and_bilinear_seams() -> TestResult<()> {
    let (_, out) = scene(10.0, 10, "center", "", false)?;
    let f = out.frame.ok_or_else(|| "actual retained Frame required".to_string())?;
    assert_eq!(images(&f.root)[0].source.x, 2.5);
    let m = [128, 0, 128, 255];
    let y = [128, 128, 0, 255];
    let c = [0, 128, 128, 255];
    assert_eq!(render_frames(&[f])?[0], expected(&[m, y, c, m, y, c, m, y, c, m], 0, 10));
    Ok(())
}
#[test]
fn tile_uses_the_actual_native_destination_clip_after_translation() -> TestResult<()> {
    let (_, out) =
        scene(8.0, 8, "top-start", "    geometry.position.y: 1\n    appearance.clipping: true\n", false)?;
    let f = out.frame.ok_or_else(|| "actual retained Frame required".to_string())?;
    assert_eq!(images(&f.root)[0].dest.height, 1.0);
    assert_eq!(render_frames(&[f])?[0], expected(&[R, G, B, R, G, B, R, G], 1, 8));
    Ok(())
}
#[test]
fn a_billion_logical_tiles_do_not_expand_the_frame_or_change_source_identity() -> TestResult<()> {
    let (_, out) = scene(1_000_000_000.0, 8, "center", "", false)?;
    let f = out.frame.ok_or_else(|| "actual retained Frame required".to_string())?;
    let parts = images(&f.root);
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].dest.width, 1_000_000_000.0);
    assert_eq!(f.resources.add.iter().filter(|r| matches!(r, Resource::Image(_))).count(), 1);
    let m = [128, 0, 128, 255];
    let y = [128, 128, 0, 255];
    let c = [0, 128, 128, 255];
    assert_eq!(render_frames(&[f])?[0], expected(&[m, y, c, m, y, c, m, y], 0, 8));
    Ok(())
}
#[test]
fn minification_integrates_full_periods_without_repetition_expansion() -> TestResult<()> {
    let (_, out) = scene(
        1_000_000_000.0,
        1,
        "top-start",
        "    geometry.transform.origin: 0%\n    geometry.transform.scale.x: 0.000000001\n",
        false,
    )?;
    let f = out.frame.ok_or_else(|| "actual retained Frame required".to_string())?;
    assert_eq!(images(&f.root).len(), 1);
    assert_eq!(render_frames(&[f])?[0], expected(&[[85, 85, 85, 255]], 0, 1));
    Ok(())
}
#[test]
fn a_frozen_tile_keeps_its_resource_and_resolves_the_actual_animated_bounds() -> TestResult<()> {
    let (mut engine, initial) = scene(8.0, 8, "top-start", "", true)?;
    let initial = initial.frame.ok_or_else(|| "actual retained Frame required".to_string())?;
    let resource = images(&initial.root)[0].image;
    engine.send(Message {
        t: 10.0,
        body: MessageBody::Input(Input {
            id: 1,
            kind: InputKind::Key(KeyInput {
                kind: KeyPhase::Down,
                key: "x".into(),
                physical: "x".into(),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            }),
        }),
    });
    let first = tick(&mut engine, 12.0)?;
    assert!(first.frame.is_none(), "the unchanged u0 reuses the actual retained tile frame");
    assert!(first.schedule.vsync);
    let middle =
        tick(&mut engine, 62.0)?.frame.ok_or_else(|| "actual retained Frame required".to_string())?;
    let parts = images(&middle.root);
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].image, resource);
    assert_eq!((parts[0].source.width, parts[0].dest.width), (5.0, 5.0));
    let actual = render_frames(&[initial, middle])?;
    assert_eq!(actual[1], expected(&[R, G, B, R, G], 0, 8));
    Ok(())
}

// Real authored three-texel PNG: opaque red, green, blue.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 3, 0, 0, 0, 1, 8, 6, 0, 0, 0, 27,
    224, 20, 180, 0, 0, 0, 18, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 12, 25, 254, 255, 7, 0,
    35, 233, 5, 251, 112, 149, 157, 98, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
