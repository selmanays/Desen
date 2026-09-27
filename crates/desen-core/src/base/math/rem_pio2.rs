//! Argument reduction for the radian trigonometric functions: x = n·π/2 + r
//! with |r| <= π/4, r returned as an unevaluated sum of two doubles (port of
//! msun `__rem_pio2` and `__kernel_rem_pio2`).

use super::scalbn;

const TO_INT: f64 = 6755399441055744.0; // 1.5 · 2^52
const PIO4: f64 = std::f64::consts::FRAC_PI_4;
const INV_PIO2: f64 = std::f64::consts::FRAC_2_PI;
const PIO2_1: f64 = 1.57079632673412561417e+00;
const PIO2_1T: f64 = 6.07710050650619224932e-11;
const PIO2_2: f64 = 6.07710050630396597660e-11;
const PIO2_2T: f64 = 2.02226624879595063154e-21;
const PIO2_3: f64 = 2.02226624871116645580e-21;
const PIO2_3T: f64 = 8.47842766036889956997e-32;

/// Returns `(n, hi, lo)` with `x ≈ n·π/2 + hi + lo`. Only `n mod 4` is
/// meaningful for large `x`. `x` must be finite.
pub(super) fn rem_pio2(x: f64) -> (i32, f64, f64) {
    let bits = x.to_bits();
    let negative = bits >> 63 != 0;
    let ix = ((bits >> 32) as u32) & 0x7fff_ffff;
    if ix < 0x4139_21fb {
        // |x| < 2^20·π/2: Cody–Waite reduction with three pieces of π/2.
        let mut fn_ = x * INV_PIO2 + TO_INT - TO_INT;
        let mut n = fn_ as i32;
        let mut r = x - fn_ * PIO2_1;
        let mut w = fn_ * PIO2_1T;
        if r - w < -PIO4 {
            n -= 1;
            fn_ -= 1.0;
            r = x - fn_ * PIO2_1;
            w = fn_ * PIO2_1T;
        } else if r - w > PIO4 {
            n += 1;
            fn_ += 1.0;
            r = x - fn_ * PIO2_1;
            w = fn_ * PIO2_1T;
        }
        let mut y0 = r - w;
        let ex = (ix >> 20) as i32;
        let exponent_of = |v: f64| ((v.to_bits() >> 52) & 0x7ff) as i32;
        if ex - exponent_of(y0) > 16 {
            let t = r;
            w = fn_ * PIO2_2;
            r = t - w;
            w = fn_ * PIO2_2T - ((t - r) - w);
            y0 = r - w;
            if ex - exponent_of(y0) > 49 {
                let t = r;
                w = fn_ * PIO2_3;
                r = t - w;
                w = fn_ * PIO2_3T - ((t - r) - w);
                y0 = r - w;
            }
        }
        let y1 = (r - y0) - w;
        return (n, y0, y1);
    }
    // Large arguments: split |x| into three 24-bit pieces scaled by 2^e0.
    let mut z = f64::from_bits((bits & (u64::MAX >> 12)) | ((0x3ff + 23) << 52));
    let mut tx = [0.0f64; 3];
    for piece in tx.iter_mut().take(2) {
        *piece = f64::from(z as i32);
        z = (z - *piece) * 16777216.0;
    }
    tx[2] = z;
    let mut nx = 3;
    while nx > 1 && tx[nx - 1] == 0.0 {
        nx -= 1;
    }
    let e0 = (ix >> 20) as i32 - (0x3ff + 23);
    let (n, y0, y1) = rem_pio2_large(&tx[..nx], e0);
    if negative { (-n, -y0, -y1) } else { (n, y0, y1) }
}

/// 2/π in 24-bit pieces: enough for every binary64 exponent.
const IPIO2: [i32; 66] = [
    0xA2F983, 0x6E4E44, 0x1529FC, 0x2757D1, 0xF534DD, 0xC0DB62, 0x95993C, 0x439041, 0xFE5163, 0xABDEBB,
    0xC561B7, 0x246E3A, 0x424DD2, 0xE00649, 0x2EEA09, 0xD1921C, 0xFE1DEB, 0x1CB129, 0xA73EE8, 0x8235F5,
    0x2EBB44, 0x84E99C, 0x7026B4, 0x5F7E41, 0x3991D6, 0x398353, 0x39F49C, 0x845F8B, 0xBDF928, 0x3B1FF8,
    0x97FFDE, 0x05980F, 0xEF2F11, 0x8B5A0A, 0x6D1F6D, 0x367ECF, 0x27CB09, 0xB74F46, 0x3F669E, 0x5FEA2D,
    0x7527BA, 0xC7EBE5, 0xF17B3D, 0x0739F7, 0x8A5292, 0xEA6BFB, 0x5FB11F, 0x8D5D08, 0x560330, 0x46FC7B,
    0x6BABF0, 0xCFBC20, 0x9AF436, 0x1DA9E3, 0x91615E, 0xE61B08, 0x659985, 0x5F14A0, 0x68408D, 0xFFD880,
    0x4D7327, 0x310606, 0x1556CA, 0x73A8C9, 0x60E27B, 0xC08C6B,
];

/// π/2 in 24-bit pieces.
const PIO2: [f64; 8] = [
    1.57079625129699707031e+00,
    7.54978941586159635335e-08,
    5.39030252995776476554e-15,
    3.28200341580791294123e-22,
    1.27065575308067607349e-29,
    1.22933308981111328932e-36,
    2.73370053816464559624e-44,
    2.16741683877804819444e-51,
];

