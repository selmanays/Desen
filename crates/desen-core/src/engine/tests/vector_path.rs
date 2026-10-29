//! Public Engine -> native PathPart -> CPU coverage, sharing the frozen owner.
use super::package::MANIFEST;
use super::*;
use crate::base::archive::{Archive, Entry};
fn vector_scene(properties: &str, targets: &str) -> (Engine, TickOutput) {
    let motion = if targets.is_empty() {
        String::new()
    } else {
        format!(
            "    motion.transition.exit.to: {{ {targets} }}\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n"
        )
    };
    let source = format!(
        "thing app\n  geometry.size.width: 100\n  geometry.size.height: 100\n  layout.flow: free\n  state.local: {{ $shown = true, $gone = 0, $path: text = \"M2 2H30V30H2Z\" }}\n  interaction.keyboard.key(\"x\"): set $shown = false\n  interaction.keyboard.key(\"i\"): set $path = \"L 0 0\"\n\n  thing shape\n    existence.mounted: $shown\n    geometry.position.x: 10\n    geometry.position.y: 10\n    geometry.size: 60\n    lifecycle.destroy: increment $gone\n{properties}{motion}\n    thing child\n      geometry.position.x: 40\n      geometry.position.y: 40\n      geometry.size: 5\n      appearance.fill.color: #FF9900\n"
    );
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.into_bytes() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("actual vector load")
    };
    assert!(result.ok && result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    engine.send(launch(2.0, 100.0, 100.0));
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    (engine, out)
}
fn paths(out: &TickOutput) -> Vec<desen_frame::PathPart> {
    frame_parts(out)
        .into_iter()
        .filter_map(|part| match part {
            PartKind::Path(path) => Some(path),
            _ => None,
        })
        .collect()
}
fn pixels(out: &TickOutput) -> Vec<u8> {
    let mut pixels = vec![0; 100 * 100 * 4];
    let report = desen_render_cpu::Renderer::new()
        .render(out.frame.as_ref().expect("actual native frame"), &mut pixels)
        .unwrap();
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    pixels
}
fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    pixels[(y * 100 + x) * 4..(y * 100 + x + 1) * 4].try_into().unwrap()
}
#[test]
fn native_vector_relative_and_smooth_paths_keep_actual_content_coordinates() {
    use desen_frame::{Command as C, Point};
    let (_, out) = vector_scene(
        "    content.vector.path: \"m2 3 4 0 h4 v4 l-4 0 q2 4 4 0 t4 0 c1 2 3 2 4 0 s3 -2 4 0 z\"\n    content.vector.fill: #FF0000\n",
        "",
    );
    let path = paths(&out).pop().expect("actual native vector path");
    let p = |x, y| Point { x, y };
    assert_eq!(
        path.commands,
        vec![
            C::Move(p(12.0, 13.0)),
            C::Line(p(16.0, 13.0)),
            C::Line(p(20.0, 13.0)),
            C::Line(p(20.0, 17.0)),
            C::Line(p(16.0, 17.0)),
            C::Quad(p(18.0, 21.0), p(20.0, 17.0)),
            C::Quad(p(22.0, 13.0), p(24.0, 17.0)),
            C::Cubic(p(25.0, 19.0), p(27.0, 19.0), p(28.0, 17.0)),
            C::Cubic(p(29.0, 15.0), p(31.0, 15.0), p(32.0, 17.0)),
            C::Close,
        ]
    );
    assert_eq!(path.fill, Some(FramePaint::Solid(rgba(0xFF0000))));
    assert!(path.stroke.is_none());
}
#[test]
fn native_vector_winding_and_stroke_reach_actual_cpu_pixels() {
    let shape = "M2 2H32V32H2Z M8 8H26V26H8Z";
    let (_, even) = vector_scene(
        &format!(
            "    content.vector.path: \"{shape}\"\n    content.vector.fill: #FF0000\n    content.vector.winding: evenodd\n"
        ),
        "",
    );
    assert_eq!(paths(&even).len(), 1, "real vector geometry precedes pixel checks");
    let even_pixels = pixels(&even);
    assert_eq!(pixel(&even_pixels, 14, 14), [255, 0, 0, 255]);
    assert_eq!(pixel(&even_pixels, 25, 25), [0; 4]);
    let (_, nonzero) = vector_scene(
        &format!("    content.vector.path: \"{shape}\"\n    content.vector.fill: #FF0000\n"),
        "",
    );
    assert_eq!(pixel(&pixels(&nonzero), 25, 25), [255, 0, 0, 255]);
    let (_, line) = vector_scene(
        "    content.vector.path: \"M5 10H35\"\n    content.vector.stroke.color: #0000FF\n    content.vector.stroke.width: 4\n    content.vector.stroke.cap: square\n    content.vector.stroke.join: bevel\n    content.vector.stroke.dash: [6, 6]\n",
        "",
    );
    let path = paths(&line).pop().expect("real stroked vector");
    let stroke = path.stroke.unwrap();
    assert_eq!(
        (stroke.width, stroke.cap, stroke.join, stroke.miter),
        (4.0, desen_frame::LineCap::Square, desen_frame::LineJoin::Bevel, 4.0)
    );
    assert_eq!(stroke.dash, [6.0, 6.0]);
    let image = pixels(&line);
    assert_eq!(pixel(&image, 17, 20), [0, 0, 255, 255]);
    assert_eq!(pixel(&image, 24, 20), [0; 4]);
}
#[test]
fn frozen_vector_fill_and_stroke_use_live_path_owner_and_keep_children() {
    let (mut engine, initial) = vector_scene(
        "    content.vector.path: $path\n    content.vector.fill: #FF0000\n    content.vector.stroke.color: #00FF00\n    content.vector.stroke.width: 1\n",
        "content.vector.fill: #0000FF, content.vector.stroke.width: 5",
    );
    let original = paths(&initial).pop().expect("real baseline vector");
    assert_eq!(original.stroke.as_ref().unwrap().width, 1.0, "actual authored start width");
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let current = paths(&middle).pop().expect("native vector survives unmount during exit");
    assert_eq!(current.commands, original.commands);
    assert_eq!(current.fill, Some(FramePaint::Solid(Rgba8::new(128, 0, 128, 255))));
    assert_eq!(current.stroke.as_ref().unwrap().width, 3.0);
    assert_eq!(current.stroke.as_ref().unwrap().paint, FramePaint::Solid(rgba(0x00FF00)));
    let child = frame_parts(&middle)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(rgba(0xFF9900))) => Some(rect),
            _ => None,
        })
        .expect("untouched frozen child");
    assert_eq!(
        (child.bounds.x, child.bounds.y, child.bounds.width, child.bounds.height),
        (50.0, 50.0, 5.0, 5.0)
    );
    assert_eq!(engine.state("screens/app.dsn#app", "gone"), Some(n(1.0)));
    let end = tick(&mut engine, 112.0);
    assert!(end.diagnostics.is_empty(), "{:?}", end.diagnostics);
    assert!(paths(&end).is_empty(), "real native path lifetime ends with the retained exit");
}
#[test]
fn invalid_runtime_vector_path_draws_nothing_without_rebinding_or_syntax_failure() {
    let (mut engine, initial) =
        vector_scene("    content.vector.path: $path\n    content.vector.fill: #FF0000\n", "");
    assert_eq!(paths(&initial).len(), 1, "real baseline path before the invalid runtime input");
    engine.send(key(10.0, 1, "i", false));
    let invalid = tick(&mut engine, 12.0);
    assert!(invalid.diagnostics.is_empty(), "{:?}", invalid.diagnostics);
    assert!(paths(&invalid).is_empty(), "VE2 invalid runtime data has no native path");
    let quiet = tick(&mut engine, 13.0);
    assert!(quiet.diagnostics.is_empty(), "{:?}", quiet.diagnostics);
    assert!(quiet.frame.is_none(), "unchanged invalid input does not keep requesting paint");
}

