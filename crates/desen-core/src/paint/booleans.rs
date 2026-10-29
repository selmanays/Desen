//! Retained native vector-set geometry; the builder alone resolves its boundary.
use super::vectors::{Geometry, PathCommand};
use super::{IDENTITY, Matrix, Paint, Point64, Rect64};
use crate::value::Value;
pub(crate) use boolean::Operation;
use desen_frame::{Command, FillRule, LineCap, LineJoin};
use desen_render_geometry::boolean::{self, Kind};
use desen_render_geometry::geom::Mat3;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Style {
    pub fill: Value,
    pub stroke: Value,
    pub width: f64,
    pub cap: LineCap,
    pub join: LineJoin,
    pub dash: Vec<f64>,
    pub winding: FillRule,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BooleanPaint {
    pub operation: Operation,
    pub style: Style,
    pub shape: Option<Rc<Shape>>,
}
#[derive(Debug, Clone)]
pub(crate) enum Shape {
    Path { geometry: Rc<Geometry>, matrix: Matrix, winding: FillRule },
    Svg { document: Rc<super::svg::Document>, matrix: Matrix },
    Boolean { operation: Operation, children: Vec<Shape> },
    Transformed { matrix: Matrix, shape: Rc<Shape> },
}
impl PartialEq for Shape {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Path { geometry: a, matrix: am, winding: aw },
                Self::Path { geometry: b, matrix: bm, winding: bw },
            ) => Rc::ptr_eq(a, b) && am == bm && aw == bw,
            (Self::Svg { document: a, matrix: am }, Self::Svg { document: b, matrix: bm }) => {
                Rc::ptr_eq(a, b) && am == bm
            }
            (Self::Boolean { operation: a, children: ac }, Self::Boolean { operation: b, children: bc }) => {
                a == b && ac == bc
            }
            (Self::Transformed { matrix: am, shape: a }, Self::Transformed { matrix: bm, shape: b }) => {
                am == bm && Rc::ptr_eq(a, b)
            }
            _ => false,
        }
    }
}
/// A cache belongs to exactly one native mount's NodeSlots. Inputs retain actual
/// immutable geometry, never a second scene/source or an authored list copy.
#[derive(Debug)]
pub(crate) struct Retained {
    shape: Rc<Shape>,
    device: Matrix,
    device_to_layer: Matrix,
    pub contours: Vec<Vec<[f64; 2]>>,
    pub bounds: Option<Rect64>,
}
impl Retained {
    pub(crate) fn matches(&self, shape: &Rc<Shape>, device: &Matrix, device_to_layer: &Matrix) -> bool {
        Rc::ptr_eq(&self.shape, shape) && self.device == *device && self.device_to_layer == *device_to_layer
    }
    pub(crate) fn prepare(shape: Rc<Shape>, device: Matrix, device_to_layer: Matrix) -> Result<Self, String> {
        let input = shape.input();
        let boundary = boolean::boundary(&input, &Mat3(device))?;
        let inverse = Mat3(device_to_layer);
        let mut contours = Vec::with_capacity(boundary.contours.len());
        let mut bounds = None::<[f64; 4]>;
        for contour in boundary.contours {
            let mut local = Vec::with_capacity(contour.len());
            for point in contour {
                let p = inverse.map_h(point[0], point[1]);
                if p[2] == 0.0 || !p.iter().all(|x| x.is_finite()) {
                    return Err("Vector result cannot map into its actual owner layer".into());
                }
                let point = [p[0] / p[2], p[1] / p[2]];
                if !point.iter().all(|x| x.is_finite()) {
                    return Err("Non-finite vector result coordinate".into());
                }
                bounds = Some(match bounds {
                    None => [point[0], point[1], point[0], point[1]],
                    Some([x0, y0, x1, y1]) => {
                        [x0.min(point[0]), y0.min(point[1]), x1.max(point[0]), y1.max(point[1])]
                    }
                });
                local.push(point);
            }
            contours.push(local);
        }
        Ok(Self {
            shape,
            device,
            device_to_layer,
            contours,
            bounds: bounds.map(|[x0, y0, x1, y1]| Rect64::new(x0, y0, x1 - x0, y1 - y0)),
        })
    }
    pub(crate) fn commands(&self) -> Vec<Command> {
        let mut out = Vec::new();
        for contour in &self.contours {
            let Some((first, tail)) = contour.split_first() else { continue };
            let point = |p: [f64; 2]| super::geom::frame_point(Point64::new(p[0], p[1]));
            out.push(Command::Move(point(*first)));
            out.extend(tail.iter().map(|p| Command::Line(point(*p))));
            out.push(Command::Close);
        }
        out
    }
    #[cfg(test)]
    pub(crate) fn heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        self.contours.capacity() * std::mem::size_of::<Vec<[f64; 2]>>()
            + self.contours.iter().map(|c| c.capacity() * std::mem::size_of::<[f64; 2]>()).sum::<usize>()
            + Shape::shared_heap(&self.shape, count, seen)
    }
}
impl Style {
    pub(crate) fn paints(&self, bounds: Rect64) -> (Option<Paint>, Option<super::vectors::Stroke>) {
        let fill = super::resolve_paint(&self.fill, bounds.width, bounds.height);
        let stroke = super::resolve_paint(&self.stroke, bounds.width, bounds.height)
            .filter(|_| self.width > 0.0)
            .map(|paint| super::vectors::Stroke {
                paint,
                width: self.width,
                cap: self.cap,
                join: self.join,
                dash: self.dash.clone(),
                miter: 4.0,
                offset: 0.0,
            });
        (fill, stroke)
    }
    #[cfg(test)]
    fn heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        self.fill.bytes(seen, count)
            + self.stroke.bytes(seen, count)
            + self.dash.capacity() * std::mem::size_of::<f64>()
    }
}
impl BooleanPaint {
    #[cfg(test)]
    pub(crate) fn heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        self.shape.as_ref().map_or(0, |shape| Shape::shared_heap(shape, count, seen))
            + self.style.heap_bytes(count, seen)
    }
}
fn commands(geometry: &Geometry) -> Vec<Command> {
    let point = super::geom::frame_point;
    geometry
        .commands
        .iter()
        .filter_map(|command| {
            Some(match *command {
                PathCommand::Move(p) => Command::Move(point(p)),
                PathCommand::Line(p) => Command::Line(point(p)),
                PathCommand::Quad(c, p) => Command::Quad(point(c), point(p)),
                PathCommand::Conic(c, p, w) => Command::Conic(point(c), point(p), super::geom::f32_of(w)),
                PathCommand::Cubic(c, d, p) => Command::Cubic(point(c), point(d), point(p)),
                PathCommand::Close => Command::Close,
                PathCommand::Arc { .. } => return None,
            })
        })
        .collect()
}
impl Shape {
    /// A native operand's border-local geometry, with the exact matrix emitted
    /// by the current builder stack. Fill colors/strokes are deliberately not
    /// substituted for the mathematical vector shape.
    pub(crate) fn node(node: &super::tree::NodeData, origin: Point64, device: Matrix) -> Option<Self> {
        if let Some(shape) = node.boolean.as_ref().and_then(|paint| paint.shape.as_ref()) {
            return Some(Self::Transformed { matrix: device, shape: shape.clone() });
        }
        if let Some(source) = &node.svg {
            let mut matrix = source.matrix();
            matrix[2] += origin.x;
            matrix[5] += origin.y;
            return Some(Self::Svg {
                document: source.document.clone(),
                matrix: super::geom::multiply(&device, &matrix),
            });
        }
        let vector = node.vector.as_ref()?;
        let origin = vector.origin.offset(origin);
        Some(Self::Path {
            geometry: vector.geometry.clone(),
            winding: vector.winding,
            matrix: super::geom::multiply(&device, &super::geom::translation(origin)),
        })
    }
    fn input(&self) -> boolean::Shape {
        match self {
            Self::Path { geometry, matrix, winding } => boolean::Shape {
                matrix: Mat3(*matrix),
                kind: Kind::Path { commands: commands(geometry), winding: *winding },
            },
            Self::Boolean { operation, children } => boolean::Shape {
                matrix: Mat3::IDENTITY,
                kind: Kind::Boolean {
                    operation: *operation,
                    children: children.iter().map(Self::input).collect(),
                },
            },
            Self::Transformed { matrix, shape } => {
                let mut input = shape.input();
                input.matrix = Mat3(*matrix).mul(&input.matrix);
                input
            }
            Self::Svg { document, matrix } => {
                let mut parents = Vec::<Matrix>::new();
                let mut clips = Vec::<Option<(Matrix, Rect64)>>::new();
                let mut children = Vec::new();
                let clip_shape = |matrix: Matrix, v: Rect64| {
                    let p = |x, y| super::geom::frame_point(Point64::new(x, y));
                    boolean::Shape {
                        matrix: Mat3(matrix),
                        kind: Kind::Path {
                            winding: FillRule::NonZero,
                            commands: vec![
                                Command::Move(p(v.x, v.y)),
                                Command::Line(p(v.right(), v.y)),
                                Command::Line(p(v.right(), v.bottom())),
                                Command::Line(p(v.x, v.bottom())),
                                Command::Close,
                            ],
                        },
                    }
                };
                for element in &document.elements {
                    parents.truncate(element.depth);
                    clips.truncate(element.depth);
                    let parent = parents.last().copied().unwrap_or(IDENTITY);
                    let local = super::geom::multiply(&parent, &element.matrix);
                    parents.push(local);
                    clips.push(element.clip.map(|clip| (local, clip)));
                    if !matches!(element.style.fill, super::svg::Ink::None)
                        && let Some(geometry) = &element.geometry
                    {
                        let mut path = boolean::Shape {
                            matrix: Mat3(local),
                            kind: Kind::Path { commands: commands(geometry), winding: element.style.winding },
                        };
                        for &(matrix, clip) in clips.iter().flatten() {
                            path = boolean::Shape {
                                matrix: Mat3::IDENTITY,
                                kind: Kind::Boolean {
                                    operation: Operation::Intersect,
                                    children: vec![path, clip_shape(matrix, clip)],
                                },
                            };
                        }
                        children.push(path);
                    }
                }
                let v = document.view_box;
                let p = |x, y| super::geom::frame_point(Point64::new(x, y));
                let clip = boolean::Shape {
                    matrix: Mat3::IDENTITY,
                    kind: Kind::Path {
                        winding: FillRule::NonZero,
                        commands: vec![
                            Command::Move(p(v.x, v.y)),
                            Command::Line(p(v.right(), v.y)),
                            Command::Line(p(v.right(), v.bottom())),
                            Command::Line(p(v.x, v.bottom())),
                            Command::Close,
                        ],
                    },
                };
                let union = boolean::Shape {
                    matrix: Mat3::IDENTITY,
                    kind: Kind::Boolean { operation: Operation::Union, children },
                };
                boolean::Shape {
                    matrix: Mat3(*matrix),
                    kind: Kind::Boolean { operation: Operation::Intersect, children: vec![union, clip] },
                }
            }
        }
    }
    #[cfg(test)]
    pub(crate) fn shared_heap(
        value: &Rc<Self>,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        count
            .shared(
                Rc::as_ptr(value) as usize,
                Rc::strong_count(value),
                2 * size_of::<usize>() + size_of::<Self>(),
                seen,
            )
            .map_or(0, |header| header + value.heap_bytes(count, seen))
    }
    #[cfg(test)]
    fn heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        match self {
            Self::Path { geometry, .. } => Geometry::shared_heap(geometry, count, seen),
            Self::Svg { .. } => 0, // Document._allocation is the source Catalog Memory owner, retained through Rc.
            Self::Transformed { shape, .. } => Self::shared_heap(shape, count, seen),
            Self::Boolean { children, .. } => {
                children.capacity() * std::mem::size_of::<Shape>()
                    + children.iter().map(|c| c.heap_bytes(count, seen)).sum::<usize>()
            }
        }
    }
}
