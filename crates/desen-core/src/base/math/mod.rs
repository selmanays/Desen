//! Deterministic binary64 math (spec 07 §14.7, 05 §15.1).
//!
//! Every function here is written with IEEE-754 operations that are exact
//! or correctly rounded on every platform (`+ - * /`, `sqrt`, `floor`,
//! `ceil`, `trunc`, `abs`), so results are bit-identical everywhere. The
//! transcendental functions are ports of FreeBSD msun / musl (fdlibm); their
//! error is at most one ulp (two for `atan2_degrees`). No transcendental
//! function comes from the platform libm.
//!
//! The functions follow C99 Annex F for special values (NaN, infinities,
//! signed zeros). The runtime turns non-finite results into R7004 and `-0`
//! into `+0` (spec 07 §14.7).

// The fdlibm constants keep their published digits, which name the same
// binary64 values as the shortest forms.
#![allow(clippy::excessive_precision)]

mod rem_pio2;
mod trig;

pub use trig::{acos, asin, atan, atan2, atan2_degrees, cos, cos_degrees, sin, sin_degrees, tan};

#[cfg(test)]
mod reference;
#[cfg(test)]
mod tests;

fn high_word(x: f64) -> u32 {
    (x.to_bits() >> 32) as u32
}

fn low_word(x: f64) -> u32 {
    x.to_bits() as u32
}

fn from_words(high: u32, low: u32) -> f64 {
    f64::from_bits((u64::from(high) << 32) | u64::from(low))
}

fn with_high_word(x: f64, high: u32) -> f64 {
    from_words(high, low_word(x))
}

/// `x` with its low 32 bits cleared.
fn clear_low_word(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0xffff_ffff_0000_0000)
}

const X1P1023: f64 = f64::from_bits(0x7fe0_0000_0000_0000);
const X1P53: f64 = f64::from_bits(0x4340_0000_0000_0000);
const X1P54: f64 = f64::from_bits(0x4350_0000_0000_0000);
const X1P_1022: f64 = f64::from_bits(0x0010_0000_0000_0000);
const X1P700: f64 = f64::from_bits(0x6bb0_0000_0000_0000);
const X1P_700: f64 = f64::from_bits(0x1430_0000_0000_0000);

/// `x · 2^n`, correctly rounded.
pub fn scalbn(x: f64, n: i32) -> f64 {
    let mut n = n;
    let mut y = x;
    if n > 1023 {
        y *= X1P1023;
        n -= 1023;
        if n > 1023 {
            y *= X1P1023;
            n -= 1023;
            n = n.min(1023);
        }
    } else if n < -1022 {
        // Scale in two steps through 2^-969 so the subnormal result is
        // rounded only once.
        y *= X1P_1022 * X1P53;
        n += 1022 - 53;
        if n < -1022 {
            y *= X1P_1022 * X1P53;
            n += 1022 - 53;
            n = n.max(-1022);
        }
    }
    // n is now in [-1022, 1023], so the biased exponent is in [1, 2046].
    let biased = u64::from((0x3ff + n).clamp(1, 2046).unsigned_abs());
    y * f64::from_bits(biased << 52)
}