#[test]
fn native_vector_gradient_uses_true_curve_extrema_and_omitted_stroke_width() {
    let (_, out) = vector_scene(
        "    content.vector.path: \"M0 0 C0 20 20 20 20 0 L0 0 Z\"\n    content.vector.fill: { kind: linear, angle: 180deg, stops: [{ at: 0, color: #FF0000 }, { at: 1, color: #0000FF }] }\n    content.vector.stroke.color: #00FF00\n",
        "",
    );
    let path = paths(&out).pop().expect("actual native curve before gradient bounds");
    assert_eq!(path.stroke.as_ref().unwrap().width, 1.0, "VE2 omitted colored stroke is one px");
    let Some(FramePaint::Gradient(gradient)) = path.fill else { panic!("actual native vector gradient") };
    let desen_frame::GradientKind::Linear { from, to } = gradient.kind else {
        panic!("actual linear geometry")
    };
    assert_eq!(
        (from.x, from.y, to.x, to.y),
        (20.0, 10.0, 20.0, 25.0),
        "curve extrema y=15; control polygon y=20 is not the paint box"
    );
    assert_eq!(gradient.stops.len(), 2);
    assert!(!pixels(&out).iter().all(|byte| *byte == 0), "actual CPU consumes the curve and paint");
}

#[test]
fn native_svg_arcs_have_exact_elliptical_coverage_and_relative_radius_correction() {
    let absolute = "M40 20 A20 20 0 1 1 0 20 A20 20 0 1 1 40 20 Z";
    let relative = "M40 20 a1 1 0 1 1 -40 0 a1 1 0 1 1 40 0 Z";
    let (_, a) = vector_scene(
        &format!("    content.vector.path: \"{absolute}\"\n    content.vector.fill: #FF0000\n"),
        "",
    );
    assert_eq!(paths(&a).len(), 1, "real native A/a reaches Frame before analytic coverage");
    let image = pixels(&a);
    let mut area = 0.0;
    for y in 0..50 {
        for x in 0..50 {
            let p = pixel(&image, x, y);
            let distance = ((x as f64 + 0.5 - 30.0).powi(2) + (y as f64 + 0.5 - 30.0).powi(2)).sqrt();
            if distance < 19.2 {
                assert_eq!(p, [255, 0, 0, 255], "inside true circle {x},{y}");
            }
            if distance > 20.8 {
                assert_eq!(p, [0; 4], "outside true circle {x},{y}");
            }
            area += f64::from(p[3]) / 255.0;
        }
    }
    let expected = std::f64::consts::PI * 400.0;
    assert!(
        (area - expected).abs() <= 0.05 * std::f64::consts::TAU * 20.0 + 1.0,
        "native0.05px curve bound: {area} vs {expected}"
    );
    let (_, b) = vector_scene(
        &format!("    content.vector.path: \"{relative}\"\n    content.vector.fill: #FF0000\n"),
        "",
    );
    assert_eq!(
        pixels(&b),
        image,
        "relative endpoints and SVG radii correction preserve the same exact circle"
    );
}

