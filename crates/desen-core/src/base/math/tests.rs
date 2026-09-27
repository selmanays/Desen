use super::reference;
use super::*;

/// Distance in units in the last place between two finite values.
fn ulps(a: f64, b: f64) -> u64 {
    if a == b {
        return 0;
    }
    if a.is_nan() || b.is_nan() || a.is_infinite() || b.is_infinite() {
        return u64::MAX;
    }
    // Map the bit patterns onto a monotonic integer line.
    let key = |x: f64| {
        let bits = x.to_bits() as i64;
        if bits < 0 { i64::MIN - bits } else { bits }
    };
    key(a).abs_diff(key(b))
}

fn check_unary(name: &str, table: &[(u64, u64)], f: fn(f64) -> f64, max_ulps: u64) {
    for &(x, expected) in table {
        let (x, expected) = (f64::from_bits(x), f64::from_bits(expected));
        let got = f(x);
        let error = ulps(got, expected);
        assert!(error <= max_ulps, "{name}({x:e}) = {got:e}, expected {expected:e} ({error} ulps)");
    }
    assert!(!table.is_empty(), "{name}: empty table");
}

fn check_binary(name: &str, table: &[(u64, u64, u64)], f: fn(f64, f64) -> f64, max_ulps: u64) {
    for &(x, y, expected) in table {
        let (x, y, expected) = (f64::from_bits(x), f64::from_bits(y), f64::from_bits(expected));
        let got = f(x, y);
        let error = ulps(got, expected);
        assert!(error <= max_ulps, "{name}({x:e}, {y:e}) = {got:e}, expected {expected:e} ({error} ulps)");
    }
    assert!(!table.is_empty(), "{name}: empty table");
}

#[test]
fn exponentials_match_the_reference() {
    check_unary("exp", reference::EXP, exp, 1);
    check_unary("exp2", reference::EXP2, exp2, 1);
}

#[test]
fn logarithms_match_the_reference() {
    check_unary("ln", reference::LN, ln, 1);
    check_unary("log2", reference::LOG2, log2, 1);
    check_unary("log10", reference::LOG10, log10, 1);
}

#[test]
fn pow_matches_the_reference() {
    check_binary("pow", reference::POW, pow, 1);
}

#[test]
fn radian_trigonometry_matches_the_reference() {
    check_unary("sin", reference::SIN, sin, 1);
    check_unary("cos", reference::COS, cos, 1);
    check_unary("tan", reference::TAN, tan, 1);
    check_unary("asin", reference::ASIN, asin, 1);
    check_unary("acos", reference::ACOS, acos, 1);
    check_unary("atan", reference::ATAN, atan, 1);
    check_binary("atan2", reference::ATAN2, atan2, 1);
}

#[test]
fn degree_trigonometry_matches_the_reference() {
    check_unary("sin_degrees", reference::SIN_DEGREES, sin_degrees, 1);
    check_unary("cos_degrees", reference::COS_DEGREES, cos_degrees, 1);
    // The radian result's error (below one ulp) is rescaled by 180/π.
    check_binary("atan2_degrees", reference::ATAN2_DEGREES, atan2_degrees, 2);
}

#[test]
fn roots_and_remainders_match_the_reference() {
    check_unary("cbrt", reference::CBRT, cbrt, 1);
    check_binary("hypot", reference::HYPOT, hypot, 1);
    check_binary("fmod", reference::FMOD, fmod, 0);
}

#[test]
fn degree_functions_are_exact_on_the_axes() {
    for k in -40i32..=40 {
        let degrees = f64::from(k) * 90.0;
        let (s, c) = match k.rem_euclid(4) {
            0 => (0.0, 1.0),
            1 => (1.0, 0.0),
            2 => (0.0, -1.0),
            _ => (-1.0, 0.0),
        };
        assert_eq!(sin_degrees(degrees).to_bits(), f64::to_bits(s), "sin {degrees}");
        assert_eq!(cos_degrees(degrees).to_bits(), f64::to_bits(c), "cos {degrees}");
    }
    assert_eq!(sin_degrees(1e300).to_bits(), sin_degrees(fmod(1e300, 360.0)).to_bits());
    assert_eq!(sin_degrees(30.0), 0.5);
    assert_eq!(cos_degrees(60.0), 0.5);
    assert_eq!(sin_degrees(-0.0).to_bits(), 0.0f64.to_bits());
    assert!(sin_degrees(f64::INFINITY).is_nan());
    assert!(cos_degrees(f64::NAN).is_nan());
}