/// The IEEE remainder of truncating division: `x − n·y` with n = trunc(x/y),
/// computed exactly. The result has the sign of `x`.
pub fn fmod(x: f64, y: f64) -> f64 {
    let mut ux = x.to_bits();
    let mut uy = y.to_bits();
    let mut ex = ((ux >> 52) & 0x7ff) as i32;
    let mut ey = ((uy >> 52) & 0x7ff) as i32;
    let sign = ux & (1 << 63);
    if uy << 1 == 0 || y.is_nan() || ex == 0x7ff {
        return f64::NAN;
    }
    if ux << 1 <= uy << 1 {
        if ux << 1 == uy << 1 {
            return 0.0 * x;
        }
        return x;
    }
    // Normalize both significands to have bit 52 set.
    if ex == 0 {
        let mut i = ux << 12;
        while i >> 63 == 0 {
            ex -= 1;
            i <<= 1;
        }
        ux <<= (1 - ex) as u32;
    } else {
        ux &= u64::MAX >> 12;
        ux |= 1 << 52;
    }
    if ey == 0 {
        let mut i = uy << 12;
        while i >> 63 == 0 {
            ey -= 1;
            i <<= 1;
        }
        uy <<= (1 - ey) as u32;
    } else {
        uy &= u64::MAX >> 12;
        uy |= 1 << 52;
    }
    while ex > ey {
        let i = ux.wrapping_sub(uy);
        if i >> 63 == 0 {
            if i == 0 {
                return 0.0 * x;
            }
            ux = i;
        }
        ux <<= 1;
        ex -= 1;
    }
    let i = ux.wrapping_sub(uy);
    if i >> 63 == 0 {
        if i == 0 {
            return 0.0 * x;
        }
        ux = i;
    }
    while ux >> 52 == 0 {
        ux <<= 1;
        ex -= 1;
    }
    if ex > 0 {
        ux -= 1 << 52;
        ux |= (ex as u64) << 52;
    } else {
        ux >>= (1 - ex) as u32;
    }
    f64::from_bits(ux | sign)
}

const LN2_HI: f64 = 6.93147180369123816490e-01;
const LN2_LO: f64 = 1.90821492927058770002e-10;
const INV_LN2: f64 = std::f64::consts::LOG2_E;
const P1: f64 = 1.66666666666666019037e-01;
const P2: f64 = -2.77777777770155933842e-03;
const P3: f64 = 6.61375632143793436117e-05;
const P4: f64 = -1.65339022054652515390e-06;
const P5: f64 = 4.13813679705723846039e-08;

/// `e^(hi − lo) · 2^k` for a reduced argument |hi − lo| ≤ 0.5·ln 2.
fn exp_kernel(hi: f64, lo: f64, k: i32) -> f64 {
    let x = hi - lo;
    let xx = x * x;
    let c = x - xx * (P1 + xx * (P2 + xx * (P3 + xx * (P4 + xx * P5))));
    let y = 1.0 + (x * c / (2.0 - c) - lo + hi);
    if k == 0 { y } else { scalbn(y, k) }
}

/// e^x − 1 without platform libm or cancellation near zero.
/// For |x| < 1/2 the decreasing Taylor terms converge to the rounded sum;
/// outside that interval subtraction is well-conditioned.
pub fn expm1(x: f64) -> f64 {
    if x == 0.0 {
        return x;
    }
    if x.abs() >= 0.5 || !x.is_finite() {
        return exp(x) - 1.0;
    }
    let mut term = x;
    let mut sum = x;
    let mut divisor = 2.0;
    loop {
        term *= x / divisor;
        let next = sum + term;
        if next == sum {
            return sum;
        }
        sum = next;
        divisor += 1.0;
    }
}

/// e^x.
pub fn exp(x: f64) -> f64 {
    let hx = high_word(x);
    let negative = hx >> 31 != 0;
    let hx = hx & 0x7fff_ffff;
    if hx >= 0x4086_232b {
        // |x| >= 708.39 or NaN.
        if x.is_nan() {
            return x;
        }
        if x > 709.782712893383973096 {
            return f64::INFINITY;
        }
        if x < -745.13321910194110842 {
            return 0.0;
        }
    }
    let (hi, lo, k);
    if hx > 0x3fd6_2e42 {
        // |x| > 0.5 ln2: reduce to x = k·ln2 + r.
        k = if hx >= 0x3ff0_a2b2 {
            let half = if negative { -0.5 } else { 0.5 };
            (INV_LN2 * x + half) as i32
        } else if negative {
            -1
        } else {
            1
        };
        let kf = f64::from(k);
        hi = x - kf * LN2_HI; // exact: k·LN2_HI has trailing zero bits
        lo = kf * LN2_LO;
    } else if hx > 0x3e30_0000 {
        // |x| > 2^-28.
        k = 0;
        hi = x;
        lo = 0.0;
    } else {
        return 1.0 + x;
    }
    exp_kernel(hi, lo, k)
}

