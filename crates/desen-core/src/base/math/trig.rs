//! Trigonometric functions in radians (msun ports) and the degree-based
//! functions of spec 05 §15.1.

use super::rem_pio2::rem_pio2;
use super::{clear_low_word, fmod, high_word, low_word, two_product};

const S1: f64 = -1.66666666666666324348e-01;
const S2: f64 = 8.33333333332248946124e-03;
const S3: f64 = -1.98412698298579493134e-04;
const S4: f64 = 2.75573137070700676789e-06;
const S5: f64 = -2.50507602534068634195e-08;
const S6: f64 = 1.58969099521155010221e-10;

/// sin(x + y) for |x + y| <= π/4, |y| tiny.
fn kernel_sin(x: f64, y: f64) -> f64 {
    let z = x * x;
    let w = z * z;
    let r = S2 + z * (S3 + z * S4) + z * w * (S5 + z * S6);
    let v = z * x;
    x - ((z * (0.5 * y - v * r) - y) - v * S1)
}

const C1: f64 = 4.16666666666666019037e-02;
const C2: f64 = -1.38888888888741095749e-03;
const C3: f64 = 2.48015872894767294178e-05;
const C4: f64 = -2.75573143513906633035e-07;
const C5: f64 = 2.08757232129817482790e-09;
const C6: f64 = -1.13596475577881948265e-11;

/// cos(x + y) for |x + y| <= π/4, |y| tiny.
fn kernel_cos(x: f64, y: f64) -> f64 {
    let z = x * x;
    let w = z * z;
    let r = z * (C1 + z * (C2 + z * C3)) + w * w * (C4 + z * (C5 + z * C6));
    let hz = 0.5 * z;
    let w = 1.0 - hz;
    w + (((1.0 - w) - hz) + (z * r - x * y))
}

const T: [f64; 13] = [
    3.33333333333334091986e-01,
    1.33333333333201242699e-01,
    5.39682539762260521377e-02,
    2.18694882948595424599e-02,
    8.86323982359930005737e-03,
    3.59207910759131235356e-03,
    1.45620945432529025516e-03,
    5.88041240820264096874e-04,
    2.46463134818469906812e-04,
    7.81794442939557092300e-05,
    7.14072491382608190305e-05,
    -1.85586374855275456654e-05,
    2.59073051863633712884e-05,
];
const PIO4: f64 = std::f64::consts::FRAC_PI_4;
const PIO4_LO: f64 = 3.06161699786838301793e-17;

/// tan(x + y) for |x + y| <= π/4, or −1/tan when `odd`.
fn kernel_tan(x: f64, y: f64, odd: bool) -> f64 {
    let (mut x, mut y) = (x, y);
    let hx = high_word(x);
    let big = hx & 0x7fff_ffff >= 0x3fe5_9428; // |x| >= 0.6744
    let negative = hx >> 31 != 0;
    if big {
        if negative {
            x = -x;
            y = -y;
        }
        x = (PIO4 - x) + (PIO4_LO - y);
        y = 0.0;
    }
    let z = x * x;
    let w = z * z;
    let r = T[1] + w * (T[3] + w * (T[5] + w * (T[7] + w * (T[9] + w * T[11]))));
    let v = z * (T[2] + w * (T[4] + w * (T[6] + w * (T[8] + w * (T[10] + w * T[12])))));
    let s = z * x;
    let r = y + z * (s * (r + v) + y) + s * T[0];
    let w = x + r;
    if big {
        let s = if odd { -1.0 } else { 1.0 };
        let v = s - 2.0 * (x + (r - w * w / (w + s)));
        return if negative { -v } else { v };
    }
    if !odd {
        return w;
    }
    // −1/(x + r) computed carefully: the plain division has up to 2 ulp error.
    let w0 = clear_low_word(w);
    let v = r - (w0 - x);
    let a = -1.0 / w;
    let a0 = clear_low_word(a);
    a0 + a * (1.0 + a0 * w0 + a0 * v)
}

/// The sine of `x` radians.
pub fn sin(x: f64) -> f64 {
    let ix = high_word(x) & 0x7fff_ffff;
    if ix <= 0x3fe9_21fb {
        // |x| ~< π/4.
        if ix < 0x3e50_0000 {
            // |x| < 2^-26: sin(x) rounds to x.
            return x;
        }
        return kernel_sin(x, 0.0);
    }
    if ix >= 0x7ff0_0000 {
        return f64::NAN;
    }
    let (n, y0, y1) = rem_pio2(x);
    match n & 3 {
        0 => kernel_sin(y0, y1),
        1 => kernel_cos(y0, y1),
        2 => -kernel_sin(y0, y1),
        _ => -kernel_cos(y0, y1),
    }
}

