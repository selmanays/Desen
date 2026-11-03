//! Frozen values use the same typed visual resolver as ordinary native paint.
use super::style::Leaves;
use crate::eval::{EvalError, EvalResult};
use crate::paint::{Rect64, VisualStyle};
use crate::runtime::native_values::NativeValues;
use crate::schema::Leaf;
use crate::value::Value;
use std::collections::{BTreeMap, BTreeSet};

struct Inputs<'a> {
    captured: &'a NativeValues,
    current: &'a BTreeMap<Leaf, Value>,
    consumed: BTreeSet<Leaf>,
    fault: Option<EvalError>,
    shaping_errors: Vec<crate::text::FontError>,
    endpoints: Option<&'a crate::runtime::native_values::NativeImages>,
}
impl Leaves for Inputs<'_> {
    fn shaping_error(&mut self, error: crate::text::FontError) {
        self.shaping_errors.push(error);
    }

    fn canvas_picture(
        &mut self,
        source: &Value,
        _density: f64,
    ) -> EvalResult<Option<crate::raster::Resolved>> {
        self.captured.canvas_picture(source, self.endpoints)
    }

    fn vector_document(
        &mut self,
        source: &Value,
    ) -> EvalResult<Option<std::rc::Rc<crate::paint::svg::Document>>> {
        self.captured.vector_document(source, self.endpoints)
    }

    fn leaf(&mut self, leaf: Leaf) -> Value {
        self.consumed.insert(leaf);
        match self.current.get(&leaf).cloned().map(Ok).unwrap_or_else(|| self.captured.read(leaf)) {
            Ok(value) => value,
            Err(error) => {
                // The native result is rejected before append if this fails;
                // this sentinel never becomes a committed paint value.
                self.fault.get_or_insert(error);
                Value::None
            }
        }
    }
    fn consumes(&mut self, leaf: Leaf) {
        self.consumed.insert(leaf);
    }
}

pub(super) struct Projected {
    pub frame: Rect64,
    pub visuals: VisualStyle,
    pub transform: Option<[f64; 9]>,
    pub transform_in_motion: bool,
    pub z: f64,
    pub vector: Option<crate::paint::Vector>,
    pub canvas: Option<std::rc::Rc<crate::paint::canvas::Drawing>>,
    pub svg: Option<crate::paint::svg::SourcePaint>,
    pub boolean: Option<crate::paint::booleans::BooleanPaint>,
    pub images: ImagePair,
    pub controls: crate::paint::ControlPaint,
    pub shaping_errors: Vec<crate::text::FontError>,
}
pub(super) struct ProjectionResources<'a> {
    pub(super) endpoints: Option<&'a crate::runtime::native_values::NativeImages>,
    pub(super) previous_vector: Option<&'a crate::paint::Vector>,
    pub(super) fonts: Option<&'a crate::text::FontRegistry>,
}

pub(super) fn project(
    captured: &NativeValues,
    current: &BTreeMap<Leaf, Value>,
    baseline: &crate::paint::NodeData,
    rtl: bool,
    targets: &[(Leaf, Value)],
    resources: ProjectionResources<'_>,
) -> EvalResult<Projected> {
    let ProjectionResources { endpoints, previous_vector, fonts } = resources;
    // These four are the normative M2 frame channel, not a visual-property
    // whitelist. All other fields go through the ordinary typed native owner.
    let coordinate = |leaf, old| -> EvalResult<f64> {
        match current.get(&leaf) {
            Some(Value::Number(value)) if value.is_finite() => Ok(*value),
            None => Ok(old),
            _ => Err(EvalError::new("R7004", "The frozen frame coordinate is not finite.")),
        }
    };
    let frame = Rect64::new(
        coordinate(crate::leaf!("geometry.position.x"), baseline.rect.x)?,
        coordinate(crate::leaf!("geometry.position.y"), baseline.rect.y)?,
        coordinate(crate::leaf!("geometry.size.width"), baseline.rect.width)?.max(0.0),
        coordinate(crate::leaf!("geometry.size.height"), baseline.rect.height)?.max(0.0),
    );
    let mut inputs = Inputs {
        captured,
        current,
        consumed: BTreeSet::new(),
        fault: None,
        shaping_errors: Vec::new(),
        endpoints,
    };
    let visuals = super::style::visuals(&mut inputs, rtl, frame.width, frame.height);
    let raw_transform = super::style::transform(&mut inputs);
    let matrix = crate::layout::resolve_transform(
        raw_transform.as_ref(),
        crate::layout::Size::new(frame.width, frame.height),
    );
    let transform_in_motion = targets.iter().any(|(leaf, _)| super::style::TRANSFORM_INPUTS.contains(leaf));
    let transform = (transform_in_motion || !matrix.is_identity()).then_some(matrix.0);
    let z = super::style::z(&mut inputs);
    let images = image_channels(&mut inputs, frame, rtl, endpoints)?;
    let vector = super::vector::read(
        &mut inputs,
        captured.geometry.content_for(frame),
        previous_vector.map(|vector| &vector.geometry),
    )?;
    let canvas = super::canvas::read(
        &mut inputs,
        fonts,
        if rtl { crate::layout::Direction::Rtl } else { crate::layout::Direction::Ltr },
        captured.geometry.density,
        captured.geometry.content_for(frame),
        None,
    )?
    .map(|canvas| canvas.drawing.clone());
    let svg = vector.svg;
    let boolean = vector.boolean;
    let vector = vector.paint;
    for leaf in super::style::CONTROL_INPUTS {
        inputs.consumes(leaf);
    }
    let caret_width = baseline
        .text
        .as_ref()
        .filter(|text| text.caret.is_some() || !text.touch_carets.is_empty())
        .map(|_| super::text::caret_width(&mut inputs));
    let caret_color = baseline
        .text
        .as_ref()
        .filter(|text| text.caret.is_some())
        .map(|_| super::text::caret_color(&mut inputs));
    let scrollbar = baseline.scrollbars.as_ref().map(|_| super::style::scrollbar_paint(&mut inputs));
    let controls = crate::paint::ControlPaint { caret_width, caret_color, scrollbar };
    if targets.iter().any(|(leaf, _)| leaf.path().starts_with("content.text.")) {
        let text = inputs.leaf(crate::leaf!("content.text.value"));
        let fonts =
            fonts.ok_or_else(|| EvalError::new("R7011", "The frozen font registry is unavailable."))?;
        let style = super::text::text_style(
            &mut inputs,
            if rtl { crate::layout::Direction::Rtl } else { crate::layout::Direction::Ltr },
            fonts,
        )?;
        if let Value::Text(text) = text {
            let _ = super::text::text_spans(&mut inputs, &style, &text, fonts)?;
        }
        let _ = super::text::TextPaintStyle::read(&mut inputs, false);
    }
    if let Some(error) = inputs.fault {
        return Err(error);
    }
    for (leaf, _) in targets {
        if !crate::motion::progress::frame_leaf(*leaf) && !inputs.consumed.contains(leaf) {
            return Err(EvalError::not_implemented(&format!(
                "Native frozen projection of `{}`",
                leaf.path()
            )));
        }
    }
    Ok(Projected {
        frame,
        visuals,
        transform,
        transform_in_motion,
        z,
        images,
        controls,
        shaping_errors: inputs.shaping_errors,
        vector,
        canvas,
        svg,
        boolean,
    })
}