#[test]
fn rotated_native_svg_arc_extrema_own_gradient_and_cpu_bounds() {
    let (_, out) = vector_scene(
        "    content.vector.path: \"M20 0 A20 10 90 1 1 20 40 A20 10 90 1 1 20 0 Z\"\n    content.vector.fill: { kind: linear, angle: 90deg, stops: [{ at: 0, color: #FF0000 }, { at: 1, color: #0000FF }] }\n",
        "",
    );
    let path = paths(&out).pop().expect("real rotated ellipse path");
    let Some(FramePaint::Gradient(g)) = path.fill else { panic!("native rotated ellipse paint") };
    let desen_frame::GradientKind::Linear { from, to } = g.kind else { panic!("real linear gradient") };
    assert_eq!(
        (from.x, from.y, to.x, to.y),
        (20.0, 30.0, 40.0, 30.0),
        "PA2 uses true rotated-ellipse drawing extrema"
    );
    let image = pixels(&out);
    let mut area = 0.0;
    for y in 0..50 {
        for x in 0..50 {
            let alpha = pixel(&image, x, y)[3];
            let ellipse = ((x as f64 + 0.5 - 30.0) / 10.0).powi(2) + ((y as f64 + 0.5 - 30.0) / 20.0).powi(2);
            if ellipse < 0.8 {
                assert_eq!(alpha, 255, "inside true rotated ellipse {x},{y}");
            }
            if ellipse > 1.2 {
                assert_eq!(alpha, 0, "outside true rotated ellipse {x},{y}");
            }
            area += f64::from(alpha) / 255.0;
        }
    }
    assert!(
        (area - std::f64::consts::PI * 200.0).abs() <= 0.05 * std::f64::consts::TAU * 20.0 + 1.0,
        "true ellipse area {area}"
    );
}