/// The cosine of `x` radians.
pub fn cos(x: f64) -> f64 {
    let ix = high_word(x) & 0x7fff_ffff;
    if ix <= 0x3fe9_21fb {
        if ix < 0x3e46_a09e {
            // |x| < 2^-27·√2: cos(x) rounds to 1.
            return 1.0;
        }
        return kernel_cos(x, 0.0);
    }
    if ix >= 0x7ff0_0000 {
        return f64::NAN;
    }
    let (n, y0, y1) = rem_pio2(x);
    match n & 3 {
        0 => kernel_cos(y0, y1),
        1 => -kernel_sin(y0, y1),
        2 => -kernel_cos(y0, y1),
        _ => kernel_sin(y0, y1),
    }
}

/// The tangent of `x` radians.
pub fn tan(x: f64) -> f64 {
    let ix = high_word(x) & 0x7fff_ffff;
    if ix <= 0x3fe9_21fb {
        if ix < 0x3e40_0000 {
            // |x| < 2^-27.
            return x;
        }
        return kernel_tan(x, 0.0, false);
    }
    if ix >= 0x7ff0_0000 {
        return f64::NAN;
    }
    let (n, y0, y1) = rem_pio2(x);
    kernel_tan(y0, y1, n & 1 != 0)
}

const PIO2_HI: f64 = std::f64::consts::FRAC_PI_2;
const PIO2_LO: f64 = 6.12323399573676603587e-17;
const PS0: f64 = 1.66666666666666657415e-01;
const PS1: f64 = -3.25565818622400915405e-01;
const PS2: f64 = 2.01212532134862925881e-01;
const PS3: f64 = -4.00555345006794114027e-02;
const PS4: f64 = 7.91534994289814532176e-04;
const PS5: f64 = 3.47933107596021167570e-05;
const QS1: f64 = -2.40339491173441421878e+00;
const QS2: f64 = 2.02094576023350569471e+00;
const QS3: f64 = -6.88283971605453293030e-01;
const QS4: f64 = 7.70381505559019352791e-02;

/// The rational approximation shared by `asin` and `acos`.
fn asin_rational(z: f64) -> f64 {
    let p = z * (PS0 + z * (PS1 + z * (PS2 + z * (PS3 + z * (PS4 + z * PS5)))));
    let q = 1.0 + z * (QS1 + z * (QS2 + z * (QS3 + z * QS4)));
    p / q
}

/// The arcsine in radians, in [−π/2, π/2].
pub fn asin(x: f64) -> f64 {
    let hx = high_word(x);
    let ix = hx & 0x7fff_ffff;
    if ix >= 0x3ff0_0000 {
        if (ix - 0x3ff0_0000) | low_word(x) == 0 {
            // asin(±1) = ±π/2.
            return x * PIO2_HI;
        }
        return f64::NAN;
    }
    if ix < 0x3fe0_0000 {
        // |x| < 0.5.
        if ix < 0x3e50_0000 {
            return x;
        }
        return x + x * asin_rational(x * x);
    }
    // 0.5 <= |x| < 1.
    let z = (1.0 - x.abs()) * 0.5;
    let s = z.sqrt();
    let r = asin_rational(z);
    let result = if ix >= 0x3fef_3333 {
        // |x| > 0.975.
        PIO2_HI - (2.0 * (s + s * r) - PIO2_LO)
    } else {
        let f = clear_low_word(s);
        let c = (z - f * f) / (s + f);
        0.5 * PIO2_HI - (2.0 * s * r - (PIO2_LO - 2.0 * c) - (0.5 * PIO2_HI - 2.0 * f))
    };
    if hx >> 31 != 0 { -result } else { result }
}