/// 2^x.
pub fn exp2(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x >= 1024.0 {
        return f64::INFINITY;
    }
    if x < -1075.0 {
        return 0.0;
    }
    // x = k + f with an integer k and |f| <= 0.5, both exact.
    let k = round_half_away(x);
    let f = x - k;
    if f == 0.0 {
        return scalbn(1.0, k as i32);
    }
    // f·ln2 as an exact double-double sum hi + e, then e^(hi + e).
    let (p, e) = two_product(f, LN2);
    let e = e + f * LN2_TAIL;
    let hi = p + e;
    let lo = -(e - (hi - p));
    exp_kernel(hi, lo, k as i32)
}

/// ln 2 rounded to binary64, and the rounding error.
const LN2: f64 = std::f64::consts::LN_2;
const LN2_TAIL: f64 = 2.3190468138462996e-17;

const LG1: f64 = 6.666666666666735130e-01;
const LG2: f64 = 3.999999999940941908e-01;
const LG3: f64 = 2.857142874366239149e-01;
const LG4: f64 = 2.222219843214978396e-01;
const LG5: f64 = 1.818357216161805012e-01;
const LG6: f64 = 1.531383769920937332e-01;
const LG7: f64 = 1.479819860511658591e-01;

/// A positive finite normal-or-subnormal `x` as `2^k · (1 + f)` with
/// `1 + f` in [√2/2, √2), and the polynomial pieces shared by the logs.
struct LogParts {
    k: i32,
    f: f64,
    hfsq: f64,
    s: f64,
    r: f64,
}

/// Special results for the logarithms, or the reduced argument.
fn log_reduce(x: f64) -> Result<LogParts, f64> {
    let mut x = x;
    let mut hx = high_word(x);
    let mut k: i32 = 0;
    if hx < 0x0010_0000 || hx >> 31 != 0 {
        if x.to_bits() << 1 == 0 {
            return Err(f64::NEG_INFINITY);
        }
        if hx >> 31 != 0 {
            return Err(f64::NAN);
        }
        // Subnormal: scale up.
        k -= 54;
        x *= X1P54;
        hx = high_word(x);
    } else if hx >= 0x7ff0_0000 {
        return Err(x);
    } else if hx == 0x3ff0_0000 && low_word(x) == 0 {
        return Err(0.0);
    }
    let hx = hx.wrapping_add(0x3ff0_0000 - 0x3fe6_a09e);
    k += (hx >> 20) as i32 - 0x3ff;
    let hx = (hx & 0x000f_ffff) + 0x3fe6_a09e;
    let x = with_high_word(x, hx);
    let f = x - 1.0;
    let hfsq = 0.5 * f * f;
    let s = f / (2.0 + f);
    let z = s * s;
    let w = z * z;
    let t1 = w * (LG2 + w * (LG4 + w * LG6));
    let t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)));
    Ok(LogParts { k, f, hfsq, s, r: t2 + t1 })
}

/// The natural logarithm.
pub fn ln(x: f64) -> f64 {
    match log_reduce(x) {
        Err(special) => special,
        Ok(LogParts { k, f, hfsq, s, r }) => {
            let dk = f64::from(k);
            s * (hfsq + r) + dk * LN2_LO - hfsq + f + dk * LN2_HI
        }
    }
}

/// `log(1 + f)` as hi + lo with a 32-bit `hi`.
fn log1p_parts(p: &LogParts) -> (f64, f64) {
    let hi = clear_low_word(p.f - p.hfsq);
    let lo = p.f - hi - p.hfsq + p.s * (p.hfsq + p.r);
    (hi, lo)
}

/// The base-2 logarithm. Exact for powers of two.
pub fn log2(x: f64) -> f64 {
    const IVLN2_HI: f64 = 1.44269504072144627571e+00;
    const IVLN2_LO: f64 = 1.67517131648865118353e-10;
    match log_reduce(x) {
        Err(special) => special,
        Ok(parts) => {
            let (hi, lo) = log1p_parts(&parts);
            let val_hi = hi * IVLN2_HI;
            let mut val_lo = (lo + hi) * IVLN2_LO + lo * IVLN2_HI;
            let y = f64::from(parts.k);
            let w = y + val_hi;
            val_lo += (y - w) + val_hi;
            val_lo + w
        }
    }
}

