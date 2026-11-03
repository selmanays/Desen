//! The actual FrameBuilder owners, separate from Pipeline intermediate/paint reads.
use super::*;
use crate::base::bytes::Count;
use crate::base::hash::WordSet;
use std::mem::size_of;

#[derive(Debug, Default)]
pub(super) struct TableCapacities {
    slots: usize,
    pub(super) preview_slots: usize,
    pub(super) preview_frame_slots: usize,
    frame_slots: usize,
    frame_resources: usize,
}
impl FrameBuilder {
    /// A removal may lower HashMap::capacity without releasing its buckets.
    /// Record actual capacities before removals, never a component allowance.
    pub(super) fn retain_table_capacities(&mut self) {
        self.retained_tables.slots = self.retained_tables.slots.max(self.slots.capacity());
        self.retained_tables.preview_slots =
            self.retained_tables.preview_slots.max(self.preview_slots.capacity());
        self.retained_tables.preview_frame_slots =
            self.retained_tables.preview_frame_slots.max(self.preview_frame_slots.capacity());
        self.retained_tables.frame_slots = self.retained_tables.frame_slots.max(self.frame_slots.capacity());
        self.retained_tables.frame_resources =
            self.retained_tables.frame_resources.max(self.frame_resources.capacity());
    }
    pub(crate) fn retained_heap_bytes(&self, count: Count, seen: &mut WordSet<usize>) -> usize {
        let Self {
            next_id,
            frame_slots,
            frame_resources,
            frame_errors,
            vector_errors,
            frame_store,
            frame_context: _,
            last_density: _,
            last_snap: _,
            root: _,
            slots,
            preview_slots,
            preview_frame_slots,
            preview_interaction: _,
            preview_root: _,
            preview_bounds: _,
            prepared_projection,
            glyphs,
            images,
            media,
            serial: _,
            last_size: _,
            records,
            spare,
            stack,
            open,
            steps,
            interaction: _,
            interactions,
            retained_tables,
        } = self;
        let capacity = |current: usize, retained: usize| match count {
            Count::Least => current,
            Count::Most => current.max(retained),
        };
        let mut bytes = next_id.retained_heap_bytes(count, seen)
            + count.table(
                capacity(frame_slots.capacity(), retained_tables.frame_slots),
                size_of::<(u64, FrameSlots)>(),
            )
            + count.table(
                capacity(frame_resources.capacity(), retained_tables.frame_resources),
                size_of::<(u64, u64)>(),
            )
            + count.table(capacity(slots.capacity(), retained_tables.slots), size_of::<(u64, NodeSlots)>())
            + count.table(
                capacity(preview_slots.capacity(), retained_tables.preview_slots),
                size_of::<(u64, NodeSlots)>(),
            )
            + count.table(
                capacity(preview_frame_slots.capacity(), retained_tables.preview_frame_slots),
                size_of::<(u64, FrameSlots)>(),
            )
            + frame_errors.capacity() * size_of::<(u64, super::super::CaptureError)>()
            + vector_errors.capacity() * size_of::<(u64, String)>()
            + vector_errors.iter().map(|(_, s)| s.capacity()).sum::<usize>()
            + frame_store.as_ref().map_or(0, |store| {
                size_of::<super::super::frames::FrameStore>() + store.retained_heap_bytes(count, seen)
            })
            + prepared_projection.as_ref().map_or(0, |layer| {
                size_of::<desen_frame::Layer>() + super::super::frames::bytes::layer_heap_bytes(layer)
            })
            + glyphs.retained_heap_bytes(count)
            + count.map(images.len(), size_of::<Digest>(), size_of::<(u64, u64)>())
            + count.map(media.len(), size_of::<u64>(), size_of::<((u32, u32), u64)>())
            + records.retained_heap_bytes()
            + spare.retained_heap_bytes()
            + stack.capacity() * size_of::<Open>()
            + open.capacity() * size_of::<OpenNode>()
            + steps.capacity() * size_of::<Step>()
            + interactions.capacity() * size_of::<Interaction>();
        for slot in slots.values().chain(preview_slots.values()) {
            let NodeSlots {
                seen: _,
                effect: _,
                clip: _,
                text_clip: _,
                touch_handles,
                scroll,
                fill: _,
                gradient: _,
                image: _,
                video: _,
                vector: _,
                boolean,
                svg,
                canvas,
                fill_image,
                border: _,
                caret: _,
                vertical_bar: _,
                horizontal_bar: _,
                backgrounds,
                selection,
                runs,
                decorations,
            } = slot;
            bytes += svg.as_ref().map_or(0, |slots| {
                size_of::<super::SvgSlots>()
                    + slots.layers.capacity() * size_of::<LayerIds>()
                    + slots.parts.capacity() * size_of::<u64>()
            });
            bytes += canvas.as_ref().map_or(0, |slots| {
                size_of::<super::SvgSlots>()
                    + slots.layers.capacity() * size_of::<LayerIds>()
                    + slots.parts.capacity() * size_of::<u64>()
            });
            bytes += boolean.as_ref().map_or(0, |value| {
                size_of::<super::super::booleans::Retained>() + value.heap_bytes(count, seen)
            });
            bytes += touch_handles.as_ref().map_or(0, |handles| {
                size_of::<TouchHandleSlots>() + handles.scopes.capacity() * size_of::<LayerIds>()
            }) + fill_image.as_ref().map_or(0, |_| size_of::<FillImageSlots>())
                + scroll.capacity() * size_of::<LayerIds>()
                + (backgrounds.capacity() + selection.capacity() + runs.capacity() + decorations.capacity())
                    * size_of::<u64>();
        }
        bytes += stack
            .iter()
            .map(|open| super::super::frames::bytes::layer_heap_bytes(&open.layer))
            .sum::<usize>();
        for interaction in interactions {
            bytes += interaction.scopes.capacity() * size_of::<InteractionScope>()
                + interaction
                    .scopes
                    .iter()
                    .map(|scope| scope.filters.capacity() * size_of::<frame::Filter>())
                    .sum::<usize>();
        }
        bytes
    }
}

