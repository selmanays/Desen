//! Secure input display through the shared paragraph and frame pipeline (I8).

use super::*;
use crate::text::paragraph::{Affinity, Paragraph};

fn frame_glyphs(out: &TickOutput) -> Vec<u64> {
    frame_parts(out)
        .into_iter()
        .filter_map(|part| match part {
            PartKind::Text(text) => Some(text.glyphs.into_iter().map(|g| g.glyph)),
            _ => None,
        })
        .flatten()
        .collect()
}

fn assert_mask(out: &TickOutput, bullet: &desen_frame::GlyphResource, count: usize) {
    let glyphs = frame_glyphs(out);
    let id = glyphs.first().copied().unwrap();
    assert_eq!(glyphs, vec![id; count], "the frame contains only one bullet per grapheme");
    assert!(
        out.frame.as_ref().is_some_and(|frame| frame
            .resources
            .add
            .iter()
            .all(|resource| { !matches!(resource, desen_frame::Resource::Glyph(glyph)
                if glyph.id != id || glyph.commands != bullet.commands || glyph.color_layers != bullet.color_layers) })),
        "no secret glyph outline reaches the shell"
    );
}

#[test]
fn secure_inputs_mask_graphemes_during_editing_and_after_blur() {
    for kind in ["line", "multiline"] {
        let secret = if kind == "line" {
            "Wéa\u{301}👩\u{200d}💻 Z"
        } else {
            "Wéa\u{301}👩\u{200d}💻\r\n Z"
        };
        let count = crate::unicode::graphemes(secret).count();
        let fake = Rc::new(RefCell::new(Fake::default()));
        fake.borrow_mut().add(
            2,
            None,
            &[
                ("geometry.size.width", n(300.0)),
                ("geometry.size.height", n(200.0)),
                ("layout.flow", sym("free")),
            ],
        );
        fake.borrow_mut().add(
            1,
            Some(2),
            &[
                ("geometry.size.width", n(200.0)),
                ("geometry.size.height", n(40.0)),
                ("input.type", sym(kind)),
                ("input.value", text("•")),
                ("content.text.size", n(20.0)),
            ],
        );
        let (_, reference) = started(&fake, 300.0, 200.0);
        let bullet = reference
            .frame
            .as_ref()
            .unwrap()
            .resources
            .add
            .iter()
            .find_map(|resource| match resource {
                desen_frame::Resource::Glyph(glyph) => Some(glyph.clone()),
                _ => None,
            })
            .unwrap();
        fake.borrow_mut().set(1, "input.value", text(secret));
        fake.borrow_mut().set(1, "input.secure-entry", Value::Boolean(true));
        let live = Live::new(&fake);
        let mut engine = Engine::with_program(Box::new(live));
        engine.send(launch(1.0, 300.0, 200.0));
        assert_mask(&tick(&mut engine, 2.0), &bullet, count);

        let node = engine.pipeline.node_of(1).unwrap();
        let measurer = engine.pipeline.measurer.as_ref().unwrap();
        let p = measurer.paragraph(node).unwrap();
        let mut displayed = Paragraph::new(measurer.fonts(), &"•".repeat(count), p.style(), p.kind());
        displayed.layout(crate::text::paragraph::TextBox::new(Some(200.0), Some(40.0)));
        let offsets: Vec<_> =
            crate::unicode::graphemes(secret).map(|(start, _)| start).chain([secret.len()]).collect();
        for (index, offset) in offsets.iter().copied().enumerate() {
            assert_eq!(p.grapheme_offset(index), offset);
            let expected = displayed.caret(displayed.grapheme_offset(index), Affinity::Downstream);
            assert_eq!(p.caret(offset, Affinity::Downstream), expected, "caret geometry uses masked glyphs");
            assert_eq!(p.hit(expected.x, expected.top + expected.height / 2.0).offset, offset);
        }
        let caret = p.caret(offsets[3], Affinity::Downstream);
        engine.send(press(
            3.0,
            1,
            PointerPhase::Down,
            caret.x as f32,
            (caret.top + caret.height / 2.0) as f32,
        ));
        engine.send(press(3.1, 2, PointerPhase::Up, caret.x as f32, (caret.top + caret.height / 2.0) as f32));
        let focused = tick(&mut engine, 3.2);
        assert_mask(&focused, &bullet, count);
        assert_eq!(session_selection(&focused), Some(TextRange { start: 4, end: 4 }));
        assert!(focused.requests.iter().any(|request| matches!(request, Request::TextInput(session) if session.secure && session.value == secret)));

        engine.send(key(4.0, 3, "ArrowLeft", false));
        engine.send(text_event(4.1, 4, TextEvent::Insert { text: "ç".into() }));
        let edited = tick(&mut engine, 4.2);
        assert_mask(&edited, &bullet, count + 1);
        assert_eq!(session_selection(&edited), Some(TextRange { start: 3, end: 3 }));
        let expected = crate::unicode::nfc(&format!("{}ç{}", &secret[..offsets[2]], &secret[offsets[2]..]));
        assert_eq!(
            fake.borrow().leaf(1, "input.value"),
            Some(text(&expected)),
            "editing retains the real text"
        );

        engine.send(press(5.0, 5, PointerPhase::Down, 290.0, 190.0));
        engine.send(press(5.1, 6, PointerPhase::Up, 290.0, 190.0));
        let blurred = tick(&mut engine, 5.2);
        assert!(engine.focused().is_none());
        assert_mask(&blurred, &bullet, count + 1);

        fake.borrow_mut().set(1, "input.secure-entry", Value::Boolean(false));
        engine.send(pointer(6.0, 7, PointerPhase::Move, 290.0, 190.0));
        assert!(frame_glyphs(&tick(&mut engine, 6.1)).windows(2).any(|pair| pair[0] != pair[1]));
        fake.borrow_mut().set(1, "input.secure-entry", Value::Boolean(true));
        engine.send(pointer(7.0, 8, PointerPhase::Move, 290.0, 190.0));
        assert_mask(&tick(&mut engine, 7.1), &bullet, count + 1);
        fake.borrow_mut().set(1, "input.value", text(""));
        fake.borrow_mut().set(1, "input.placeholder", text("Hint"));
        engine.send(pointer(8.0, 9, PointerPhase::Move, 290.0, 190.0));
        let placeholder = tick(&mut engine, 8.1);
        assert!(
            placeholder.frame.as_ref().unwrap().resources.add.iter().any(|resource|
                matches!(resource, desen_frame::Resource::Glyph(glyph) if glyph.commands != bullet.commands)),
            "placeholder remains unmasked"
        );
        if kind == "line" {
            engine.send(press(9.0, 10, PointerPhase::Down, 1.0, 10.0));
            engine.send(press(9.1, 11, PointerPhase::Up, 1.0, 10.0));
            tick(&mut engine, 9.2);
            engine.send(text_event(10.0, 12, TextEvent::Insert { text: "W".repeat(40) }));
            let inserted = tick(&mut engine, 10.1);
            assert_mask(&inserted, &bullet, 40);
            let caret = inserted
                .requests
                .iter()
                .find_map(|request| match request {
                    Request::TextInput(session) => Some(session.caret),
                    _ => None,
                })
                .unwrap();
            assert!(
                (caret.x + caret.width - 200.0).abs() < 0.01,
                "the first edit scrolls using bullet advances: {caret:?}"
            );
        }
    }
}