#[test]
fn atan2_degrees_range_and_exact_cases() {
    assert_eq!(atan2_degrees(0.0, 0.0), 0.0);
    assert_eq!(atan2_degrees(0.0, -1.0), 180.0);
    assert_eq!(atan2_degrees(-0.0, -1.0), 180.0);
    assert_eq!(atan2_degrees(1.0, 0.0), 90.0);
    assert_eq!(atan2_degrees(-1.0, 0.0), -90.0);
    assert_eq!(atan2_degrees(2.0, 2.0), 45.0);
    assert_eq!(atan2_degrees(2.0, -2.0), 135.0);
    assert_eq!(atan2_degrees(-2.0, -2.0), -135.0);
    assert_eq!(atan2_degrees(-2.0, 2.0), -45.0);
    assert_eq!(atan2_degrees(-1e-300, -1.0), 180.0);
    let mut rng = crate::base::rng::SplitMix64::new(3);
    for _ in 0..10_000 {
        let y = (rng.next_u64() as i64) as f64 / 1e15;
        let x = (rng.next_u64() as i64) as f64 / 1e15;
        let angle = atan2_degrees(y, x);
        assert!(angle > -180.0 && angle <= 180.0, "atan2_degrees({y}, {x}) = {angle}");
    }
}

#[test]
fn special_values_follow_c99() {
    let nan = f64::NAN;
    let inf = f64::INFINITY;
    assert_eq!(exp(0.0), 1.0);
    assert_eq!(exp(inf), inf);
    assert_eq!(exp(-inf), 0.0);
    assert_eq!(exp(1000.0), inf);
    assert_eq!(exp(-1000.0), 0.0);
    assert!(exp(nan).is_nan());
    assert_eq!(exp2(10.0), 1024.0);
    assert_eq!(exp2(-1074.0), 5e-324);
    assert_eq!(exp2(1024.0), inf);
    assert_eq!(exp2(-2000.0), 0.0);
    assert_eq!(ln(1.0), 0.0);
    assert_eq!(ln(0.0), -inf);
    assert!(ln(-1.0).is_nan());
    assert_eq!(ln(inf), inf);
    for k in -1074..=1023 {
        assert_eq!(log2(exp2(f64::from(k))), f64::from(k), "log2(2^{k})");
    }
    assert_eq!(log10(1000.0), 3.0);
    assert_eq!(log10(1e-5), -5.0);
    assert_eq!(pow(0.0, 0.0), 1.0);
    assert_eq!(pow(nan, 0.0), 1.0);
    assert_eq!(pow(1.0, nan), 1.0);
    assert_eq!(pow(2.0, 10.0), 1024.0);
    assert_eq!(pow(10.0, 3.0), 1000.0);
    assert_eq!(pow(-2.0, 3.0), -8.0);
    assert_eq!(pow(-2.0, 2.0), 4.0);
    assert!(pow(-2.0, 0.5).is_nan());
    assert_eq!(pow(0.0, -1.0), inf);
    assert_eq!(pow(10.0, 400.0), inf);
    assert_eq!(pow(10.0, -400.0), 0.0);
    assert_eq!(pow(2.0, -1074.0), 5e-324);
    assert_eq!(pow(4.0, 0.5), 2.0);
    assert_eq!(sin(0.0), 0.0);
    assert_eq!(cos(0.0), 1.0);
    assert!(sin(inf).is_nan());
    assert!(tan(nan).is_nan());
    assert_eq!(asin(1.0), std::f64::consts::FRAC_PI_2);
    assert_eq!(acos(-1.0), std::f64::consts::PI);
    assert_eq!(acos(1.0), 0.0);
    assert!(asin(1.5).is_nan());
    assert_eq!(atan(inf), std::f64::consts::FRAC_PI_2);
    assert_eq!(atan2(0.0, -1.0), std::f64::consts::PI);
    assert_eq!(atan2(1.0, 0.0), std::f64::consts::FRAC_PI_2);
    assert_eq!(atan2(inf, inf), std::f64::consts::FRAC_PI_4);
    assert_eq!(cbrt(27.0), 3.0);
    assert_eq!(cbrt(-8.0), -2.0);
    assert_eq!(cbrt(0.0), 0.0);
    assert_eq!(hypot(3.0, 4.0), 5.0);
    assert_eq!(hypot(inf, nan), inf);
    assert_eq!(hypot(nan, inf), inf);
    assert!(hypot(nan, 1.0).is_nan());
    assert!(fmod(1.0, 0.0).is_nan());
    assert_eq!(fmod(-7.5, 2.0), -1.5);
    assert_eq!(scalbn(1.0, -1074), 5e-324);
    assert_eq!(scalbn(1.0, 1024), inf);
    // Ties at the bottom of the subnormal range round to even.
    assert_eq!(scalbn(3.0, -1075), 1e-323);
    assert_eq!(scalbn(1.0, -1075), 0.0);
}