/// The arccosine in radians, in [0, π].
pub fn acos(x: f64) -> f64 {
    let hx = high_word(x);
    let ix = hx & 0x7fff_ffff;
    if ix >= 0x3ff0_0000 {
        if (ix - 0x3ff0_0000) | low_word(x) == 0 {
            return if hx >> 31 != 0 { 2.0 * PIO2_HI } else { 0.0 };
        }
        return f64::NAN;
    }
    if ix < 0x3fe0_0000 {
        // |x| < 0.5.
        if ix <= 0x3c60_0000 {
            return PIO2_HI;
        }
        return PIO2_HI - (x - (PIO2_LO - x * asin_rational(x * x)));
    }
    if hx >> 31 != 0 {
        // x <= −0.5.
        let z = (1.0 + x) * 0.5;
        let s = z.sqrt();
        let w = asin_rational(z) * s - PIO2_LO;
        return 2.0 * (PIO2_HI - (s + w));
    }
    // x >= 0.5.
    let z = (1.0 - x) * 0.5;
    let s = z.sqrt();
    let df = clear_low_word(s);
    let c = (z - df * df) / (s + df);
    let w = asin_rational(z) * s + c;
    2.0 * (df + w)
}

const ATAN_HI: [f64; 4] = [
    4.63647609000806093515e-01,
    std::f64::consts::FRAC_PI_4,
    9.82793723247329054082e-01,
    std::f64::consts::FRAC_PI_2,
];
const ATAN_LO: [f64; 4] = [
    2.26987774529616870924e-17,
    3.06161699786838301793e-17,
    1.39033110312309984516e-17,
    6.12323399573676603587e-17,
];
const AT: [f64; 11] = [
    3.33333333333329318027e-01,
    -1.99999999998764832476e-01,
    1.42857142725034663711e-01,
    -1.11111104054623557880e-01,
    9.09088713343650656196e-02,
    -7.69187620504482999495e-02,
    6.66107313738753120669e-02,
    -5.83357013379057348645e-02,
    4.97687799461593236017e-02,
    -3.65315727442169155270e-02,
    1.62858201153657823623e-02,
];

/// The arctangent in radians, in [−π/2, π/2].
pub fn atan(x: f64) -> f64 {
    let hx = high_word(x);
    let negative = hx >> 31 != 0;
    let ix = hx & 0x7fff_ffff;
    if ix >= 0x4410_0000 {
        // |x| >= 2^66.
        if x.is_nan() {
            return x;
        }
        return if negative { -ATAN_HI[3] } else { ATAN_HI[3] };
    }
    let (x, id) = if ix < 0x3fdc_0000 {
        // |x| < 0.4375.
        if ix < 0x3e40_0000 {
            return x;
        }
        (x, None)
    } else {
        let x = x.abs();
        if ix < 0x3ff3_0000 {
            if ix < 0x3fe6_0000 {
                ((2.0 * x - 1.0) / (2.0 + x), Some(0))
            } else {
                ((x - 1.0) / (x + 1.0), Some(1))
            }
        } else if ix < 0x4003_8000 {
            ((x - 1.5) / (1.0 + 1.5 * x), Some(2))
        } else {
            (-1.0 / x, Some(3))
        }
    };
    let z = x * x;
    let w = z * z;
    let s1 = z * (AT[0] + w * (AT[2] + w * (AT[4] + w * (AT[6] + w * (AT[8] + w * AT[10])))));
    let s2 = w * (AT[1] + w * (AT[3] + w * (AT[5] + w * (AT[7] + w * AT[9]))));
    match id {
        None => x - x * (s1 + s2),
        Some(id) => {
            let z = ATAN_HI[id] - (x * (s1 + s2) - ATAN_LO[id] - x);
            if negative { -z } else { z }
        }
    }
}

const PI: f64 = std::f64::consts::PI;
const PI_LO: f64 = 1.2246467991473531772e-16;

/// The angle of the point (x, y) in radians, in [−π, π], with C99 special
/// values.
pub fn atan2(y: f64, x: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return x + y;
    }
    let (hx, lx) = (high_word(x), low_word(x));
    let (hy, ly) = (high_word(y), low_word(y));
    if hx.wrapping_sub(0x3ff0_0000) | lx == 0 {
        // x = 1.
        return atan(y);
    }
    // Bit 0: y is negative; bit 1: x is negative.
    let m = ((hy >> 31) & 1) | ((hx >> 30) & 2);
    let ix = hx & 0x7fff_ffff;
    let iy = hy & 0x7fff_ffff;
    if iy | ly == 0 {
        return match m {
            0 | 1 => y,
            2 => PI,
            _ => -PI,
        };
    }
    if ix | lx == 0 {
        return if m & 1 != 0 { -PI / 2.0 } else { PI / 2.0 };
    }
    if ix == 0x7ff0_0000 {
        if iy == 0x7ff0_0000 {
            return match m {
                0 => PI / 4.0,
                1 => -PI / 4.0,
                2 => 3.0 * PI / 4.0,
                _ => -3.0 * PI / 4.0,
            };
        }
        return match m {
            0 => 0.0,
            1 => -0.0,
            2 => PI,
            _ => -PI,
        };
    }
    if ix + (64 << 20) < iy || iy == 0x7ff0_0000 {
        // |y/x| > 2^64.
        return if m & 1 != 0 { -PI / 2.0 } else { PI / 2.0 };
    }
    let z = if m & 2 != 0 && iy + (64 << 20) < ix { 0.0 } else { atan((y / x).abs()) };
    match m {
        0 => z,
        1 => -z,
        2 => PI - (z - PI_LO),
        _ => (z - PI_LO) - PI,
    }
}