/// The base-10 logarithm.
pub fn log10(x: f64) -> f64 {
    const IVLN10_HI: f64 = 4.34294481878168880939e-01;
    const IVLN10_LO: f64 = 2.50829467116452752298e-11;
    const LOG10_2_HI: f64 = 3.01029995663611771306e-01;
    const LOG10_2_LO: f64 = 3.69423907715893078616e-13;
    match log_reduce(x) {
        Err(special) => special,
        Ok(parts) => {
            let (hi, lo) = log1p_parts(&parts);
            let val_hi = hi * IVLN10_HI;
            let dk = f64::from(parts.k);
            let y = dk * LOG10_2_HI;
            let mut val_lo = dk * LOG10_2_LO + (lo + hi) * IVLN10_LO + lo * IVLN10_HI;
            let w = y + val_hi;
            val_lo += (y - w) + val_hi;
            val_lo + w
        }
    }
}

/// x^y with C99 special values: `pow(x, 0)` and `pow(1, y)` are 1, a
/// negative `x` with a non-integer `y` is NaN.
pub fn pow(x: f64, y: f64) -> f64 {
    const BP: [f64; 2] = [1.0, 1.5];
    const DP_H: [f64; 2] = [0.0, 5.84962487220764160156e-01];
    const DP_L: [f64; 2] = [0.0, 1.35003920212974897128e-08];
    const TWO53: f64 = 9007199254740992.0;
    const HUGE: f64 = 1.0e300;
    const TINY: f64 = 1.0e-300;
    const L1: f64 = 5.99999999999994648725e-01;
    const L2: f64 = 4.28571428578550184252e-01;
    const L3: f64 = 3.33333329818377432918e-01;
    const L4: f64 = 2.72728123808534006489e-01;
    const L5: f64 = 2.30660745775561754067e-01;
    const L6: f64 = 2.06975017800338417784e-01;
    const LG2: f64 = std::f64::consts::LN_2;
    const LG2_H: f64 = 6.93147182464599609375e-01;
    const LG2_L: f64 = -1.90465429995776804525e-09;
    const OVT: f64 = 8.0085662595372944372e-17;
    const CP: f64 = 9.61796693925975554329e-01;
    const CP_H: f64 = 9.61796700954437255859e-01;
    const CP_L: f64 = -7.02846165095275826516e-09;
    const IVLN2: f64 = std::f64::consts::LOG2_E;
    const IVLN2_H: f64 = 1.44269502162933349609e+00;
    const IVLN2_L: f64 = 1.92596299112661746887e-08;

    let hx = high_word(x) as i32;
    let lx = low_word(x);
    let hy = high_word(y) as i32;
    let ly = low_word(y);
    let mut ix = hx & 0x7fff_ffff;
    let iy = hy & 0x7fff_ffff;

    if (iy as u32 | ly) == 0 {
        return 1.0;
    }
    if hx == 0x3ff0_0000 && lx == 0 {
        return 1.0;
    }
    if x.is_nan() || y.is_nan() {
        return x + y;
    }

    // 0: y is not an integer, 1: odd integer, 2: even integer (x < 0 only).
    let mut yisint = 0;
    if hx < 0 {
        if iy >= 0x4340_0000 {
            yisint = 2;
        } else if iy >= 0x3ff0_0000 {
            let k = (iy >> 20) - 0x3ff;
            if k > 20 {
                let j = ly >> (52 - k);
                if j << (52 - k) == ly {
                    yisint = 2 - (j & 1) as i32;
                }
            } else if ly == 0 {
                let j = iy >> (20 - k);
                if j << (20 - k) == iy {
                    yisint = 2 - (j & 1);
                }
            }
        }
    }

    if ly == 0 {
        if iy == 0x7ff0_0000 {
            // y is ±inf.
            if ((ix - 0x3ff0_0000) as u32 | lx) == 0 {
                return 1.0;
            } else if ix >= 0x3ff0_0000 {
                return if hy >= 0 { y } else { 0.0 };
            } else {
                return if hy >= 0 { 0.0 } else { -y };
            }
        }
        if iy == 0x3ff0_0000 {
            return if hy >= 0 { x } else { 1.0 / x };
        }
        if hy == 0x4000_0000 {
            return x * x;
        }
        if hy == 0x3fe0_0000 && hx >= 0 {
            return x.sqrt();
        }
    }

    let mut ax = x.abs();
    if lx == 0 && (ix == 0x7ff0_0000 || ix == 0 || ix == 0x3ff0_0000) {
        // x is ±0, ±inf or ±1.
        let mut z = ax;
        if hy < 0 {
            z = 1.0 / z;
        }
        if hx < 0 {
            if (ix - 0x3ff0_0000) | yisint == 0 {
                z = f64::NAN;
            } else if yisint == 1 {
                z = -z;
            }
        }
        return z;
    }

    let mut s = 1.0;
    if hx < 0 {
        if yisint == 0 {
            return f64::NAN;
        }
        if yisint == 1 {
            s = -1.0;
        }
    }

    let (t1, t2);
    if iy > 0x41e0_0000 {
        // |y| > 2^31.
        if iy > 0x43f0_0000 {
            // |y| > 2^64: certain overflow or underflow.
            if ix <= 0x3fef_ffff {
                return if hy < 0 { HUGE * HUGE } else { TINY * TINY };
            }
            return if hy > 0 { HUGE * HUGE } else { TINY * TINY };
        }
        if ix < 0x3fef_ffff {
            return if hy < 0 { s * HUGE * HUGE } else { s * TINY * TINY };
        }
        if ix > 0x3ff0_0000 {
            return if hy > 0 { s * HUGE * HUGE } else { s * TINY * TINY };
        }
        // |1 − x| <= 2^-20: log(x) by x − x²/2 + x³/3 − x⁴/4.
        let t = ax - 1.0;
        let w = (t * t) * (0.5 - t * (0.3333333333333333333333 - t * 0.25));
        let u = IVLN2_H * t;
        let v = t * IVLN2_L - w * IVLN2;
        t1 = clear_low_word(u + v);
        t2 = v - (t1 - u);
    } else {
        let mut n: i32 = 0;
        if ix < 0x0010_0000 {
            ax *= TWO53;
            n -= 53;
            ix = high_word(ax) as i32;
        }
        n += (ix >> 20) - 0x3ff;
        let j = ix & 0x000f_ffff;
        ix = j | 0x3ff0_0000;
        let k: usize;
        if j <= 0x3988e {
            k = 0;
        } else if j < 0xbb67a {
            k = 1;
        } else {
            k = 0;
            n += 1;
            ix -= 0x0010_0000;
        }
        let ax = with_high_word(ax, ix as u32);
        let (bp, dp_h, dp_l) = (BP[k], DP_H[k], DP_L[k]);

        // ss = s_h + s_l = (x − 1)/(x + 1) or (x − 1.5)/(x + 1.5).
        let u = ax - bp;
        let v = 1.0 / (ax + bp);
        let ss = u * v;
        let s_h = clear_low_word(ss);
        let t_h = from_words((((ix >> 1) | 0x2000_0000) + 0x0008_0000 + ((k as i32) << 18)) as u32, 0);
        let t_l = ax - (t_h - bp);
        let s_l = v * ((u - s_h * t_h) - s_h * t_l);
        // log(ax).
        let mut s2 = ss * ss;
        let mut r = s2 * s2 * (L1 + s2 * (L2 + s2 * (L3 + s2 * (L4 + s2 * (L5 + s2 * L6)))));
        r += s_l * (s_h + ss);
        s2 = s_h * s_h;
        let t_h = clear_low_word(3.0 + s2 + r);
        let t_l = r - ((t_h - 3.0) - s2);
        let u = s_h * t_h;
        let v = s_l * t_h + t_l * ss;
        let p_h = clear_low_word(u + v);
        let p_l = v - (p_h - u);
        let z_h = CP_H * p_h;
        let z_l = CP_L * p_h + p_l * CP + dp_l;
        // log2(ax) = n + dp_h + z_h + z_l.
        let t = f64::from(n);
        t1 = clear_low_word(((z_h + z_l) + dp_h) + t);
        t2 = z_l - (((t1 - t) - dp_h) - z_h);
    }

    // (y1 + y2)·(t1 + t2) with y1 the high part of y.
    let y1 = clear_low_word(y);
    let p_l = (y - y1) * t1 + y * t2;
    let mut p_h = y1 * t1;
    let z = p_l + p_h;
    let j = high_word(z) as i32;
    let i = low_word(z);
    if j >= 0x4090_0000 {
        // z >= 1024.
        if ((j - 0x4090_0000) as u32 | i) != 0 {
            return s * HUGE * HUGE;
        }
        if p_l + OVT > z - p_h {
            return s * HUGE * HUGE;
        }
    } else if (j & 0x7fff_ffff) >= 0x4090_cc00 {
        // z <= -1075.
        if ((j as u32).wrapping_sub(0xc090_cc00) | i) != 0 {
            return s * TINY * TINY;
        }
        if p_l <= z - p_h {
            return s * TINY * TINY;
        }
    }

    // 2^(p_h + p_l).
    let i = j & 0x7fff_ffff;
    let mut k = (i >> 20) - 0x3ff;
    let mut n: i32 = 0;
    if i > 0x3fe0_0000 {
        // |z| > 0.5: n = [z + 0.5].
        n = j.wrapping_add(0x0010_0000 >> (k + 1));
        k = ((n & 0x7fff_ffff) >> 20) - 0x3ff;
        let t = from_words((n & !(0x000f_ffff >> k)) as u32, 0);
        n = ((n & 0x000f_ffff) | 0x0010_0000) >> (20 - k);
        if j < 0 {
            n = -n;
        }
        p_h -= t;
    }
    let t = clear_low_word(p_l + p_h);
    let u = t * LG2_H;
    let v = (p_l - (t - p_h)) * LG2 + t * LG2_L;
    let z = u + v;
    let w = v - (z - u);
    let t = z * z;
    let t1 = z - t * (P1 + t * (P2 + t * (P3 + t * (P4 + t * P5))));
    let r = (z * t1) / (t1 - 2.0) - (w + z * w);
    let z = 1.0 - (r - z);
    let j = (high_word(z) as i32).wrapping_add(n << 20);
    let z = if (j >> 20) <= 0 { scalbn(z, n) } else { with_high_word(z, j as u32) };
    s * z
}

