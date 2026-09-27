//! Number text: the shortest round-trip form of ECMAScript
//! `Number::toString` and correctly rounded decimal parsing (spec 04 §3.5,
//! §10; 07 §14.7).
//!
//! Both directions use exact big-integer arithmetic, so they are correct for
//! every input and identical on every platform.

use std::cmp::Ordering;

/// An unsigned big integer, little-endian base 2^32.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Big {
    limbs: Vec<u32>,
}

impl Big {
    fn from_u64(value: u64) -> Big {
        let mut big = Big { limbs: vec![value as u32, (value >> 32) as u32] };
        big.trim();
        big
    }

    fn trim(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }

    fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    fn bit_length(&self) -> u32 {
        match self.limbs.last() {
            None => 0,
            Some(&top) => (self.limbs.len() as u32 - 1) * 32 + (32 - top.leading_zeros()),
        }
    }

    fn mul_small(&mut self, factor: u32) {
        let mut carry = 0u64;
        for limb in &mut self.limbs {
            let product = u64::from(*limb) * u64::from(factor) + carry;
            *limb = product as u32;
            carry = product >> 32;
        }
        if carry != 0 {
            self.limbs.push(carry as u32);
        }
        self.trim();
    }

    fn add_small(&mut self, value: u32) {
        let mut carry = u64::from(value);
        for limb in &mut self.limbs {
            if carry == 0 {
                return;
            }
            let sum = u64::from(*limb) + carry;
            *limb = sum as u32;
            carry = sum >> 32;
        }
        if carry != 0 {
            self.limbs.push(carry as u32);
        }
    }

    fn mul_pow10(&mut self, mut exponent: u32) {
        while exponent >= 9 {
            self.mul_small(1_000_000_000);
            exponent -= 9;
        }
        let mut factor = 1u32;
        for _ in 0..exponent {
            factor *= 10;
        }
        self.mul_small(factor);
    }

    fn shl(&mut self, bits: u32) {
        if self.is_zero() {
            return;
        }
        let words = (bits / 32) as usize;
        let bits = bits % 32;
        if bits != 0 {
            let mut carry = 0u32;
            for limb in &mut self.limbs {
                let next = *limb >> (32 - bits);
                *limb = (*limb << bits) | carry;
                carry = next;
            }
            if carry != 0 {
                self.limbs.push(carry);
            }
        }
        if words > 0 {
            self.limbs.splice(0..0, std::iter::repeat_n(0, words));
        }
    }

    fn shr1(&mut self) {
        let mut carry = 0u32;
        for limb in self.limbs.iter_mut().rev() {
            let next = *limb & 1;
            *limb = (*limb >> 1) | (carry << 31);
            carry = next;
        }
        self.trim();
    }

    fn add(&mut self, other: &Big) {
        if self.limbs.len() < other.limbs.len() {
            self.limbs.resize(other.limbs.len(), 0);
        }
        let mut carry = 0u64;
        for (i, limb) in self.limbs.iter_mut().enumerate() {
            let sum = u64::from(*limb) + u64::from(other.limbs.get(i).copied().unwrap_or(0)) + carry;
            *limb = sum as u32;
            carry = sum >> 32;
        }
        if carry != 0 {
            self.limbs.push(carry as u32);
        }
    }

    /// `self -= other`; requires `self >= other`.
    fn sub(&mut self, other: &Big) {
        let mut borrow = 0i64;
        for (i, limb) in self.limbs.iter_mut().enumerate() {
            let mut difference =
                i64::from(*limb) - i64::from(other.limbs.get(i).copied().unwrap_or(0)) - borrow;
            borrow = 0;
            if difference < 0 {
                difference += 1 << 32;
                borrow = 1;
            }
            *limb = difference as u32;
        }
        self.trim();
    }

    fn cmp(&self, other: &Big) -> Ordering {
        self.limbs
            .len()
            .cmp(&other.limbs.len())
            .then_with(|| self.limbs.iter().rev().cmp(other.limbs.iter().rev()))
    }

    /// A non-zero value as `(m + ε)·2^e2` with bit 63 of `m` set; the flag
    /// tells whether ε (the bits below `m`) is non-zero.
    fn top64(&self) -> (u64, i32, bool) {
        let shift = self.bit_length() as i32 - 64;
        if shift <= 0 {
            let mut value = 0u64;
            for (i, limb) in self.limbs.iter().enumerate().take(2) {
                value |= u64::from(*limb) << (32 * i);
            }
            return (value << (-shift) as u32, shift, false);
        }
        let word = (shift / 32) as usize;
        let bit = (shift % 32) as u32;
        let mut window: u128 = 0;
        for j in 0..3 {
            window |= u128::from(self.limbs.get(word + j).copied().unwrap_or(0)) << (32 * j);
        }
        let low_limbs = self.limbs.iter().take(word).any(|&limb| limb != 0);
        let low_bits = bit > 0 && self.limbs.get(word).is_some_and(|&limb| limb & ((1u32 << bit) - 1) != 0);
        ((window >> bit) as u64, shift, low_limbs || low_bits)
    }
}

