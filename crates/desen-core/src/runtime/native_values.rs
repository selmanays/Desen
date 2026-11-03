//! Actual immutable typed input captured while its source mounting exists.
use super::{Host, Runtime, presentation, props};
use crate::eval::{EvalError, EvalResult};
use crate::schema::Leaf;
use crate::value::Value;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Actual native paint geometry, not a replacement layout or a guessed viewport.
#[derive(Debug, Clone, Copy)]
pub struct NativeGeometry {
    pub(crate) frame: crate::layout::Size,
    pub(crate) content: crate::layout::Rect,
    pub(crate) density: f64,
    pub(crate) padding: crate::layout::Pads,
    pub(crate) direction: crate::layout::Direction,
}
impl NativeGeometry {
    pub(crate) fn content_for(self, frame: crate::paint::Rect64) -> crate::paint::Rect64 {
        // Positive dimensions retain the exact painted insets (including
        // presentation geometry). A zero content dimension has lost its
        // over-padding extent, so use the actual native physical pads.
        let (left, right) = if self.content.width > 0.0 {
            (self.content.x, self.frame.width - self.content.x - self.content.width)
        } else {
            (self.padding.left, self.padding.right)
        };
        let (top, bottom) = if self.content.height > 0.0 {
            (self.content.y, self.frame.height - self.content.y - self.content.height)
        } else {
            (self.padding.top, self.padding.bottom)
        };
        let width = frame.width - left - right;
        let x = if self.direction == crate::layout::Direction::Rtl && width < 0.0 {
            frame.width - right
        } else {
            left
        };
        crate::paint::Rect64::new(x, top, width.max(0.0), (frame.height - top - bottom).max(0.0))
    }
}
#[derive(Debug, Clone, PartialEq)]
struct NativeImage {
    source: Value,
    resolved: Result<Option<crate::raster::Resolved>, crate::raster::DecodeError>,
    lease: Option<Rc<super::images::ImageLease>>,
}
/// Immutable actual resolved native endpoints. Pixels and parsed SVG keep
/// the Catalog's allocation owner; handles never invent a resource/source.
#[derive(Debug, Clone, PartialEq)]
struct NativeVector {
    source: Value,
    document: EvalResult<Option<Rc<crate::paint::svg::Document>>>,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NativeImages {
    images: BTreeMap<Leaf, NativeImage>,
    vectors: Vec<NativeVector>,
    canvas: Vec<NativeImage>,
}
impl NativeImages {
    pub(crate) fn capture<'a>(
        catalog: &mut super::images::Catalog,
        sources: impl IntoIterator<Item = (Leaf, &'a Value)>,
        density: f64,
    ) -> Option<Rc<Self>> {
        let mut images = BTreeMap::new();
        let mut vectors = Vec::new();
        let mut canvas = Vec::new();
        for (leaf, source) in sources {
            if leaf == crate::leaf!("content.canvas")
                && let Value::List(shapes) = source
            {
                for shape in shapes.iter() {
                    if let Value::Record(shape) = shape
                        && matches!(shape.get("kind"),Some(Value::Symbol(kind)) if &**kind=="picture")
                        && let Some(source) = shape.get("picture")
                        && !source.is_none()
                        && !canvas.iter().any(|seen: &NativeImage| seen.source == *source)
                    {
                        let resolved = match source {
                            Value::Image(_) => catalog.snapshot(source, density),
                            Value::Asset(asset)
                                if asset.kind() == crate::value::AssetKind::Image && asset.is_bound() =>
                            {
                                catalog.snapshot(source, density)
                            }
                            _ => Err(crate::raster::DecodeError::Malformed),
                        };
                        canvas.push(NativeImage { source: source.clone(), resolved, lease: None });
                    }
                }
            }
            if leaf == crate::leaf!("content.vector.source") && !source.is_none() {
                vectors
                    .push(NativeVector { source: source.clone(), document: catalog.vector_document(source) });
            }

            if super::images::source_leaves().contains(&leaf) && !source.is_none() {
                let resolved = catalog.snapshot(source, density);
                let lease = catalog.lease_existing(source, density, resolved.clone());
                images.insert(leaf, NativeImage { source: source.clone(), resolved, lease });
            }
        }
        (!images.is_empty() || !vectors.is_empty() || !canvas.is_empty())
            .then(|| Rc::new(Self { images, vectors, canvas }))
    }
    fn canvas_picture(
        &self,
        source: &Value,
    ) -> Option<Result<Option<crate::raster::Resolved>, crate::raster::DecodeError>> {
        self.canvas.iter().find(|seen| seen.source == *source).map(|seen| seen.resolved.clone())
    }
    fn vector(&self, source: &Value) -> Option<EvalResult<Option<Rc<crate::paint::svg::Document>>>> {
        self.vectors.iter().find(|seen| seen.source == *source).map(|seen| seen.document.clone())
    }
    fn image(
        &self,
        leaf: Leaf,
        source: &Value,
    ) -> Option<Result<Option<crate::raster::Resolved>, crate::raster::DecodeError>> {
        self.images
            .get(&leaf)
            .filter(|image| image.source == *source)
            .map(|image| image.lease.as_ref().map_or_else(|| image.resolved.clone(), |lease| lease.read()))
    }
    pub(crate) fn revision(&self) -> u64 {
        self.images.values().filter_map(|image| image.lease.as_ref()).map(|lease| lease.revision()).sum()
    }
    #[cfg(test)]
    pub(crate) fn shared_heap(
        images: &Rc<Self>,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        count
            .shared(
                Rc::as_ptr(images) as usize,
                Rc::strong_count(images),
                2 * size_of::<usize>() + size_of::<Self>(),
                seen,
            )
            .map_or(0, |header| {
                header
                    + count.map(images.images.len(), size_of::<Leaf>(), size_of::<NativeImage>())
                    + images.canvas.capacity() * size_of::<NativeImage>()
                    + images.canvas.iter().map(|image| image.source.bytes(seen, count)).sum::<usize>()
                    + images.vectors.capacity() * size_of::<NativeVector>()
                    + images
                        .vectors
                        .iter()
                        .map(|vector| {
                            vector.source.bytes(seen, count)
                                + vector.document.as_ref().err().map_or(0, |e| e.message.capacity())
                        })
                        .sum::<usize>()
                    + images
                        .images
                        .values()
                        .map(|image| {
                            image.source.bytes(seen, count)
                                + image.lease.as_ref().map_or(0, |lease| {
                                    super::images::ImageLease::shared_heap(lease, count, seen)
                                })
                        })
                        .sum::<usize>()
                // Pixels already carry the original Catalog Memory allocation.
            })
    }
}
#[derive(Debug, Clone)]
pub struct NativeValues {
    values: BTreeMap<Leaf, EvalResult<Value>>,
    pub(crate) geometry: NativeGeometry,
    images: Option<Rc<NativeImages>>,
    video: Option<(Value, (u64, u32, u32))>,
    #[cfg(test)]
    pub(crate) pulls: usize,
}
impl NativeValues {
    pub(crate) fn video(&self, source: &Value) -> Option<(u64, u32, u32)> {
        self.video.as_ref().filter(|(captured, _)| captured.same(source)).map(|(_, media)| *media)
    }
    pub(crate) fn contains_inputs(&self, bindings: &[(Leaf, Option<Value>)]) -> bool {
        bindings.iter().all(|(leaf, _)| self.values.contains_key(leaf))
    }
    pub(crate) fn vector_document(
        &self,
        source: &Value,
        endpoints: Option<&NativeImages>,
    ) -> EvalResult<Option<Rc<crate::paint::svg::Document>>> {
        if source.is_none() {
            return Ok(None);
        }
        self.images
            .as_deref()
            .and_then(|assets| assets.vector(source))
            .or_else(|| endpoints.and_then(|assets| assets.vector(source)))
            .ok_or_else(|| EvalError::not_implemented("An uncaptured frozen SVG source"))?
    }
    pub(crate) fn canvas_picture(
        &self,
        source: &Value,
        endpoints: Option<&NativeImages>,
    ) -> EvalResult<Option<crate::raster::Resolved>> {
        if source.is_none() {
            return Ok(None);
        }
        self.images
            .as_deref()
            .and_then(|images| images.canvas_picture(source))
            .or_else(|| endpoints.and_then(|images| images.canvas_picture(source)))
            .ok_or_else(|| EvalError::not_implemented("An uncaptured frozen canvas picture"))?
            .map_err(|_| EvalError::new("R7403", "The captured canvas picture could not be decoded."))
    }
    pub(crate) fn image_revision(&self) -> u64 {
        self.images.as_deref().map_or(0, NativeImages::revision)
    }
    pub(crate) fn read(&self, leaf: Leaf) -> EvalResult<Value> {
        if let Some(value) = self.values.get(&leaf) {
            return value.clone();
        }
        let entry =
            leaf.entry().ok_or_else(|| EvalError::new("R7011", "The native input has no schema entry."))?;
        // This is the actual schema default, exactly as the ordinary scene
        // reads an unassigned slot; it is not a fabricated frozen value.
        crate::syntax::parse_expr(entry.default)
            .map_err(|_| EvalError::new("R7011", "The native schema default cannot be parsed."))
    }
    pub(crate) fn image(
        &self,
        leaf: Leaf,
        source: &Value,
        endpoints: Option<&NativeImages>,
    ) -> EvalResult<Option<crate::raster::Resolved>> {
        if source.is_none() {
            return Ok(None);
        }
        let actual = self
            .images
            .as_deref()
            .and_then(|images| images.image(leaf, source))
            .or_else(|| endpoints.and_then(|images| images.image(leaf, source)))
            .ok_or_else(|| EvalError::not_implemented("An uncaptured frozen native image source"))?;
        // Like ordinary native paint, an actual unresolved/error source paints
        // nothing. It cannot start a new request after its mounting is gone.
        Ok(actual.ok().flatten())
    }
    #[cfg(test)]
    pub(crate) fn shared_heap(
        values: &Rc<Self>,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        count
            .shared(
                Rc::as_ptr(values) as usize,
                Rc::strong_count(values),
                2 * std::mem::size_of::<usize>() + std::mem::size_of::<Self>(),
                seen,
            )
            .map_or(0, |header| header + values.heap_bytes(count, seen))
    }
    #[cfg(test)]
    pub(crate) fn heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        self.images.as_ref().map_or(0, |images| NativeImages::shared_heap(images, count, seen))
            + self.video.as_ref().map_or(0, |(source, _)| source.bytes(seen, count))
            + count.map(self.values.len(), size_of::<Leaf>(), size_of::<EvalResult<Value>>())
            + self
                .values
                .values()
                .map(|value| match value {
                    Ok(value) => value.bytes(seen, count),
                    Err(error) => error.message.capacity(),
                })
                .sum::<usize>()
    }
}
impl Runtime {
    pub(crate) fn native_values_enabled(&self, thing: crate::value::ThingRef) -> bool {
        self.w
            .thing(thing)
            .and_then(|thing| self.w.program.def(thing.def))
            .is_some_and(|def| !def.leaves.of(crate::leaf!("motion.transition.exit.to")).is_empty())
    }
    /// Destination replacement/pop may retain each actual physical paint
    /// root even without an authored M4 exit. Source lifetime/identity still
    /// belongs to the existing destination mount, never a new namespace.
    pub(crate) fn navigation_snapshot_owner(&self, mut thing: crate::value::ThingRef) -> bool {
        while let Some(parent) = self.w.thing(thing).and_then(|thing| thing.parent) {
            thing = parent;
        }
        self.w.destinations.iter().any(|destination| !destination.overlay && destination.root == thing)
    }
    pub(crate) fn capture_native_values(
        &mut self,
        host: &mut dyn Host,
        thing: crate::value::ThingRef,
        bindings: &[(Leaf, Option<Value>)],
        previous: Option<&NativeValues>,
        painted: NativeGeometry,
    ) -> Option<Rc<NativeValues>> {
        if !self.native_values_enabled(thing) && !self.navigation_snapshot_owner(thing) {
            return None;
        }
        let mut values = BTreeMap::new();
        #[cfg(test)]
        let mut pulls = 0;
        // Real reads win over declarations, independent of call order.
        for (leaf, value) in bindings {
            if let Some(value) = value {
                values.insert(*leaf, Ok(value.clone()));
            }
        }
        for (leaf, _) in bindings {
            if values.contains_key(leaf) {
                continue;
            }
            // The paint record validates these actual conditional inputs too.
            // Preserve a captured error just as faithfully as a typed value.
            if let Some(value) = previous.and_then(|previous| previous.values.get(leaf)) {
                values.insert(*leaf, value.clone());
                continue;
            }
            let presented = presentation::enabled(&self.w, thing, *leaf);
            let mut cx = Self::cx(&mut self.w, host);
            let value = if presented {
                presentation::read(&mut cx, &mut self.g, thing, *leaf)
            } else {
                props::leaf(&mut cx, &mut self.g, thing, *leaf)
            };
            #[cfg(test)]
            {
                pulls += 1;
            }
            // Conditional native bindings carry the actual typed result;
            // a deferred failure is not replaced with a guessed value.
            values.insert(*leaf, value);
        }
        let images = NativeImages::capture(
            &mut self.w.images,
            values.iter().filter_map(|(leaf, value)| value.as_ref().ok().map(|value| (*leaf, value))),
            painted.density,
        );
        let video = self.video(thing).and_then(|media| {
            let source = values.get(&crate::leaf!("content.video.source"))?.as_ref().ok()?.clone();
            Some((source, media))
        });
        Some(Rc::new(NativeValues {
            values,
            geometry: painted,
            images,
            video,
            #[cfg(test)]
            pulls,
        }))
    }
}