/// The real cube root.
pub fn cbrt(x: f64) -> f64 {
    const B1: u32 = 715094163;
    const B2: u32 = 696219795;
    const P0: f64 = 1.87595182427177009643;
    const P1: f64 = -1.88497979543377169875;
    const P2: f64 = 1.621429720105354466140;
    const P3: f64 = -0.758397934778766047437;
    const P4: f64 = 0.145996192886612446982;

    let mut hx = high_word(x) & 0x7fff_ffff;
    if hx >= 0x7ff0_0000 {
        return x + x;
    }
    if hx < 0x0010_0000 {
        // Zero or subnormal.
        hx = high_word(x * X1P54) & 0x7fff_ffff;
        if hx == 0 {
            return x;
        }
        hx = hx / 3 + B2;
    } else {
        hx = hx / 3 + B1;
    }
    let sign = x.to_bits() & (1 << 63);
    let t = f64::from_bits(sign | (u64::from(hx) << 32));

    // A polynomial step to 23 bits, then one Newton step to 53 bits.
    let r = (t * t) * (t / x);
    let t = t * ((P0 + r * (P1 + r * P2)) + ((r * r) * r) * (P3 + r * P4));
    let t = f64::from_bits((t.to_bits().wrapping_add(0x8000_0000)) & 0xffff_ffff_c000_0000);
    let s = t * t;
    let r = x / s;
    let w = t + t;
    let r = (r - t) / (w + r);
    t + t * r
}