// Append in paint/builder/bytes.rs; real builder/capture/release owner proof.
pub(crate) fn check_native_builder_capture_allocations() -> Result<(), super::super::CaptureError> {
    struct Empty;
    impl GlyphSource for Empty {
        fn outline(&mut self, _: u32, _: u32) -> super::super::glyphs::GlyphOutline {
            super::super::glyphs::GlyphOutline::default()
        }
    }
    fn bounds(builder: &FrameBuilder, snapshot: Option<&super::super::FrameSnapshot>, count: Count) -> usize {
        let mut seen = WordSet::default();
        builder.retained_heap_bytes(count, &mut seen)
            + snapshot.map_or(0, |snapshot| snapshot.retained_heap_bytes(count, &mut seen))
    }
    let mut tree = PaintTree::new();
    for key in 1..=128_u64 {
        let mut node = super::super::tree::Node::new(key, Rect64::new(key as f64, 0.0, 1.0, 1.0));
        node.fill_color = Some(Rgba8::new(1, 2, 3, 255));
        assert!(tree.push(None, node).is_ok(), "valid native paint fixture");
    }
    // The same real allocator oracle also owns a composed vector's retained
    // boundary, aliased immutable paths, quiet reuse and final mount release.
    let geometry = super::super::vectors::Geometry::read(std::rc::Rc::from("M0 0H4V4H0Z"), None);
    let paths = vec![
        super::super::booleans::Shape::Path {
            geometry: geometry.clone(),
            matrix: IDENTITY,
            winding: FillRule::NonZero,
        },
        super::super::booleans::Shape::Path {
            geometry,
            matrix: [1.0, 0.0, 2.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            winding: FillRule::NonZero,
        },
    ];
    let mut node = super::super::tree::Node::new(129, Rect64::new(0.0, 0.0, 8.0, 8.0));
    node.boolean = Some(super::super::booleans::BooleanPaint {
        operation: super::super::booleans::Operation::Subtract,
        style: super::super::booleans::Style {
            fill: crate::value::Value::Color(crate::value::Color { r: 255, g: 0, b: 0, a: 255 }),
            stroke: crate::value::Value::None,
            width: 1.0,
            cap: frame::LineCap::Butt,
            join: frame::LineJoin::Miter,
            dash: Vec::new(),
            winding: FillRule::NonZero,
        },
        shape: Some(std::rc::Rc::new(super::super::booleans::Shape::Boolean {
            operation: super::super::booleans::Operation::Subtract,
            children: paths,
        })),
    });
    assert!(tree.push(None, node).is_ok(), "real boolean cache fixture");
    let baseline = desen_counting_allocator::held();
    let mut builder = FrameBuilder::new();
    let Some(frame) =
        builder.build(&tree, Window { size: Size { width: 256, height: 16 }, density: 1.0 }, &mut Empty)
    else {
        return Err(super::super::CaptureError::Owner);
    };
    let cache = builder
        .slots
        .get(&129)
        .and_then(|slot| slot.boolean.as_ref())
        .ok_or(super::super::CaptureError::Owner)?;
    let address = &**cache as *const super::super::booleans::Retained as usize;
    assert!(
        builder
            .build(&tree, Window { size: Size { width: 256, height: 16 }, density: 1.0 }, &mut Empty)
            .is_none(),
        "unchanged native boolean has no new frame"
    );
    assert_eq!(
        builder
            .slots
            .get(&129)
            .and_then(|slot| slot.boolean.as_ref())
            .map(|cache| &**cache as *const super::super::booleans::Retained as usize),
        Some(address),
        "the actual retained boundary is reused"
    );
    let snapshot = builder.capture(frame)?;
    let delta = desen_counting_allocator::held() - baseline;
    assert!(delta >= 0, "actual builder allocations");
    let actual = delta as usize;
    let (least, most) =
        (bounds(&builder, Some(&snapshot), Count::Least), bounds(&builder, Some(&snapshot), Count::Most));
    assert!(least > 0 && least <= actual && actual <= most, "least {least}, actual {actual}, most {most}");
    drop(snapshot);
    for key in 1..=128_u64 {
        builder.release(key);
    }
    builder.release(129);
    assert!(!builder.slots.contains_key(&129), "composed geometry retires with its mount");
    let delta = desen_counting_allocator::held() - baseline;
    assert!(delta >= 0, "actual retained builder buckets");
    let actual = delta as usize;
    let (least, most) = (bounds(&builder, None, Count::Least), bounds(&builder, None, Count::Most));
    assert!(least <= actual && actual <= most, "released least {least}, actual {actual}, most {most}");
    drop(builder);
    assert_eq!(
        desen_counting_allocator::held(),
        baseline,
        "all actual builder allocations release with their owner"
    );
    Ok(())
}
