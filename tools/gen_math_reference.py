#!/usr/bin/env python3
"""Generate high-precision reference values for crates/desen-core/src/base/math.

Each table row holds the bit patterns of the inputs and of the correctly
rounded binary64 result, computed with the decimal module at 60+ digits
(pi at 1250 digits, so even 1e308 radians reduce exactly). Inputs come from a
fixed-seed generator, so the output is deterministic.
Usage: tools/gen_math_reference.py [--check]
"""
import math
import os
import random
import struct
import sys
from decimal import Decimal, ROUND_HALF_EVEN, getcontext, localcontext

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "crates/desen-core/src/base/math/reference.rs")
PREC = 60
getcontext().prec = PREC


def arctan_inverse(n, prec):
    with localcontext() as c:
        c.prec = prec + 10
        x = Decimal(1) / n
        x2 = x * x
        total, term, k = x, x, 1
        limit = Decimal(10) ** -(prec + 5)
        while True:
            term = -term * x2
            k += 2
            piece = term / k
            if abs(piece) < limit:
                break
            total += piece
        return total


with localcontext() as ctx:
    ctx.prec = 1260
    PI_LONG = 16 * arctan_inverse(5, 1250) - 4 * arctan_inverse(239, 1250)
    HALF_PI_LONG = PI_LONG / 2
PI = +PI_LONG
LN2 = Decimal(2).ln()


def bits(x):
    return struct.unpack("<Q", struct.pack("<d", x))[0]


def D(x):
    return Decimal(x)  # exact


def to_float(d):
    return float(d)


def sin_series(r):
    with localcontext() as c:
        c.prec = PREC + 10
        r2 = r * r
        total, term, k = r, r, 1
        while True:
            term = -term * r2 / ((k + 1) * (k + 2))
            k += 2
            if term == 0 or abs(term) < abs(total) * Decimal(10) ** -(PREC + 5):
                break
            total += term
        return +total


def cos_series(r):
    with localcontext() as c:
        c.prec = PREC + 10
        r2 = r * r
        total, term, k = Decimal(1), Decimal(1), 0
        while True:
            term = -term * r2 / ((k + 1) * (k + 2))
            k += 2
            if term == 0 or abs(term) < Decimal(10) ** -(PREC + 5):
                break
            total += term
        return +total


def reduce_radians(x):
    with localcontext() as c:
        c.prec = 1250
        xd = D(x)
        n = (xd / HALF_PI_LONG).to_integral_value(rounding=ROUND_HALF_EVEN)
        r = xd - n * HALF_PI_LONG
    return int(n) % 4, +r


def ref_sin(x):
    q, r = reduce_radians(x)
    return [sin_series(r), cos_series(r), -sin_series(r), -cos_series(r)][q]


def ref_cos(x):
    q, r = reduce_radians(x)
    return [cos_series(r), -sin_series(r), -cos_series(r), sin_series(r)][q]


def ref_tan(x):
    return ref_sin(x) / ref_cos(x)


def atan_small(x):
    with localcontext() as c:
        c.prec = PREC + 10
        # Three halvings: atan(x) = 2·atan(x / (1 + √(1 + x²))).
        for _ in range(3):
            x = x / (1 + (1 + x * x).sqrt())
        x2 = x * x
        total, term, k = x, x, 1
        while True:
            term = -term * x2
            k += 2
            piece = term / k
            if piece == 0 or abs(piece) < abs(total) * Decimal(10) ** -(PREC + 5):
                break
            total += piece
        return +(total * 8)


def ref_atan_d(x):
    if x == 0:
        return Decimal(0)
    if abs(x) > 1:
        a = PI / 2 - atan_small(1 / abs(x))
        return a if x > 0 else -a
    return atan_small(x)


def ref_atan(x):
    return ref_atan_d(D(x))


def ref_asin(x):
    xd = D(x)
    if abs(xd) == 1:
        return PI / 2 * xd
    return ref_atan_d(xd / (1 - xd * xd).sqrt())


def ref_acos(x):
    return PI / 2 - ref_asin(x)


def ref_atan2_d(y, x):
    if x > 0:
        return ref_atan_d(y / x)
    if y >= 0:
        return ref_atan_d(y / x) + PI
    return ref_atan_d(y / x) - PI


def ref_atan2(y, x):
    return ref_atan2_d(D(y), D(x))


def ref_exp(x):
    return D(x).exp()


def ref_exp2(x):
    with localcontext() as c:
        c.prec = PREC + 10
        return +(D(x) * LN2).exp()


def ref_ln(x):
    return D(x).ln()


def ref_log2(x):
    with localcontext() as c:
        c.prec = PREC + 10
        return +(D(x).ln() / Decimal(2).ln())


def ref_log10(x):
    return D(x).log10()