/// Veltkamp's split of `x` into two halves of 26 bits.
fn split(x: f64) -> (f64, f64) {
    const SPLIT: f64 = 134217729.0; // 2^27 + 1
    let c = x * SPLIT;
    let high = x - c + c;
    (high, x - high)
}

/// Dekker's exact product: `a·b = p + e` with `p = fl(a·b)`, when no
/// intermediate overflows or underflows.
fn two_product(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    let (ah, al) = split(a);
    let (bh, bl) = split(b);
    let e = ((ah * bh - p) + ah * bl + al * bh) + al * bl;
    (p, e)
}

/// √(x² + y²) without undue overflow or underflow.
pub fn hypot(x: f64, y: f64) -> f64 {
    let mut ux = x.to_bits() & (u64::MAX >> 1);
    let mut uy = y.to_bits() & (u64::MAX >> 1);
    if ux < uy {
        std::mem::swap(&mut ux, &mut uy);
    }
    let ex = (ux >> 52) as i32;
    let ey = (uy >> 52) as i32;
    let mut x = f64::from_bits(ux);
    let mut y = f64::from_bits(uy);
    if ey == 0x7ff {
        // Both are infinite or NaN; hypot(NaN, inf) is inf.
        return y;
    }
    if ex == 0x7ff || uy == 0 {
        return x;
    }
    if ex - ey > 64 {
        return x + y;
    }
    let mut z = 1.0;
    if ex > 0x3ff + 510 {
        z = X1P700;
        x *= X1P_700;
        y *= X1P_700;
    } else if ey < 0x3ff - 450 {
        z = X1P_700;
        x *= X1P700;
        y *= X1P700;
    }
    let (hx, lx) = square(x);
    let (hy, ly) = square(y);
    z * (ly + lx + hy + hx).sqrt()
}