#[test]
fn native_svg_arc_sweep_large_and_defined_degenerate_cases_are_distinct() {
    let line = |arc: &str| {
        vector_scene(&format!("    content.vector.path: \"M10 20 {arc}\"\n    content.vector.stroke.color: #0000FF\n    content.vector.stroke.width: 2\n"),"").1
    };
    let small = line("A10 10 0 0 0 20 10");
    assert_eq!(paths(&small).len(), 1, "actual native short arc");
    let short = pixels(&small);
    let large = line("A10 10 0 1 0 20 10");
    let long = pixels(&large);
    assert_eq!(pixel(&short, 39, 30), [0; 4]);
    assert!(pixel(&long, 39, 30)[2] > 128, "large arc reaches real far quadrant");
    let reversed = line("A10 10 0 0 1 20 10");
    let other = pixels(&reversed);
    assert_ne!(short, other, "sweep chooses the other actual circle center");
    let zero = line("A0 10 45 1 1 30 20");
    let path = paths(&zero).pop().expect("SVG zero radius is a defined line");
    assert!(path.commands.iter().any(|c| matches!(c,desen_frame::Command::Line(p)if p.x==40.0&&p.y==30.0)));
    let coincident = line("A10 10 0 1 1 10 20");
    assert!(paths(&coincident).is_empty(), "equal SVG endpoints omit the arc, not a full circle");
}

#[test]
fn frozen_native_svg_arc_retains_real_geometry_paint_children_and_lifetime() {
    let (mut engine, initial) = vector_scene(
        "    content.vector.path: \"M40 20 A20 20 0 1 1 0 20 A20 20 0 1 1 40 20 Z\"\n    content.vector.fill: #FF0000\n    content.vector.stroke.color: #00FF00\n    content.vector.stroke.width: 1\n",
        "content.vector.fill: #0000FF, content.vector.stroke.width: 5",
    );
    let original = paths(&initial).pop().expect("actual native elliptical baseline");
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let current = paths(&middle).pop().expect("same native conic geometry after source unmount");
    assert_eq!(current.commands, original.commands);
    assert_eq!(current.fill, Some(FramePaint::Solid(Rgba8::new(128, 0, 128, 255))));
    assert_eq!(current.stroke.as_ref().unwrap().width, 3.0);
    assert_eq!(pixel(&pixels(&middle), 30, 30), [128, 0, 128, 255]);
    let child = frame_parts(&middle)
        .into_iter()
        .find_map(|p| match p {
            PartKind::Rect(r) if r.fill == Some(FramePaint::Solid(rgba(0xFF9900))) => Some(r),
            _ => None,
        })
        .expect("real untouched frozen child");
    assert_eq!(
        (child.bounds.x, child.bounds.y, child.bounds.width, child.bounds.height),
        (50.0, 50.0, 5.0, 5.0)
    );
    assert_eq!(engine.state("screens/app.dsn#app", "gone"), Some(n(1.0)));
    let end = tick(&mut engine, 112.0);
    assert!(end.diagnostics.is_empty(), "{:?}", end.diagnostics);
    assert!(paths(&end).is_empty());
}

#[test]
fn compact_svg_arc_flag_admission_keeps_real_coordinates() {
    let (_, compact) = vector_scene(
        "    content.vector.path: \"M40 20 a1 1 0 11-40 0 a1 1 0 1140 0 Z\"\n    content.vector.fill: #FF0000\n",
        "",
    );
    assert_eq!(paths(&compact).len(), 1, "actual compact Arc admission before comparing the spaced form");
    let (_, spaced) = vector_scene(
        "    content.vector.path: \"M40 20 a1 1 0 1 1 -40 0 a1 1 0 1 1 40 0 Z\"\n    content.vector.fill: #FF0000\n",
        "",
    );
    assert_eq!(paths(&compact), paths(&spaced));
    assert_eq!(pixels(&compact), pixels(&spaced), "single-digit flags preserve exact relative endpoints");
}

#[test]
fn literal_svg_arc_flags_follow_single_binary_digit_grammar() {
    for (path, accepted) in [
        ("M0 0 A5 5 0 2 1 10 10", false),
        ("M0 0 A5 5 0 -1 1 10 10", false),
        ("M0 0 A5 5 0 +1 1 10 10", false),
        ("M0 0 A5 5 0 1.0 1 10 10", false),
        ("M0 0 A5 5 0 0 1 10 10", true),
        ("M0 0 A5 5 0 0110 10", true),
    ] {
        let source = format!(
            "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 20\n  geometry.size.height: 20\n  content.vector.path: \"{path}\"\n"
        );
        let archive = Archive::from_entries(vec![
            Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
            Entry { path: "pages/app.dsn".into(), bytes: source.into_bytes() },
        ])
        .unwrap()
        .to_bytes();
        let Reply::Load(result) = Engine::new()
            .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
        else {
            panic!("actual SVG flag load");
        };
        assert_eq!(result.ok, accepted, "SVG flag grammar {path}: {:?}", result.diagnostics);
        if !accepted {
            assert!(result.diagnostics.iter().any(|d| d.code == "D2108"));
        }
    }
}
