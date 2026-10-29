//! The Frame: core → renderer (spec 09 §3).

/// A non-premultiplied sRGB colour with 8-bit channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    pub const TRANSPARENT: Rgba8 = Rgba8 { r: 0, g: 0, b: 0, a: 0 };

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Rgba8 { r, g, b, a }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Rect { x, y, width, height }
    }
}

/// Frame size in device pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

/// Corner radii: top-left, top-right, bottom-right, bottom-left.
pub type Radii = [Point; 4];

pub const NO_RADII: Radii = [Point { x: 0.0, y: 0.0 }; 4];

/// A row-major 3×3 matrix mapping a layer's space to its parent's space.
pub type Transform = [f32; 9];

pub const IDENTITY: Transform = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub size: Size,
    pub root: Layer,
    pub resources: Resources,
    /// Device px rectangles covering every pixel that may differ from the previous frame.
    pub damage: Vec<Rect>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Resources {
    pub add: Vec<Resource>,
    pub remove: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub id: u64,
    pub transform: Transform,
    pub opacity: f32,
    pub blend: Blend,
    pub blur: f32,
    pub filters: Vec<Filter>,
    pub backdrop: Option<Backdrop>,
    pub clip: Option<Clip>,
    pub mask: Option<Box<Layer>>,
    pub parts: Vec<Part>,
}

impl Layer {
    /// A plain layer: identity transform, fully opaque, no effects.
    pub fn plain(id: u64) -> Self {
        Layer {
            id,
            transform: IDENTITY,
            opacity: 1.0,
            blend: Blend::Normal,
            blur: 0.0,
            filters: Vec::new(),
            backdrop: None,
            clip: None,
            mask: None,
            parts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Backdrop {
    pub rect: Rect,
    pub radii: Radii,
    pub blur: f32,
    pub saturation: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    pub rect: Rect,
    pub radii: Radii,
}

/// W3C compositing blend modes; `HueSaturation` is W3C's `color` mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Blend {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    HueSaturation,
    Luminosity,
}

/// A layer filter with its resolved amount.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Filter {
    pub kind: FilterKind,
    pub amount: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FilterKind {
    Brightness,
    Contrast,
    Grayscale,
    HueRotate,
    Invert,
    Saturate,
    Sepia,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub id: u64,
    pub kind: PartKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PartKind {
    Rect(RectPart),
    Text(TextPart),
    Image(ImagePart),
    Path(PathPart),
    Layer(Box<Layer>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RectPart {
    pub bounds: Rect,
    pub radii: Radii,
    pub fill: Option<Paint>,
    pub borders: Borders,
    pub shadows: Vec<Shadow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Borders {
    pub top: Border,
    pub right: Border,
    pub bottom: Border,
    pub left: Border,
}

impl Borders {
    pub fn none() -> Self {
        let border = Border::none();
        Borders { top: border.clone(), right: border.clone(), bottom: border.clone(), left: border }
    }

    pub fn uniform(border: Border) -> Self {
        Borders { top: border.clone(), right: border.clone(), bottom: border.clone(), left: border }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Border {
    pub width: f32,
    pub paint: Paint,
    pub style: BorderStyle,
}

impl Border {
    pub fn none() -> Self {
        Border { width: 0.0, paint: Paint::Solid(Rgba8::TRANSPARENT), style: BorderStyle::Solid }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BorderStyle {
    Solid,
    Dashed,
    Dotted,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Rgba8,
    pub inset: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextPart {
    pub glyphs: Vec<PositionedGlyph>,
    /// Pixels per em.
    pub size: f32,
    pub paint: Paint,
    pub stroke: Option<TextStroke>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionedGlyph {
    /// A glyph resource id.
    pub glyph: u64,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextStroke {
    pub paint: Paint,
    pub width: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImagePart {
    pub image: u64,
    pub source: Rect,
    pub dest: Rect,
    pub sampling: Sampling,
    pub addressing: ImageAddress,
}

/// Source-coordinate addressing; Repeat wraps the full immutable image
/// resource while the destination rectangle remains the actual paint clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ImageAddress {
    #[default]
    Clamp,
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sampling {
    Smooth,
    Pixelated,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PathPart {
    pub commands: Vec<Command>,
    pub fill_rule: FillRule,
    pub fill: Option<Paint>,
    pub stroke: Option<Stroke>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FillRule {
    NonZero,
    EvenOdd,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f32,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter: f32,
    pub dash: Vec<f32>,
    pub offset: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineCap {
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineJoin {
    Miter,
    Round,
    Bevel,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    /// Rational quadratic: control, end, positive middle weight; endpoint weights are one.
    Conic(Point, Point, f32),
    Cubic(Point, Point, Point),
    Close,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    Solid(Rgba8),
    Gradient(Gradient),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    pub stops: Vec<GradientStop>,
    pub kind: GradientKind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    pub at: f32,
    pub color: Rgba8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GradientKind {
    Linear {
        from: Point,
        to: Point,
    },
    Radial {
        center: Point,
        radius: f32,
    },
    /// `start` is in degrees, clockwise from the top.
    Angular {
        center: Point,
        start: f32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Resource {
    Glyph(GlyphResource),
    Image(ImageResource),
    Media(MediaResource),
}

impl Resource {
    pub fn id(&self) -> u64 {
        match self {
            Resource::Glyph(glyph) => glyph.id,
            Resource::Image(image) => image.id,
            Resource::Media(media) => media.id,
        }
    }
}

/// A glyph outline in em units (y grows downward, like every other space).
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphResource {
    pub id: u64,
    pub commands: Vec<Command>,
    pub color_layers: Option<Vec<ColorLayer>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColorLayer {
    pub commands: Vec<Command>,
    pub color: LayerColor,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LayerColor {
    Rgba(Rgba8),
    Foreground,
}

/// Premultiplied RGBA8 pixels, row-major.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageResource {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaResource {
    pub id: u64,
    pub width: u32,
    pub height: u32,
}
