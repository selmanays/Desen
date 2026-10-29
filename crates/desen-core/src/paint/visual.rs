//! Native resolved visual values, shared by live and frozen paint.
#[derive(Debug, Clone, PartialEq)]
pub struct VisualStyle {
    pub fill_color: Option<desen_frame::Rgba8>,
    pub fill_gradient: Option<crate::paint::Gradient>,
    pub shadows: Vec<crate::paint::Shadow>,
    pub filters: Vec<crate::paint::Filter>,
    pub blend: desen_frame::Blend,
    pub blur: f64,
    pub backdrop: Option<crate::paint::Backdrop>,
    /// Physical radii (top-left, top-right, bottom-right, bottom-left) in px;
    /// PA1's reduction is left to paint.
    pub radii: [f64; 4],
    pub border: Option<crate::paint::Border>,
    pub clipping: bool,
    pub opacity: f64,
}

impl VisualStyle {
    #[cfg(test)]
    pub(crate) fn heap_bytes(&self) -> usize {
        fn paint(value: &crate::paint::Paint) -> usize {
            match value {
                crate::paint::Paint::Solid(_) => 0,
                crate::paint::Paint::Gradient(value) => {
                    std::mem::size_of::<crate::paint::Gradient>()
                        + value.stops.capacity() * std::mem::size_of::<crate::paint::GradientStop>()
                }
            }
        }
        self.shadows.capacity() * std::mem::size_of::<crate::paint::Shadow>()
            + self.filters.capacity() * std::mem::size_of::<crate::paint::Filter>()
            + self
                .fill_gradient
                .as_ref()
                .map_or(0, |value| value.stops.capacity() * std::mem::size_of::<crate::paint::GradientStop>())
            + self.border.as_ref().map_or(0, |value| paint(&value.paint))
    }
}