def ref_pow(x, y):
    with localcontext() as c:
        c.prec = PREC + 20
        if x < 0:
            sign = -1 if int(y) % 2 else 1
            return +(sign * (D(y) * D(-x).ln()).exp())
        return +(D(y) * D(x).ln()).exp()


def ref_cbrt(x):
    with localcontext() as c:
        c.prec = PREC + 10
        v = (D(abs(x)).ln() / 3).exp()
        return +(v if x > 0 else -v)


def ref_hypot(x, y):
    return (D(x) * D(x) + D(y) * D(y)).sqrt()


def reduce_degrees(x):
    with localcontext() as c:
        c.prec = 400
        xd = D(x)
        n = (xd / 90).to_integral_value(rounding=ROUND_HALF_EVEN)
        d = xd - n * 90
    return int(n) % 4, d


def radians_of(d):
    with localcontext() as c:
        c.prec = PREC + 10
        return +(d * PI_LONG / 180)


def ref_sin_degrees(x):
    q, d = reduce_degrees(x)
    r = radians_of(d)
    return [sin_series(r), cos_series(r), -sin_series(r), -cos_series(r)][q]


def ref_cos_degrees(x):
    q, d = reduce_degrees(x)
    r = radians_of(d)
    return [cos_series(r), -sin_series(r), -cos_series(r), sin_series(r)][q]


def ref_atan2_degrees(y, x):
    with localcontext() as c:
        c.prec = PREC + 10
        return +(ref_atan2_d(D(y), D(x)) * 180 / PI_LONG)


def ref_fmod(x, y):
    return Decimal(math.fmod(x, y))  # the C fmod is exact


def log_uniform(rng, lo_exp, hi_exp):
    return 2.0 ** rng.uniform(lo_exp, hi_exp) * rng.uniform(1.0, 2.0)