/// Working-array size. For binary64 inputs `jz` never exceeds 7 or so; the
/// size leaves ample room and every access is bounds-checked.
const WORK: usize = 20;

fn ipio2(index: i32) -> f64 {
    usize::try_from(index).ok().and_then(|i| IPIO2.get(i)).map_or(0.0, |&v| f64::from(v))
}

/// Payne–Hanek reduction of `x = Σ tx[i]·2^(e0 − 24i)` (msun
/// `__kernel_rem_pio2` for double precision). Returns `(n mod 8, hi, lo)`.
fn rem_pio2_large(tx: &[f64], e0: i32) -> (i32, f64, f64) {
    const JK: usize = 4; // terms of 2/π for double precision
    let jp = JK;
    let jx = tx.len() - 1;
    let jv = ((e0 - 3) / 24).max(0);
    let mut q0 = e0 - 24 * (jv + 1);

    let mut f = [0.0f64; WORK];
    let mut q = [0.0f64; WORK];
    let mut iq = [0i32; WORK];
    let mut fq = [0.0f64; WORK];

    // f[0..=jx+jk] = ipio2[jv−jx ..= jv+jk].
    for (i, slot) in f.iter_mut().enumerate().take(jx + JK + 1) {
        *slot = ipio2(jv - jx as i32 + i as i32);
    }
    let product = |f: &[f64; WORK], i: usize| -> f64 {
        let mut sum = 0.0;
        for (j, &x) in tx.iter().enumerate() {
            sum += x * f.get(jx + i - j).copied().unwrap_or(0.0);
        }
        sum
    };
    for (i, slot) in q.iter_mut().enumerate().take(JK + 1) {
        *slot = product(&f, i);
    }

    let mut jz = JK;
    let mut n: i32;
    let mut ih: i32;
    let mut z: f64;
    loop {
        // Distill q[] into iq[], most significant last.
        z = q[jz];
        let mut j = jz;
        let mut i = 0;
        while j > 0 {
            let fw = f64::from((z * 5.9604644775390625e-08) as i32); // 2^-24
            iq[i] = (z - 16777216.0 * fw) as i32;
            z = q[j - 1] + fw;
            i += 1;
            j -= 1;
        }

        // n = the integer part, modulo 8.
        z = scalbn(z, q0);
        z -= 8.0 * (z * 0.125).floor();
        n = z as i32;
        z -= f64::from(n);
        ih = 0;
        if q0 > 0 {
            let i = iq[jz - 1] >> (24 - q0);
            n += i;
            iq[jz - 1] -= i << (24 - q0);
            ih = iq[jz - 1] >> (23 - q0);
        } else if q0 == 0 {
            ih = iq[jz - 1] >> 23;
        } else if z >= 0.5 {
            ih = 2;
        }

        if ih > 0 {
            // The fraction is above 1/2: use 1 − fraction and round n up.
            n += 1;
            let mut carry = 0;
            for digit in iq.iter_mut().take(jz) {
                let j = *digit;
                if carry == 0 {
                    if j != 0 {
                        carry = 1;
                        *digit = 0x100_0000 - j;
                    }
                } else {
                    *digit = 0xff_ffff - j;
                }
            }
            if q0 == 1 {
                iq[jz - 1] &= 0x7f_ffff;
            } else if q0 == 2 {
                iq[jz - 1] &= 0x3f_ffff;
            }
            if ih == 2 {
                z = 1.0 - z;
                if carry != 0 {
                    z -= scalbn(1.0, q0);
                }
            }
        }

        // Too much cancellation: bring in more terms of 2/π.
        if z == 0.0 && iq[JK..jz].iter().all(|&d| d == 0) {
            let mut k = 1;
            while k < JK && iq[JK - k] == 0 {
                k += 1;
            }
            if jz + k + jx + 1 >= WORK {
                break;
            }
            for i in jz + 1..=jz + k {
                f[jx + i] = ipio2(jv + i as i32);
                q[i] = product(&f, i);
            }
            jz += k;
            continue;
        }
        break;
    }

    // Chop off zero terms, or split z into 24-bit pieces.
    if z == 0.0 {
        jz -= 1;
        q0 -= 24;
        while jz > 0 && iq[jz] == 0 {
            jz -= 1;
            q0 -= 24;
        }
    } else {
        z = scalbn(z, -q0);
        if z >= 16777216.0 {
            let fw = f64::from((z * 5.9604644775390625e-08) as i32);
            iq[jz] = (z - 16777216.0 * fw) as i32;
            jz += 1;
            q0 += 24;
            iq[jz] = fw as i32;
        } else {
            iq[jz] = z as i32;
        }
    }

    // Back to floating point.
    let mut fw = scalbn(1.0, q0);
    for i in (0..=jz).rev() {
        q[i] = fw * f64::from(iq[i]);
        fw *= 5.9604644775390625e-08;
    }

    // fq[jz − i] = Σ PIO2[k]·q[i + k].
    for i in (0..=jz).rev() {
        let mut sum = 0.0;
        let mut k = 0;
        while k <= jp && k <= jz - i {
            sum += PIO2[k] * q[i + k];
            k += 1;
        }
        fq[jz - i] = sum;
    }

    let mut sum = 0.0;
    for &v in fq[..=jz].iter().rev() {
        sum += v;
    }
    let y0 = if ih == 0 { sum } else { -sum };
    let mut rest = fq[0] - sum;
    for &v in &fq[1..=jz] {
        rest += v;
    }
    let y1 = if ih == 0 { rest } else { -rest };
    (n & 7, y0, y1)
}