fn big_pow2(exponent: u32) -> Big {
    let mut big = Big::from_u64(1);
    big.shl(exponent);
    big
}

fn big_pow10(exponent: u32) -> Big {
    let mut big = Big::from_u64(1);
    big.mul_pow10(exponent);
    big
}

/// Rounds `(m + sticky·ε) · 2^e2` to the nearest binary64, ties to even.
/// `m` has bit 63 set.
fn round_to_f64(m: u64, e2: i32, sticky: bool) -> f64 {
    // The value's binary exponent: m·2^e2 is in [2^(e2+63), 2^(e2+64)).
    let exponent = e2 + 63;
    if exponent > 1023 {
        return f64::INFINITY;
    }
    // Keep 53 bits for normal results, fewer for subnormal ones.
    let keep = if exponent >= -1022 { 53 } else { 53 - (-1022 - exponent) };
    if keep < 0 {
        return 0.0;
    }
    let drop = (64 - keep) as u32;
    let (kept, remainder, half) = if drop >= 64 {
        (0u64, m, 1u64 << 63)
    } else {
        (m >> drop, m & ((1u64 << drop) - 1), 1u64 << (drop - 1))
    };
    let round_up = remainder > half || (remainder == half && (sticky || kept & 1 == 1));
    let mut mantissa = kept + u64::from(round_up);
    // `mantissa · 2^(exponent + 1 − keep)`, built directly.
    let mut value_exponent = exponent;
    if keep == 53 {
        if mantissa == 1 << 53 {
            mantissa >>= 1;
            value_exponent += 1;
            if value_exponent > 1023 {
                return f64::INFINITY;
            }
        }
        let biased = (value_exponent + 1023) as u64;
        f64::from_bits((biased << 52) | (mantissa & ((1 << 52) - 1)))
    } else {
        // Subnormal: the mantissa counts units of 2^-1074; a carry into bit
        // 52 yields the smallest normal number, which the bit pattern
        // expresses by itself.
        f64::from_bits(mantissa)
    }
}

/// The significant digits kept when parsing; any digit beyond them only
/// matters as a nonzero tail, which one extra digit represents exactly
/// enough (binary64 needs at most 767 digits to decide rounding).
const MAX_DIGITS: usize = 800;

/// `±digits · 10^exponent` correctly rounded to binary64. `digits` are ASCII
/// decimal digits (any count, leading zeros allowed). Overflow gives an
/// infinity.
pub fn decimal_to_f64(negative: bool, digits: &[u8], exponent: i64) -> f64 {
    let magnitude = unsigned_decimal_to_f64(digits, exponent);
    if negative { -magnitude } else { magnitude }
}

fn unsigned_decimal_to_f64(digits: &[u8], exponent: i64) -> f64 {
    let start = digits.iter().position(|&d| d != b'0').unwrap_or(digits.len());
    let digits = digits.get(start..).unwrap_or(&[]);
    let end = digits.iter().rposition(|&d| d != b'0').map_or(0, |i| i + 1);
    let (digits, zeros) = digits.split_at(end);
    if digits.is_empty() {
        return 0.0;
    }
    let (digits, dropped, sticky) = match digits.split_at_checked(MAX_DIGITS) {
        Some((kept, rest)) if !rest.is_empty() => (kept, rest.len(), rest.iter().any(|&d| d != b'0')),
        _ => (digits, 0, false),
    };
    // Trailing zeros and dropped digits move into the exponent.
    let mut exponent = exponent.saturating_add(zeros.len() as i64).saturating_add(dropped as i64);
    // The value is below 10^point.
    let point = exponent.saturating_add(digits.len() as i64);
    if point > 310 {
        return f64::INFINITY;
    }
    if point < -324 {
        return 0.0;
    }
    let mut n = Big::from_u64(0);
    for &d in digits {
        n.mul_small(10);
        n.add_small(u32::from(d - b'0'));
    }
    if sticky {
        n.mul_small(10);
        n.add_small(1);
        exponent -= 1;
    }
    if exponent >= 0 {
        n.mul_pow10(exponent as u32);
        let (m, e2, sticky) = n.top64();
        return round_to_f64(m, e2, sticky);
    }
    // n / 10^−exponent, scaled by 2^s so the quotient is in [2^64, 2^66).
    let mut d = big_pow10((-exponent) as u32);
    let s = 65 - n.bit_length() as i32 + d.bit_length() as i32;
    if s >= 0 {
        n.shl(s as u32);
    } else {
        d.shl((-s) as u32);
    }
    let mut divisor = d;
    divisor.shl(66);
    let mut quotient: u128 = 0;
    for _ in 0..=66 {
        quotient <<= 1;
        if n.cmp(&divisor) != Ordering::Less {
            n.sub(&divisor);
            quotient |= 1;
        }
        divisor.shr1();
    }
    let shift = (128 - quotient.leading_zeros()).saturating_sub(64);
    let top = (quotient >> shift) as u64;
    let lost = quotient & ((1u128 << shift) - 1) != 0;
    round_to_f64(top, shift as i32 - s, !n.is_zero() || lost)
}