#[test]
fn rounding_follows_spec_05() {
    assert_eq!(round_half_away(2.5), 3.0);
    assert_eq!(round_half_away(-2.5), -3.0);
    assert_eq!(round_half_away(0.5), 1.0);
    assert_eq!(round_half_away(-0.5), -1.0);
    assert_eq!(round_half_away(1.49), 1.0);
    assert_eq!(round_half_away(0.49999999999999994), 0.0);
    assert_eq!(round_half_away(4503599627370497.0), 4503599627370497.0);
    assert!(round_half_away(f64::NAN).is_nan());
    assert_eq!(floor_to_step(7.0, 5.0), 5.0);
    assert_eq!(floor_to_step(-7.0, 5.0), -10.0);
    assert_eq!(ceil_to_step(7.0, 5.0), 10.0);
    assert_eq!(round_to_step(7.5, 5.0), 10.0);
    assert_eq!(round_to_step(-7.5, 5.0), -10.0);
    assert_eq!(round_to_step(12.0, 5.0), 10.0);
    assert_eq!(floor_to_step(2.7, 1.0), 2.0);
    assert_eq!(round_to_step(2.5, 1.0), 3.0);
    assert_eq!(floored_mod(7.0, 3.0), 1.0);
    assert_eq!(floored_mod(-7.0, 3.0), 2.0);
    assert_eq!(floored_mod(7.0, -3.0), -2.0);
    assert_eq!(floored_mod(-7.0, -3.0), -1.0);
    assert_eq!(floored_mod(6.0, 3.0), 0.0);
    assert_eq!(floored_mod(-1.0, 360.0), 359.0);
    assert!(floored_mod(1.0, 0.0).is_nan());
}

#[test]
fn trigonometry_is_bounded_on_random_inputs() {
    let mut rng = crate::base::rng::SplitMix64::new(11);
    for _ in 0..20_000 {
        let x = f64::from_bits(rng.next_u64());
        if !x.is_finite() {
            continue;
        }
        let (s, c) = (sin(x), cos(x));
        assert!((-1.0..=1.0).contains(&s) && (-1.0..=1.0).contains(&c), "sin/cos({x:e})");
        assert!((s * s + c * c - 1.0).abs() < 1e-15, "sin²+cos² at {x:e}");
        let d = sin_degrees(x);
        assert!((-1.0..=1.0).contains(&d), "sin_degrees({x:e})");
        let _ = tan(x);
        let _ = pow(x, f64::from_bits(rng.next_u64()));
        let _ = hypot(x, f64::from_bits(rng.next_u64()));
        let _ = fmod(x, f64::from_bits(rng.next_u64()));
    }
}

/// A broad sweep against the host libm, which is itself within about one
/// ulp; this only guards against gross porting mistakes the reference tables
/// might miss. `tan` is left out: host libms err by several ulps near its
/// poles, where the reference table checks it instead.
#[test]
fn agrees_with_the_host_libm_on_a_wide_sweep() {
    let mut rng = crate::base::rng::SplitMix64::new(99);
    let mut uniform = move |low: f64, high: f64| {
        let unit = (rng.next_u64() >> 11) as f64 / 9007199254740992.0;
        low + (high - low) * unit
    };
    for _ in 0..100_000 {
        let x = uniform(-700.0, 700.0);
        assert!(ulps(exp(x), x.exp()) <= 2, "exp({x:e})");
        assert!(ulps(exp2(x), x.exp2()) <= 2, "exp2({x:e})");
        let p = uniform(-1000.0, 1000.0).exp2() * uniform(1.0, 2.0);
        assert!(ulps(ln(p), p.ln()) <= 2, "ln({p:e})");
        assert!(ulps(log2(p), p.log2()) <= 2, "log2({p:e})");
        assert!(ulps(log10(p), p.log10()) <= 2, "log10({p:e})");
        let t = uniform(-100.0, 100.0);
        assert!(ulps(sin(t), t.sin()) <= 2, "sin({t:e})");
        assert!(ulps(cos(t), t.cos()) <= 2, "cos({t:e})");
        assert!(ulps(atan(t), t.atan()) <= 2, "atan({t:e})");
        let u = uniform(-1.0, 1.0);
        assert!(ulps(asin(u), u.asin()) <= 2, "asin({u:e})");
        assert!(ulps(acos(u), u.acos()) <= 2, "acos({u:e})");
        assert!(ulps(atan2(t, u), t.atan2(u)) <= 2, "atan2({t:e}, {u:e})");
        assert!(ulps(cbrt(p), p.cbrt()) <= 2, "cbrt({p:e})");
        assert!(ulps(hypot(t, u), t.hypot(u)) <= 2, "hypot({t:e}, {u:e})");
        let base = uniform(0.0, 50.0);
        let power = uniform(-60.0, 60.0);
        assert!(ulps(pow(base, power), base.powf(power)) <= 2, "pow({base:e}, {power:e})");
    }
}
