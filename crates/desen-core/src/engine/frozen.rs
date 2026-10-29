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
}
impl Leaves for Inputs<'_> {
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
    pub images: (Option<crate::paint::images::Image>, Option<crate::paint::images::Image>),
}
pub(super) fn project(
    captured: &NativeValues,
    current: &BTreeMap<Leaf, Value>,
    baseline: Rect64,
    rtl: bool,
    targets: &[(Leaf, Value)],
    endpoints: Option<&crate::runtime::native_values::NativeImages>,
) -> EvalResult<Projected> {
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
        coordinate(crate::leaf!("geometry.position.x"), baseline.x)?,
        coordinate(crate::leaf!("geometry.position.y"), baseline.y)?,
        coordinate(crate::leaf!("geometry.size.width"), baseline.width)?.max(0.0),
        coordinate(crate::leaf!("geometry.size.height"), baseline.height)?.max(0.0),
    );
    let mut inputs = Inputs { captured, current, consumed: BTreeSet::new(), fault: None };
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
    if targets.iter().any(|(leaf, _)| leaf.path().starts_with("content.text.")) {
        let text = inputs.leaf(crate::leaf!("content.text.value"));
        let style = super::text::text_style(
            &mut inputs,
            if rtl { crate::layout::Direction::Rtl } else { crate::layout::Direction::Ltr },
        );
        if let Value::Text(text) = text {
            let _ = super::text::text_spans(&mut inputs, &style, &text);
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
    Ok(Projected { frame, visuals, transform, transform_in_motion, z, images })
}

type ImagePair = (Option<crate::paint::images::Image>, Option<crate::paint::images::Image>);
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
    Ok((image, fill_image))
}
pub(super) fn refresh_images(
    captured: &NativeValues,
    current: &BTreeMap<Leaf, Value>,
    frame: Rect64,
    rtl: bool,
    endpoints: Option<&crate::runtime::native_values::NativeImages>,
) -> EvalResult<ImagePair> {
    let mut inputs = Inputs { captured, current, consumed: BTreeSet::new(), fault: None };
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
) -> EvalResult<super::text::ResolvedText> {
    let mut inputs = Inputs { captured, current, consumed: BTreeSet::new(), fault: None };
    let text = super::text::resolve_native(
        &mut inputs,
        if rtl { crate::layout::Direction::Rtl } else { crate::layout::Direction::Ltr },
        display,
        captured.geometry.content_for(frame),
    )?;
    if let Some(error) = inputs.fault {
        return Err(error);
    }
    Ok(text)
}