/// Parses a JSON number (RFC 8259 §6) with correct rounding. Returns `None`
/// when `text` is not exactly one JSON number; an out-of-range magnitude
/// gives an infinity.
pub fn parse_json_number(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let (negative, rest) = match bytes.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, bytes),
    };
    let integer_len = rest.iter().take_while(|b| b.is_ascii_digit()).count();
    let (integer, rest) = rest.split_at(integer_len);
    if integer.is_empty() || (integer.len() > 1 && integer.first() == Some(&b'0')) {
        return None;
    }
    let (fraction, rest) = match rest.split_first() {
        Some((b'.', after)) => {
            let len = after.iter().take_while(|b| b.is_ascii_digit()).count();
            if len == 0 {
                return None;
            }
            after.split_at(len)
        }
        _ => (&rest[..0], rest),
    };
    let (exponent, rest) = match rest.split_first() {
        Some((b'e' | b'E', after)) => {
            let (exponent_negative, after) = match after.split_first() {
                Some((b'-', a)) => (true, a),
                Some((b'+', a)) => (false, a),
                _ => (false, after),
            };
            let len = after.iter().take_while(|b| b.is_ascii_digit()).count();
            if len == 0 {
                return None;
            }
            let (exponent_digits, after) = after.split_at(len);
            // Saturate: anything past ±10^9 is far outside binary64 anyway.
            let mut value: i64 = 0;
            for &d in exponent_digits {
                value = (value * 10 + i64::from(d - b'0')).min(1_000_000_000);
            }
            (if exponent_negative { -value } else { value }, after)
        }
        _ => (0, rest),
    };
    if !rest.is_empty() {
        return None;
    }
    let mut digits = Vec::with_capacity(integer.len() + fraction.len());
    digits.extend_from_slice(integer);
    digits.extend_from_slice(fraction);
    Some(decimal_to_f64(negative, &digits, exponent - fraction.len() as i64))
}

