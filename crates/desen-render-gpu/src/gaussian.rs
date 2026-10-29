//! A deterministic finite-support Gaussian for premultiplied channels.
//! The platform checks actual buffer capacity before materializing weights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GaussianError {
    NonFinite,
    Range,
    Allocation,
}
#[derive(Debug, Clone, Copy)]
pub struct Gaussian {
    sigma: f64,
    radius: u32,
}
impl Gaussian {
    pub fn new(sigma: f64) -> Result<Self, GaussianError> {
        if !sigma.is_finite() || sigma < 0.0 {
            return Err(GaussianError::NonFinite);
        }
        let radius = if sigma == 0.0 { 0.0 } else { (3.0 * sigma).ceil().max(1.0) };
        if !radius.is_finite() || radius > f64::from(i32::MAX) {
            return Err(GaussianError::Range);
        }
        let radius = radius as u32;
        let count = radius.checked_mul(2).and_then(|n| n.checked_add(1)).ok_or(GaussianError::Range)?;
        usize::try_from(count)
            .ok()
            .and_then(|n| n.checked_mul(std::mem::size_of::<f32>()))
            .filter(|n| *n <= isize::MAX as usize)
            .ok_or(GaussianError::Range)?;
        Ok(Self { sigma, radius })
    }
    pub fn radius(self) -> u32 {
        self.radius
    }
    pub fn byte_len(self) -> Result<usize, GaussianError> {
        usize::try_from(self.radius)
            .ok()
            .and_then(|n| n.checked_mul(2))
            .and_then(|n| n.checked_add(1))
            .and_then(|n| n.checked_mul(std::mem::size_of::<f32>()))
            .ok_or(GaussianError::Range)
    }
    pub fn weights(self) -> Result<Vec<f32>, GaussianError> {
        let count = self.byte_len()? / std::mem::size_of::<f32>();
        let mut weights = Vec::new();
        weights.try_reserve_exact(count).map_err(|_| GaussianError::Allocation)?;
        if self.radius == 0 {
            weights.push(1.0);
            return Ok(weights);
        }
        let radius = i64::from(self.radius);
        let mut total = 0.0f64;
        for offset in -radius..=radius {
            let scaled = offset as f64 / self.sigma;
            let weight = exp_neg(scaled * scaled * 0.5);
            total += weight;
            weights.push(weight as f32);
        }
        let inverse = (1.0 / total) as f32;
        for weight in &mut weights {
            *weight *= inverse;
        }
        Ok(weights)
    }
}
// IEEE operations only, matching the existing CPU Gaussian definition.
fn exp_neg(x: f64) -> f64 {
    if !(0.0..=64.0).contains(&x) {
        return if x > 64.0 { 0.0 } else { 1.0 };
    }
    let mut reduced = x;
    let mut squares = 0;
    while reduced >= 0.5 {
        reduced *= 0.5;
        squares += 1;
    }
    let (mut term, mut sum) = (1.0f64, 1.0f64);
    for k in 1..=20 {
        term *= -reduced / f64::from(k);
        sum += term;
    }
    for _ in 0..squares {
        sum *= sum;
    }
    sum
}