/// π/180 rounded to binary64, and the rounding error.
const DEG_TO_RAD: f64 = 1.7453292519943295e-02;
const DEG_TO_RAD_TAIL: f64 = 2.9486522708701687e-19;
/// 180/π rounded to binary64, and the rounding error.
const RAD_TO_DEG: f64 = 57.29577951308232;
const RAD_TO_DEG_TAIL: f64 = -1.9878495670576283e-15;

/// Reduces `x` degrees to `quadrant·90 + d` with |d| <= 45, exactly.
fn reduce_degrees(x: f64) -> (u32, f64) {
    // fmod is exact, and each subtraction below is exact by Sterbenz's lemma.
    let mut r = fmod(x, 360.0);
    if r >= 180.0 {
        r -= 360.0;
    } else if r < -180.0 {
        r += 360.0;
    }
    if r > 135.0 {
        (2, r - 180.0)
    } else if r > 45.0 {
        (1, r - 90.0)
    } else if r >= -45.0 {
        (0, r)
    } else if r >= -135.0 {
        (3, r + 90.0)
    } else {
        (2, r + 180.0)
    }
}

/// `d` degrees as radians, an unevaluated sum `hi + lo`.
fn degrees_to_radians(d: f64) -> (f64, f64) {
    let (p, e) = two_product(d, DEG_TO_RAD);
    let e = e + d * DEG_TO_RAD_TAIL;
    let hi = p + e;
    (hi, e - (hi - p))
}

/// The sine of `x` degrees (spec 05 §15.1 `sin`). Exact at multiples of
/// 90 degrees; never returns −0.
pub fn sin_degrees(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let (quadrant, d) = reduce_degrees(x);
    let (hi, lo) = degrees_to_radians(d);
    let value = match quadrant {
        0 => kernel_sin(hi, lo),
        1 => kernel_cos(hi, lo),
        2 => -kernel_sin(hi, lo),
        _ => -kernel_cos(hi, lo),
    };
    value + 0.0
}

/// The cosine of `x` degrees (spec 05 §15.1 `cos`). Exact at multiples of
/// 90 degrees; never returns −0.
pub fn cos_degrees(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let (quadrant, d) = reduce_degrees(x);
    let (hi, lo) = degrees_to_radians(d);
    let value = match quadrant {
        0 => kernel_cos(hi, lo),
        1 => -kernel_sin(hi, lo),
        2 => -kernel_cos(hi, lo),
        _ => kernel_sin(hi, lo),
    };
    value + 0.0
}

/// The angle of (x, y) in degrees, in (−180, 180] (spec 05 §15.1 `atan2`).
/// `atan2_degrees(0, 0)` is 0. The axes and diagonals are exact; elsewhere
/// the error is at most 2 ulps.
pub fn atan2_degrees(y: f64, x: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if y == 0.0 {
        return if x < 0.0 { 180.0 } else { 0.0 };
    }
    if x == 0.0 {
        return if y > 0.0 { 90.0 } else { -90.0 };
    }
    if x.abs() == y.abs() {
        return match (y > 0.0, x > 0.0) {
            (true, true) => 45.0,
            (true, false) => 135.0,
            (false, true) => -45.0,
            (false, false) => -135.0,
        };
    }
    let radians = atan2(y, x);
    let (p, e) = two_product(radians, RAD_TO_DEG);
    let degrees = p + (e + radians * RAD_TO_DEG_TAIL);
    // Rounding can land on −180 only for y < 0 just below the negative x
    // axis, which the range excludes.
    if degrees <= -180.0 { 180.0 } else { degrees }
}