/// The shortest decimal digits that round-trip to `v` (positive, finite,
/// nonzero), closest to `v` when several do, ties to an even digit. Returns
/// the digits and the point position `n`: v ≈ 0.d₁d₂… · 10^n.
fn shortest_digits(v: f64) -> (Vec<u8>, i32) {
    let bits = v.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1 << 52) - 1);
    let (f, e) = if biased == 0 { (fraction, -1074) } else { (fraction | (1 << 52), biased - 1075) };
    // Round-half-even parsing accepts the interval's ends for even f.
    let even = f & 1 == 0;
    let boundary = f == 1 << 52 && biased > 1;

    let mut r = Big::from_u64(f);
    let (mut s, mut m_plus, mut m_minus);
    if e >= 0 {
        if boundary {
            r.shl(e as u32 + 2);
            s = Big::from_u64(4);
            m_plus = big_pow2(e as u32 + 1);
            m_minus = big_pow2(e as u32);
        } else {
            r.shl(e as u32 + 1);
            s = Big::from_u64(2);
            m_plus = big_pow2(e as u32);
            m_minus = big_pow2(e as u32);
        }
    } else if boundary {
        r.shl(2);
        s = big_pow2((2 - e) as u32);
        m_plus = Big::from_u64(2);
        m_minus = Big::from_u64(1);
    } else {
        r.shl(1);
        s = big_pow2((1 - e) as u32);
        m_plus = Big::from_u64(1);
        m_minus = Big::from_u64(1);
    }

    // Estimate k = ⌈log10 v⌉; it is exact or one too small.
    let log2_floor = e + 64 - f.leading_zeros() as i32 - 1;
    let mut k = (f64::from(log2_floor) * 0.30102999566398114 - 1e-10).ceil() as i32;
    if k >= 0 {
        s.mul_pow10(k as u32);
    } else {
        let scale = (-k) as u32;
        r.mul_pow10(scale);
        m_plus.mul_pow10(scale);
        m_minus.mul_pow10(scale);
    }
    let reaches_high = |r: &Big, m_plus: &Big, s: &Big| {
        let mut sum = r.clone();
        sum.add(m_plus);
        match sum.cmp(s) {
            Ordering::Greater => true,
            Ordering::Equal => even,
            Ordering::Less => false,
        }
    };
    if reaches_high(&r, &m_plus, &s) {
        k += 1;
    } else {
        r.mul_small(10);
        m_plus.mul_small(10);
        m_minus.mul_small(10);
    }

    let mut digits = Vec::with_capacity(17);
    loop {
        let mut digit = 0u8;
        while r.cmp(&s) != Ordering::Less {
            r.sub(&s);
            digit += 1;
        }
        let low = match r.cmp(&m_minus) {
            Ordering::Less => true,
            Ordering::Equal => even,
            Ordering::Greater => false,
        };
        let high = reaches_high(&r, &m_plus, &s);
        match (low, high) {
            (false, false) => {
                digits.push(digit);
                r.mul_small(10);
                m_plus.mul_small(10);
                m_minus.mul_small(10);
            }
            (true, false) => {
                digits.push(digit);
                break;
            }
            (false, true) => {
                digits.push(digit + 1);
                break;
            }
            (true, true) => {
                let mut twice = r.clone();
                twice.shl(1);
                let up = match twice.cmp(&s) {
                    Ordering::Less => false,
                    Ordering::Greater => true,
                    Ordering::Equal => digit % 2 == 1,
                };
                digits.push(digit + u8::from(up));
                break;
            }
        }
    }
    (digits, k)
}

