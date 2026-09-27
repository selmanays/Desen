//! Frame sequences: determinism, damage and resource lifetime (09 §3.2, §3.6).

// The shared helpers are test code too: a failed unwrap is a failed test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use desen_frame::*;
use desen_render_cpu::{PixelRect, Renderer};
use support::scene::{HEIGHT, WIDTH, glyph_resources, scene};
use support::*;

fn buffer() -> Vec<u8> {
    vec![0u8; WIDTH as usize * HEIGHT as usize * 4]
}

#[test]
fn identical_frames_give_identical_pixels() {
    let first = render(&scene(1)).0;
    let again = render(&scene(1)).0;
    assert!(first == again, "two renderers disagree");

    let mut renderer = Renderer::new();
    let mut pixels = buffer();
    renderer.render(&scene(1), &mut pixels).unwrap();
    renderer.invalidate();
    let mut repeat = buffer();
    let report = renderer.render(&scene(1), &mut repeat).unwrap();
    assert_eq!(report.painted, PixelRect::new(0, 0, WIDTH as i32, HEIGHT as i32));
    assert!(first == pixels && first == repeat, "a warm glyph cache changed the output");
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);

    check_reference("scene-1", WIDTH, HEIGHT, &first);
    let mut full = scene(2);
    full.resources.add = glyph_resources();
    check_reference("scene-2", WIDTH, HEIGHT, &render(&full).0);
}

#[test]
fn damage_limited_repaint_equals_full_repaint() {
    let mut full_frame = scene(2);
    full_frame.resources.add = glyph_resources();
    let (expected, _) = render(&full_frame);

    let mut renderer = Renderer::new();
    let mut pixels = buffer();
    renderer.render(&scene(1), &mut pixels).unwrap();
    let before = pixels.clone();
    let report = renderer.render(&scene(2), &mut pixels).unwrap();
    assert_eq!(report.painted, PixelRect::new(14, 40, 142, 120));
    assert!(pixels != before, "the second frame changes pixels");
    let differing = pixels.chunks(4).zip(expected.chunks(4)).filter(|(a, b)| a != b).count();
    assert_eq!(differing, 0, "damage repaint differs from a full repaint");
}

#[test]
fn pixels_outside_the_damage_are_not_touched() {
    let mut renderer = Renderer::new();
    let mut pixels = buffer();
    renderer.render(&scene(1), &mut pixels).unwrap();
    // Poison pixels just outside the damage; a repaint limited to the
    // damage leaves them as they are.
    let poison = [1, 2, 3, 4];
    let outside = [(99, 45), (142, 45), (13, 100), (60, 78), (39, 60), (54, 60), (2, 2)];
    for &(x, y) in &outside {
        let i = (y * WIDTH as usize + x) * 4;
        pixels[i..i + 4].copy_from_slice(&poison);
    }
    renderer.render(&scene(2), &mut pixels).unwrap();
    for &(x, y) in &outside {
        assert_eq!(px(&pixels, WIDTH, x as u32, y as u32), poison, "({x}, {y})");
    }
}

#[test]
fn empty_damage_paints_nothing() {
    let mut renderer = Renderer::new();
    let mut pixels = buffer();
    renderer.render(&scene(1), &mut pixels).unwrap();
    let before = pixels.clone();
    let mut unchanged = scene(1);
    unchanged.resources.add.clear();
    let report = renderer.render(&unchanged, &mut pixels).unwrap();
    assert!(report.painted.is_empty());
    assert!(pixels == before);
}

#[test]
fn a_new_size_repaints_everything() {
    let mut renderer = Renderer::new();
    let mut pixels = buffer();
    renderer.render(&scene(1), &mut pixels).unwrap();
    let mut smaller = frame(40, 30, vec![rect_part(1, Rect::new(0.0, 0.0, 40.0, 30.0), RED)]);
    smaller.damage = vec![Rect::new(0.0, 0.0, 1.0, 1.0)];
    let mut small = vec![0u8; 40 * 30 * 4];
    let report = renderer.render(&smaller, &mut small).unwrap();
    assert_eq!(report.painted, PixelRect::new(0, 0, 40, 30));
    assert!(small.chunks(4).all(|c| c == [255, 0, 0, 255]));
}

#[test]
fn repainted_pixels_start_transparent() {
    let mut renderer = Renderer::new();
    let mut pixels = vec![0u8; 8 * 8 * 4];
    renderer
        .render(&frame(8, 8, vec![rect_part(1, Rect::new(0.0, 0.0, 8.0, 8.0), RED)]), &mut pixels)
        .unwrap();
    let mut cleared = frame(8, 8, vec![rect_part(1, Rect::new(0.0, 0.0, 4.0, 8.0), RED)]);
    cleared.damage = vec![Rect::new(4.0, 0.0, 4.0, 8.0)];
    renderer.render(&cleared, &mut pixels).unwrap();
    assert_eq!(px(&pixels, 8, 3, 3), [255, 0, 0, 255]);
    assert_eq!(px(&pixels, 8, 4, 3), [0, 0, 0, 0]);
}