/// `x²` as an exact sum `hi + lo`.
fn square(x: f64) -> (f64, f64) {
    let (xh, xl) = split(x);
    let hi = x * x;
    let lo = xh * xh - hi + 2.0 * xh * xl + xl * xl;
    (hi, lo)
}

/// Rounds to the nearest integer, halves away from zero (spec 05 §15.1
/// `round`, §2.1 color channels).
pub fn round_half_away(x: f64) -> f64 {
    // At and above 2^52 every binary64 value is an integer.
    if x.is_nan() || x.abs() >= 4503599627370496.0 {
        return x;
    }
    let t = x.trunc();
    let fraction = x - t; // exact below 2^52
    if fraction >= 0.5 {
        t + 1.0
    } else if fraction <= -0.5 {
        t - 1.0
    } else {
        t
    }
}

/// `floor(x ÷ step) · step` (spec 05 §15.1 `floor(x, step)`). `step` must
/// be positive; a step of 1 is `floor(x)` exactly.
pub fn floor_to_step(x: f64, step: f64) -> f64 {
    if step == 1.0 { x.floor() } else { (x / step).floor() * step }
}

/// `ceil(x ÷ step) · step` (spec 05 §15.1 `ceil(x, step)`).
pub fn ceil_to_step(x: f64, step: f64) -> f64 {
    if step == 1.0 { x.ceil() } else { (x / step).ceil() * step }
}

/// The nearest multiple of `step`, halves away from zero (spec 05 §15.1
/// `round(x, step)`).
pub fn round_to_step(x: f64, step: f64) -> f64 {
    if step == 1.0 { round_half_away(x) } else { round_half_away(x / step) * step }
}

/// The floored remainder `x − y·floor(x ÷ y)`, with the sign of `y` (spec
/// 05 §15.1 `mod`). The exact remainder is rounded once; `y = 0` is NaN.
pub fn floored_mod(x: f64, y: f64) -> f64 {
    let r = fmod(x, y);
    if r != 0.0 && (r < 0.0) != (y < 0.0) { r + y } else { r }
}