/// ECMAScript `Number::toString(x)`: the shortest round-trip digits,
/// positional when 1e−6 ≤ |x| < 1e21 and exponential otherwise. `-0` is
/// `"0"`.
pub fn format_number(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() };
    }
    if x == 0.0 {
        return "0".to_string();
    }
    let mut out = String::new();
    if x < 0.0 {
        out.push('-');
    }
    let (digits, n) = shortest_digits(x.abs());
    let k = digits.len() as i32;
    let push_digits = |out: &mut String, digits: &[u8]| {
        for &d in digits {
            out.push(char::from(b'0' + d));
        }
    };
    if k <= n && n <= 21 {
        push_digits(&mut out, &digits);
        for _ in 0..n - k {
            out.push('0');
        }
    } else if 0 < n && n <= 21 {
        let (whole, fraction) = digits.split_at(n as usize);
        push_digits(&mut out, whole);
        out.push('.');
        push_digits(&mut out, fraction);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        for _ in 0..-n {
            out.push('0');
        }
        push_digits(&mut out, &digits);
    } else {
        let (first, rest) = digits.split_at(1);
        push_digits(&mut out, first);
        if !rest.is_empty() {
            out.push('.');
            push_digits(&mut out, rest);
        }
        out.push('e');
        out.push(if n - 1 < 0 { '-' } else { '+' });
        out.push_str(&(n - 1).unsigned_abs().to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::rng::SplitMix64;

    #[test]
    fn formats_like_ecmascript() {
        let cases: &[(f64, &str)] = &[
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (0.1, "0.1"),
            (0.1 + 0.2, "0.30000000000000004"),
            (100.0, "100"),
            (123456789.0, "123456789"),
            (1e20, "100000000000000000000"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (0.000001, "0.000001"),
            (0.0000012, "0.0000012"),
            (1e-7, "1e-7"),
            (1.25e-7, "1.25e-7"),
            (5e-324, "5e-324"),
            (1.7976931348623157e308, "1.7976931348623157e+308"),
            (2.2250738585072014e-308, "2.2250738585072014e-308"),
            (9007199254740992.0, "9007199254740992"),
            (9007199254740993.0, "9007199254740992"),
            (123.456, "123.456"),
            (1e100, "1e+100"),
            (4.35, "4.35"),
            (0.3, "0.3"),
            (2.0f64.powi(63), "9223372036854776000"),
            (f64::NAN, "NaN"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
        ];
        for &(value, text) in cases {
            assert_eq!(format_number(value), text, "{value:e}");
        }
    }

    #[test]
    fn parses_json_numbers() {
        let cases: &[(&str, f64)] = &[
            ("0", 0.0),
            ("-0", -0.0),
            ("1", 1.0),
            ("-12.5", -12.5),
            ("1e3", 1000.0),
            ("1E+3", 1000.0),
            ("1.5e-3", 0.0015),
            ("0.1", 0.1),
            ("9007199254740993", 9007199254740992.0),
            ("9007199254740995", 9007199254740996.0),
            ("2.2250738585072011e-308", 2.225073858507201e-308),
            ("4.9406564584124654e-324", 5e-324),
            ("2.4703282292062327e-324", 0.0),
            ("2.4703282292062328e-324", 5e-324),
            ("1.7976931348623157e308", 1.7976931348623157e308),
            ("1.7976931348623158e308", 1.7976931348623157e308),
            ("1e400", f64::INFINITY),
            ("1e-400", 0.0),
            ("0e999999999999999999999", 0.0),
            ("123456789012345678901234567890", 1.2345678901234568e29),
        ];
        for &(text, value) in cases {
            let parsed = parse_json_number(text).unwrap();
            assert_eq!(parsed.to_bits(), value.to_bits(), "{text}");
        }
        for bad in ["", "-", "01", "1.", ".5", "+1", "1e", "1e+", "0x10", "1.5.2", " 1", "1 ", "NaN", "--1"] {
            assert_eq!(parse_json_number(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn shortest_ties_pick_the_even_digit() {
        // 1096351047260804.25 lies exactly between the 17-digit candidates
        // …804.2 and …804.3, both of which round-trip.
        assert_eq!(format_number(1096351047260804.0 + 0.25), "1096351047260804.2");
    }

    #[test]
    fn halfway_cases_round_to_even() {
        // 2^53 + 1 and 2^53 + 3 are exactly halfway between neighbours.
        assert_eq!(parse_json_number("9007199254740993").unwrap(), 9007199254740992.0);
        assert_eq!(parse_json_number("9007199254740993.0000000000000000000001").unwrap(), 9007199254740994.0);
        // The classic hard case: many digits just above a halfway point.
        let long = format!("1.00000000000000011102230246251565404236316680908203125{}1", "0".repeat(900));
        assert_eq!(parse_json_number(&long).unwrap(), 1.0000000000000002);
        let exact_half = "1.00000000000000011102230246251565404236316680908203125";
        assert_eq!(parse_json_number(exact_half).unwrap(), 1.0);
    }

    #[test]
    fn round_trips_random_doubles() {
        let mut rng = SplitMix64::new(5);
        for _ in 0..20_000 {
            let value = f64::from_bits(rng.next_u64());
            if !value.is_finite() {
                continue;
            }
            let text = format_number(value);
            let back = parse_json_number(&text).unwrap();
            assert_eq!(
                back.to_bits(),
                if value == 0.0 { 0.0f64.to_bits() } else { value.to_bits() },
                "{text}"
            );
            // The core library's shortest digits are an independent oracle.
            let reference: f64 = format!("{:e}", value).parse().unwrap();
            assert_eq!(reference.to_bits(), back.to_bits());
            let ours = significant_digits(&text);
            let theirs = significant_digits(&format!("{:e}", value.abs()));
            if ours != theirs {
                // An exact tie between two shortest candidates: ECMAScript
                // picks the even digit, the core library rounds up.
                assert_eq!(ours.len(), theirs.len(), "{value:e}");
                assert!(ours.ends_with(['0', '2', '4', '6', '8']), "{value:e}: {ours} vs {theirs}");
            }
        }
    }

    #[test]
    fn parses_like_the_core_library() {
        let mut rng = SplitMix64::new(9);
        for _ in 0..20_000 {
            let digits = 1 + rng.next_u64() % 30;
            let mut text = String::new();
            if rng.next_u64().is_multiple_of(2) {
                text.push('-');
            }
            text.push(char::from(b'1' + (rng.next_u64() % 9) as u8));
            for _ in 1..digits {
                text.push(char::from(b'0' + (rng.next_u64() % 10) as u8));
            }
            let exponent = (rng.next_u64() % 700) as i64 - 350;
            text.push_str(&format!("e{exponent}"));
            let ours = parse_json_number(&text).unwrap();
            let theirs: f64 = text.parse().unwrap();
            assert_eq!(ours.to_bits(), theirs.to_bits(), "{text}");
        }
    }

    fn significant_digits(text: &str) -> String {
        let mantissa = text.split(['e', 'E']).next().unwrap_or("");
        let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
        digits.trim_start_matches('0').trim_end_matches('0').to_string()
    }
}