def tables():
    rng = random.Random(20260927)
    out = {}

    def unary(name, fn, inputs):
        rows = []
        for x in inputs:
            rows.append((bits(x), bits(to_float(fn(x)))))
        out[name] = rows

    def binary(name, fn, inputs):
        rows = []
        for x, y in inputs:
            rows.append((bits(x), bits(y), bits(to_float(fn(x, y)))))
        out[name] = rows

    exp_in = [rng.uniform(-745.0, 709.7) for _ in range(150)]
    exp_in += [rng.uniform(-1.0, 1.0) for _ in range(50)]
    exp_in += [0.5, -0.5, 1.0, -1.0, 1e-9, -1e-9, 709.78, -708.5, -740.0, 0.34657359027997264, 1.0397207708399179]
    unary("EXP", ref_exp, exp_in)

    exp2_in = [rng.uniform(-1074.0, 1023.99) for _ in range(150)]
    exp2_in += [rng.uniform(-2.0, 2.0) for _ in range(50)]
    exp2_in += [0.5, -0.5, 0.1, -1022.5, -1070.3, 1023.5]
    unary("EXP2", ref_exp2, exp2_in)

    log_in = [log_uniform(rng, -1070, 1020) for _ in range(150)]
    log_in += [rng.uniform(0.5, 2.0) for _ in range(50)]
    log_in += [1.0 + 2.0 ** -40, 1.0 - 2.0 ** -40, 5e-324, 1e-310, 1.7976931348623157e308, 0.7071067811865476, 1.4142135623730951]
    unary("LN", ref_ln, log_in)
    unary("LOG2", ref_log2, log_in)
    unary("LOG10", ref_log10, log_in)

    pow_in = [(rng.uniform(0.0, 100.0), rng.uniform(-50.0, 50.0)) for _ in range(120)]
    pow_in += [(log_uniform(rng, -20, 20), rng.uniform(-30.0, 30.0)) for _ in range(40)]
    pow_in += [(-rng.uniform(0.1, 10.0), float(rng.randint(-20, 20))) for _ in range(30)]
    pow_in += [(1.0 + rng.uniform(-1e-7, 1e-7), rng.uniform(-3e9, 3e9)) for _ in range(10)]
    pow_in += [(2.4, 2.4), (0.055, 2.4), (1.055, 2.4), (10.0, 3.0), (10.0, -3.0), (2.0, 0.5), (7.0, 1.0 / 3.0)]
    binary("POW", ref_pow, pow_in)

    trig_in = [rng.uniform(-10.0, 10.0) for _ in range(100)]
    trig_in += [rng.uniform(-1e6, 1e6) for _ in range(40)]
    trig_in += [log_uniform(rng, 20, 1020) * rng.choice([-1, 1]) for _ in range(40)]
    trig_in += [log_uniform(rng, -60, -1) for _ in range(20)]
    trig_in += [math.pi / 2, math.pi, 3 * math.pi / 2, 2 * math.pi, 1e22, 1.7976931348623157e308, 0.7853981633974483]
    tan_in = trig_in + [rng.uniform(-100.0, 100.0) for _ in range(200)]
    tan_in += [k * math.pi / 2 + rng.uniform(-1e-3, 1e-3) for k in range(-9, 10, 2)]
    unary("SIN", ref_sin, trig_in)
    unary("COS", ref_cos, trig_in)
    unary("TAN", ref_tan, tan_in)

    inverse_in = [rng.uniform(-1.0, 1.0) for _ in range(150)]
    inverse_in += [log_uniform(rng, -60, -2) * rng.choice([-1, 1]) for _ in range(30)]
    inverse_in += [0.5, -0.5, 0.975, -0.975, 0.9999999999, 1.0, -1.0]
    unary("ASIN", ref_asin, inverse_in)
    unary("ACOS", ref_acos, inverse_in)

    atan_in = [rng.uniform(-3.0, 3.0) for _ in range(100)]
    atan_in += [log_uniform(rng, -60, 70) * rng.choice([-1, 1]) for _ in range(80)]
    atan_in += [0.4375, 0.6875, 1.1875, 2.4375, 1.0, -1.0]
    unary("ATAN", ref_atan, atan_in)

    atan2_in = [(rng.uniform(-10.0, 10.0), rng.uniform(-10.0, 10.0)) for _ in range(150)]
    atan2_in += [(log_uniform(rng, -40, 40) * rng.choice([-1, 1]), log_uniform(rng, -40, 40) * rng.choice([-1, 1])) for _ in range(50)]
    binary("ATAN2", ref_atan2, atan2_in)

    cbrt_in = [log_uniform(rng, -1070, 1020) * rng.choice([-1, 1]) for _ in range(150)]
    cbrt_in += [rng.uniform(-10.0, 10.0) for _ in range(50)]
    cbrt_in += [2.0, 3.0, 1e-320]
    unary("CBRT", ref_cbrt, cbrt_in)

    hypot_in = [(rng.uniform(-100.0, 100.0), rng.uniform(-100.0, 100.0)) for _ in range(150)]
    hypot_in += [(log_uniform(rng, -1070, 1020), log_uniform(rng, -1070, 1020)) for _ in range(40)]
    hypot_in += [(1e308, 1e308), (1e-310, 3e-310), (1.0, 1e-17)]
    binary("HYPOT", ref_hypot, hypot_in)

    degrees_in = [rng.uniform(-1000.0, 1000.0) for _ in range(150)]
    degrees_in += [float(rng.randint(-100000, 100000)) for _ in range(30)]
    degrees_in += [log_uniform(rng, 20, 1000) * rng.choice([-1, 1]) for _ in range(20)]
    degrees_in += [30.0, 45.0, 60.0, 120.0, 135.0, 150.0, 210.0, 1e-300, 359.99999999999994]
    unary("SIN_DEGREES", ref_sin_degrees, degrees_in)
    unary("COS_DEGREES", ref_cos_degrees, degrees_in)

    atan2_degrees_in = [(rng.uniform(-10.0, 10.0), rng.uniform(-10.0, 10.0)) for _ in range(150)]
    atan2_degrees_in += [(1.0, 3.0 ** 0.5), (3.0 ** 0.5, 1.0), (1e-300, -1.0), (-1e-300, 1.0)]
    binary("ATAN2_DEGREES", ref_atan2_degrees, atan2_degrees_in)

    fmod_in = [(rng.uniform(-1e6, 1e6), rng.uniform(-100.0, 100.0)) for _ in range(100)]
    fmod_in += [(log_uniform(rng, -1070, 1020) * rng.choice([-1, 1]), log_uniform(rng, -1070, 1020)) for _ in range(100)]
    fmod_in += [(5e-324, 1e-323), (1e308, 3.0), (-7.5, 2.0), (360.0, 360.0)]
    binary("FMOD", ref_fmod, fmod_in)
    return out


def render(out):
    lines = [
        "// @generated by tools/gen_math_reference.py; do not edit.",
        "// Rows are bit patterns: inputs, then the correctly rounded result.",
        "",
    ]
    for name, rows in out.items():
        width = len(rows[0])
        kind = "(u64, u64)" if width == 2 else "(u64, u64, u64)"
        lines.append(f"pub(super) const {name}: &[{kind}] = &[")
        for row in rows:
            lines.append("    (" + ", ".join(f"0x{v:016x}" for v in row) + "),")
        lines.append("];")
        lines.append("")
    return "\n".join(lines)


def main():
    text = render(tables())
    if "--check" in sys.argv[1:]:
        with open(OUT, encoding="utf-8") as f:
            if f.read() != text:
                sys.exit(f"{OUT} is out of date; run tools/gen_math_reference.py")
        return
    with open(OUT, "w", encoding="utf-8") as f:
        f.write(text)


if __name__ == "__main__":
    main()
