//! Real allocation bounds and COW lifetime checks, not a second byte formula.
use super::*;
use crate::paint::{CaptureError, FrameIds};
use desen_counting_allocator::held;
use desen_frame::{Frame, GlyphResource, ImageResource, MediaResource, Resources, Size};

fn native_frame(pixels: usize, add: bool) -> Frame {
    let mut root = Layer::plain(1);
    root.filters = vec![desen_frame::Filter { kind: desen_frame::FilterKind::Contrast, amount: 1.0 }; 128];
    let gradient = || {
        Paint::Gradient(desen_frame::Gradient {
            stops: vec![desen_frame::GradientStop { at: 0.0, color: desen_frame::Rgba8::TRANSPARENT }; 128],
            kind: desen_frame::GradientKind::Linear {
                from: desen_frame::Point::default(),
                to: desen_frame::Point { x: 1.0, y: 1.0 },
            },
        })
    };
    let mut child = Layer::plain(2);
    child.parts.push(Part {
        id: 3,
        kind: PartKind::Path(desen_frame::PathPart {
            commands: vec![desen_frame::Command::Close; 512],
            fill_rule: desen_frame::FillRule::NonZero,
            fill: Some(gradient()),
            stroke: Some(desen_frame::Stroke {
                paint: gradient(),
                width: 1.0,
                cap: desen_frame::LineCap::Butt,
                join: desen_frame::LineJoin::Miter,
                miter: 1.0,
                dash: vec![1.0; 128],
                offset: 0.0,
            }),
        }),
    });
    root.mask = Some(Box::new(child.clone()));
    root.parts.push(Part { id: 4, kind: PartKind::Layer(Box::new(child)) });
    root.parts.push(Part {
        id: 5,
        kind: PartKind::Image(desen_frame::ImagePart {
            image: 7,
            source: desen_frame::Rect::new(0.0, 0.0, (pixels / 4) as f32, 1.0),
            dest: desen_frame::Rect::new(0.0, 0.0, 16.0, 16.0),
            sampling: desen_frame::Sampling::Smooth,
            addressing: desen_frame::ImageAddress::Clamp,
        }),
    });
    root.parts.push(Part {
        id: 6,
        kind: PartKind::Text(desen_frame::TextPart {
            glyphs: vec![desen_frame::PositionedGlyph { glyph: 9, x: 0.0, y: 0.0 }; 256],
            size: 12.0,
            paint: gradient(),
            stroke: Some(desen_frame::TextStroke { paint: gradient(), width: 1.0 }),
        }),
    });
    let mut resources = Resources::default();
    if add {
        resources.add = vec![
            Resource::Image(ImageResource {
                id: 7,
                width: (pixels / 4) as u32,
                height: 1,
                pixels: vec![0; pixels],
            }),
            Resource::Glyph(GlyphResource {
                id: 9,
                commands: vec![desen_frame::Command::Close; 512],
                color_layers: Some(vec![desen_frame::ColorLayer {
                    commands: vec![desen_frame::Command::Close; 512],
                    color: desen_frame::LayerColor::Foreground,
                }]),
            }),
            Resource::Media(MediaResource { id: 11, width: 16, height: 16 }),
        ];
    }
    Frame { size: Size { width: 16, height: 16 }, root, resources, damage: Vec::new() }
}
fn bounds(count: Count, store: Option<&FrameStore>, snapshots: &[&FrameSnapshot]) -> usize {
    let mut seen = WordSet::default();
    store.map_or(0, |store| store.retained_heap_bytes(count, &mut seen))
        + snapshots.iter().map(|snapshot| snapshot.retained_heap_bytes(count, &mut seen)).sum::<usize>()
}
pub(crate) fn check_shared_native_snapshot_allocations() -> Result<(), CaptureError> {
    let baseline = held();
    let mut store = FrameStore::default();
    let snapshot = store.capture(native_frame(512 * 512 * 4, true), 1.0, FrameIds::default())?;
    let delta = held() - baseline;
    assert!(delta >= 0, "native frame allocations are positive");
    let actual = delta as usize;
    let most = bounds(Count::Most, Some(&store), &[&snapshot]);
    let least = bounds(Count::Least, Some(&store), &[&snapshot]);
    assert!(least > 0, "the unique root and id allocation cannot disappear from the lower bound");
    assert!(least <= actual && actual <= most, "least {least}, actual {actual}, most {most}");
    let before_alias = held();
    let alias = snapshot.clone();
    assert_eq!(held(), before_alias, "a real snapshot clone adds no allocation");
    assert_eq!(
        bounds(Count::Most, Some(&store), &[&snapshot, &alias]),
        most,
        "shared union counts every allocation once"
    );
    drop(store);
    drop(alias);
    let unique_least = bounds(Count::Least, None, &[&snapshot]);
    let unique_most = bounds(Count::Most, None, &[&snapshot]);
    let delta = held() - baseline;
    assert!(delta >= 0, "last snapshot owns its actual allocations");
    let actual = delta as usize;
    assert!(unique_least > least, "last snapshot now owns the real catalogue and native resources");
    assert!(
        unique_least <= actual && actual <= unique_most,
        "unique least {unique_least}, actual {actual}, most {unique_most}"
    );
    drop(snapshot);
    assert_eq!(held(), baseline, "last snapshot drop releases all native frame allocations");
    Ok(())
}
fn released_resource_bytes(pixels: usize) -> Result<isize, CaptureError> {
    let mut store = FrameStore::default();
    let ids = FrameIds::default();
    let old = store.capture(native_frame(pixels, true), 1.0, ids.clone())?;
    // Genuine COW catalogue: a new resource changes the catalogue while
    // the actual old image Rc remains shared by both catalogues.
    let mut next = native_frame(pixels, false);
    next.resources.add.push(Resource::Media(MediaResource { id: 12, width: 1, height: 1 }));
    let next = store.capture(next, 1.0, ids)?;
    assert!(!Rc::ptr_eq(&old.resources, &next.resources));
    assert!(Rc::ptr_eq(&old.resources[&7].resource, &next.resources[&7].resource));
    let union = bounds(Count::Most, Some(&store), &[&old, &next]);
    let separate = bounds(Count::Most, None, &[&old]) + bounds(Count::Most, None, &[&next]);
    assert!(union < separate, "shared resource payload and id allocation must not be charged twice");
    // Both real users leave the current owner; the old snapshot still
    // keeps its pixels until its actual final consumer is dropped.
    drop(next);
    drop(store);
    let alias = old.clone();
    drop(old);
    let before = held();
    drop(alias);
    Ok(before - held())
}
pub(crate) fn check_native_resource_last_alias() -> Result<(), CaptureError> {
    let small = released_resource_bytes(16 * 16 * 4)?;
    let large = released_resource_bytes(512 * 512 * 4)?;
    assert_eq!(
        large - small,
        ((512 * 512 - 16 * 16) * 4) as isize,
        "all non-pixel native owners are identical; there is no tolerance or component allowance"
    );
    Ok(())
}