type ImagePair = (
    Option<crate::paint::images::Image>,
    Option<crate::paint::images::Image>,
    Option<crate::paint::images::Image>,
);
fn image_channels(
    inputs: &mut Inputs<'_>,
    frame: Rect64,
    rtl: bool,
    endpoints: Option<&crate::runtime::native_values::NativeImages>,
) -> EvalResult<ImagePair> {
    let captured = inputs.captured;
    for leaf in super::style::IMAGE_INPUTS {
        inputs.consumes(leaf);
    }
    let source = inputs.leaf(crate::leaf!("content.image.source"));
    let image = captured.image(crate::leaf!("content.image.source"), &source, endpoints)?.and_then(|image| {
        super::style::content_image(inputs, &image, captured.geometry.content_for(frame), rtl)
    });
    let source = inputs.leaf(crate::leaf!("appearance.fill.image.source"));
    let fill_image = match captured.image(crate::leaf!("appearance.fill.image.source"), &source, endpoints)? {
        Some(image) => super::style::fill_image(inputs, &image, frame, rtl)?,
        None => None,
    };
    for leaf in super::style::VIDEO_INPUTS {
        inputs.consumes(leaf);
    }
    let source = inputs.leaf(crate::leaf!("content.video.source"));
    let video = captured.video(&source).and_then(|media| {
        super::style::content_video(inputs, media, captured.geometry.content_for(frame), rtl)
    });
    Ok((image, fill_image, video))
}
pub(super) fn refresh_images(
    captured: &NativeValues,
    current: &BTreeMap<Leaf, Value>,
    frame: Rect64,
    rtl: bool,
    endpoints: Option<&crate::runtime::native_values::NativeImages>,
) -> EvalResult<ImagePair> {
    let mut inputs = Inputs {
        captured,
        current,
        consumed: BTreeSet::new(),
        fault: None,
        shaping_errors: Vec::new(),
        endpoints: None,
    };
    let images = image_channels(&mut inputs, frame, rtl, endpoints)?;
    if let Some(error) = inputs.fault {
        return Err(error);
    };
    Ok(images)
}

/// Resolve through the normal typed text owner, after the source has closed.
pub(super) fn text(
    captured: &NativeValues,
    current: &BTreeMap<Leaf, Value>,
    frame: Rect64,
    rtl: bool,
    display: &super::text::CapturedText,
    fonts: Option<&crate::text::FontRegistry>,
) -> EvalResult<super::text::ResolvedText> {
    let mut inputs = Inputs {
        captured,
        current,
        consumed: BTreeSet::new(),
        fault: None,
        shaping_errors: Vec::new(),
        endpoints: None,
    };
    let text = super::text::resolve_native(
        &mut inputs,
        if rtl { crate::layout::Direction::Rtl } else { crate::layout::Direction::Ltr },
        display,
        captured.geometry.content_for(frame),
        fonts.ok_or_else(|| EvalError::new("R7011", "The frozen font registry is unavailable."))?,
    )?;
    if let Some(error) = inputs.fault {
        return Err(error);
    }
    Ok(text)
}
