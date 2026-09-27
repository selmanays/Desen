#!/usr/bin/env python3
"""Reference values for the text tests, computed independently of the Rust
font code: advance widths (hmtx + HVAR) and outline bounds (glyf + gvar,
inferred deltas included) of characters at a variable-font instance.

Usage: font_reference.py FONT.ttf WEIGHT CHARS

Prints one line per character:
    U+XXXX glyph=N advance=A bounds=xmin,ymin,xmax,ymax
Values are in font units with y growing upward; bounds cover every point
(on- and off-curve), as `glyf` bounding boxes do.
"""

import struct
import sys


def u8(d, o):
    return d[o]


def u16(d, o):
    return struct.unpack_from(">H", d, o)[0]


def i16(d, o):
    return struct.unpack_from(">h", d, o)[0]


def u32(d, o):
    return struct.unpack_from(">I", d, o)[0]


def i32(d, o):
    return struct.unpack_from(">i", d, o)[0]


class Font:
    def __init__(self, data):
        self.d = data
        self.tables = {}
        for i in range(u16(data, 4)):
            tag, _, off, length = struct.unpack_from(">4sIII", data, 12 + 16 * i)
            self.tables[tag.decode("latin-1")] = (off, length)
        self.head = self.tables["head"][0]
        self.num_glyphs = u16(data, self.tables["maxp"][0] + 4)
        self.long_loca = i16(data, self.head + 50) == 1
        self.num_h_metrics = u16(data, self.tables["hhea"][0] + 34)
        self.axes = []
        if "fvar" in self.tables:
            f = self.tables["fvar"][0]
            axes_offset, count, size = u16(data, f + 4), u16(data, f + 8), u16(data, f + 10)
            for i in range(count):
                a = f + axes_offset + i * size
                self.axes.append((data[a:a + 4].decode(), i32(data, a + 4) / 65536,
                                  i32(data, a + 8) / 65536, i32(data, a + 12) / 65536))
        self.avar = []
        if "avar" in self.tables:
            a = self.tables["avar"][0] + 8
            for _ in self.axes:
                count = u16(data, a)
                self.avar.append([(i16(data, a + 2 + 4 * k) / 16384, i16(data, a + 4 + 4 * k) / 16384)
                                  for k in range(count)])
                a += 2 + 4 * count

    def cmap(self, c):
        d = self.d
        base = self.tables["cmap"][0]
        best = None
        for i in range(u16(d, base + 2)):
            platform, encoding, off = struct.unpack_from(">HHI", d, base + 4 + 8 * i)
            fmt = u16(d, base + off)
            rank = {(3, 10, 12): 0, (0, 4, 12): 1, (3, 1, 4): 3, (0, 3, 4): 4}.get((platform, encoding, fmt))
            if rank is not None and (best is None or rank < best[0]):
                best = (rank, base + off, fmt)
        _, sub, fmt = best
        if fmt == 12:
            for g in range(u32(d, sub + 12)):
                start, end, glyph = struct.unpack_from(">III", d, sub + 16 + 12 * g)
                if start <= c <= end:
                    return glyph + c - start
            return 0
        seg = u16(d, sub + 6) // 2
        ends, starts = sub + 14, sub + 16 + seg * 2
        deltas, ranges = starts + seg * 2, starts + seg * 4
        for s in range(seg):
            if u16(d, ends + 2 * s) >= c:
                if u16(d, starts + 2 * s) > c:
                    return 0
                ro = u16(d, ranges + 2 * s)
                if ro == 0:
                    return (c + u16(d, deltas + 2 * s)) & 0xFFFF
                g = u16(d, ranges + 2 * s + ro + 2 * (c - u16(d, starts + 2 * s)))
                return (g + u16(d, deltas + 2 * s)) & 0xFFFF if g else 0
        return 0

    def normalized(self, values):
        coords = []
        for index, (tag, lo, default, hi) in enumerate(self.axes):
            v = min(max(values.get(tag, default), lo), hi)
            if v < default:
                n = (v - default) / (default - lo)
            elif v > default:
                n = (v - default) / (hi - default)
            else:
                n = 0.0
            if index < len(self.avar) and self.avar[index]:
                n = segment_map(self.avar[index], n)
            n = max(-1.0, min(1.0, n))
            coords.append(round(n * 16384))  # Python rounds half to even.
        return coords

    # -- glyf ---------------------------------------------------------------

    def glyph_range(self, g):
        d = self.d
        loca = self.tables["loca"][0]
        if self.long_loca:
            start, end = u32(d, loca + 4 * g), u32(d, loca + 4 * g + 4)
        else:
            start, end = 2 * u16(d, loca + 2 * g), 2 * u16(d, loca + 2 * g + 2)
        glyf = self.tables["glyf"][0]
        return glyf + start, glyf + end

    def points(self, g, coords):
        """Resolved (x, y) points of glyph g at coords."""
        d = self.d
        start, end = self.glyph_range(g)
        if start == end:
            return []
        contours = i16(d, start)
        if contours >= 0:
            ends = [u16(d, start + 10 + 2 * k) for k in range(contours)]
            n = ends[-1] + 1 if ends else 0
            p = start + 10 + 2 * contours
            p += 2 + u16(d, p)
            flags = []
            while len(flags) < n:
                f = d[p]
                p += 1
                flags.append(f)
                if f & 8:
                    flags.extend([f] * d[p])
                    p += 1
            flags = flags[:n]
            xs, ys = [], []
            for out, short, same in ((xs, 2, 16), (ys, 4, 32)):
                v = 0
                for f in flags:
                    if f & short:
                        v += d[p] if f & same else -d[p]
                        p += 1
                    elif not f & same:
                        v += i16(d, p)
                        p += 2
                    out.append(v)
            pts = [(float(x), float(y)) for x, y in zip(xs, ys)]
            deltas = self.gvar_deltas(g, coords, pts + [(0.0, 0.0)] * 4, ends)
            return [(x + dx, y + dy) for (x, y), (dx, dy) in zip(pts, deltas)]
        comps = []
        p = start + 10
        while True:
            flags, glyph = u16(d, p), u16(d, p + 2)
            p += 4
            if flags & 1:
                a1, a2 = struct.unpack_from(">hh" if flags & 2 else ">HH", d, p)
                p += 4
            else:
                a1, a2 = struct.unpack_from(">bb" if flags & 2 else ">BB", d, p)
                p += 2
            m = [1.0, 0.0, 0.0, 1.0]
            if flags & 8:
                s = i16(d, p) / 16384
                m = [s, 0.0, 0.0, s]
                p += 2
            elif flags & 0x40:
                m = [i16(d, p) / 16384, 0.0, 0.0, i16(d, p + 2) / 16384]
                p += 4
            elif flags & 0x80:
                m = [i16(d, p + 2 * k) / 16384 for k in range(4)]
                p += 8
            comps.append((flags, glyph, a1, a2, m))
            if not flags & 0x20:
                break
        deltas = self.gvar_deltas(g, coords, [(float(c[2]), float(c[3])) for c in comps] + [(0.0, 0.0)] * 4, None)
        out = []
        for (flags, glyph, a1, a2, m), (dx, dy) in zip(comps, deltas):
            child = [(m[0] * x + m[2] * y, m[1] * x + m[3] * y) for x, y in self.points(glyph, coords)]
            if flags & 2:
                ox, oy = a1 + dx, a2 + dy
                if flags & 0x800:
                    ox, oy = m[0] * ox + m[2] * oy, m[1] * ox + m[3] * oy
            else:
                ox, oy = out[a1][0] - child[a2][0], out[a1][1] - child[a2][1]
            out.extend((x + ox, y + oy) for x, y in child)
        return out

    # -- variations -----------------------------------------------------------

    def gvar_deltas(self, g, coords, original, ends):
        n = len(original)
        total = [(0.0, 0.0)] * n
        if "gvar" not in self.tables or not any(coords):
            return total
        d = self.d
        gv = self.tables["gvar"][0]
        axis_count = u16(d, gv + 4)
        shared = gv + u32(d, gv + 8)
        long_offsets = u16(d, gv + 14) & 1
        data_offset = gv + u32(d, gv + 16)
        if long_offsets:
            start, end = u32(d, gv + 20 + 4 * g), u32(d, gv + 24 + 4 * g)
        else:
            start, end = 2 * u16(d, gv + 20 + 2 * g), 2 * u16(d, gv + 22 + 2 * g)
        if start >= end:
            return total
        base = data_offset + start
        count_field = u16(d, base)
        serialized = base + u16(d, base + 2)
        shared_points = None
        if count_field & 0x8000:
            shared_points, serialized = read_points(d, serialized)
        header = base + 4
        for _ in range(count_field & 0x0FFF):
            size, index = u16(d, header), u16(d, header + 2)
            header += 4
            if index & 0x8000:
                peak = [i16(d, header + 2 * a) for a in range(axis_count)]
                header += 2 * axis_count
            else:
                at = shared + (index & 0x0FFF) * axis_count * 2
                peak = [i16(d, at + 2 * a) for a in range(axis_count)]
            if index & 0x4000:
                lo = [i16(d, header + 2 * a) for a in range(axis_count)]
                hi = [i16(d, header + 2 * axis_count + 2 * a) for a in range(axis_count)]
                header += 4 * axis_count
            else:
                lo = [min(p, 0) for p in peak]
                hi = [max(p, 0) for p in peak]
            here = serialized
            serialized += size
            scalar = 1.0
            for a in range(axis_count):
                scalar *= region_scalar(coords[a], lo[a], peak[a], hi[a])
            if scalar == 0.0:
                continue
            if index & 0x2000:
                pts, here = read_points(d, here)
            else:
                pts = shared_points
            count = n if pts is None else len(pts)
            xs, here = read_deltas(d, here, count)
            ys, here = read_deltas(d, here, count)
            if pts is None:
                raw = list(zip(xs, ys))
            else:
                raw = [(0.0, 0.0)] * n
                touched = [False] * n
                for p, x, y in zip(pts, xs, ys):
                    if p < n:
                        raw[p] = (float(x), float(y))
                        touched[p] = True
                if ends is not None:
                    raw = infer(original, ends, touched, raw)
            total = [(tx + scalar * rx, ty + scalar * ry) for (tx, ty), (rx, ry) in zip(total, raw)]
        return total

    def advance(self, g, coords):
        d = self.d
        hmtx = self.tables["hmtx"][0]
        adv = float(u16(d, hmtx + 4 * min(g, self.num_h_metrics - 1)))
        if "HVAR" not in self.tables or not any(coords):
            return adv
        hv = self.tables["HVAR"][0]
        store = hv + u32(d, hv + 4)
        mapping = u32(d, hv + 8)
        if mapping:
            m = hv + mapping
            fmt, entry_format = d[m], d[m + 1]
            count, entries = (u16(d, m + 2), m + 4) if fmt == 0 else (u32(d, m + 2), m + 6)
            size = ((entry_format >> 4) & 3) + 1
            bits = (entry_format & 0xF) + 1
            i = min(g, count - 1)
            entry = int.from_bytes(d[entries + i * size: entries + (i + 1) * size], "big")
            outer, inner = entry >> bits, entry & ((1 << bits) - 1)
        else:
            outer, inner = 0, g
        return adv + store_delta(d, store, outer, inner, coords)


def segment_map(pairs, v):
    prev = None
    for frm, to in pairs:
        if v == frm:
            return to
        if v < frm:
            if prev is not None and frm > prev[0]:
                return prev[1] + (to - prev[1]) * (v - prev[0]) / (frm - prev[0])
            return v + to - frm
        prev = (frm, to)
    return v + prev[1] - prev[0] if prev else v


def region_scalar(v, lo, peak, hi):
    if peak == 0 or lo > peak or peak > hi or (lo < 0 < hi):
        return 1.0
    if v < lo or v > hi:
        return 0.0
    if v == peak:
        return 1.0
    if v < peak:
        return (v - lo) / (peak - lo)
    return (hi - v) / (hi - peak)


def store_delta(d, store, outer, inner, coords):
    regions = store + u32(d, store + 2)
    axis_count, region_count = u16(d, regions), u16(d, regions + 2)
    data = store + u32(d, store + 8 + 4 * outer)
    word_field, count = u16(d, data + 2), u16(d, data + 4)
    long_words, words = word_field & 0x8000, word_field & 0x7FFF
    indices = [u16(d, data + 6 + 2 * k) for k in range(count)]
    wide, narrow = (4, 2) if long_words else (2, 1)
    row = data + 6 + 2 * count + inner * (words * wide + (count - words) * narrow)
    total = 0.0
    for k, region in enumerate(indices):
        if k < words:
            value = i32(d, row) if long_words else i16(d, row)
            row += wide
        else:
            value = i16(d, row) if long_words else struct.unpack_from(">b", d, row)[0]
            row += narrow
        scalar = 1.0
        for a in range(axis_count):
            r = regions + 4 + (region * axis_count + a) * 6
            scalar *= region_scalar(coords[a], i16(d, r), i16(d, r + 2), i16(d, r + 4))
        total += scalar * value
    return total


def read_points(d, p):
    first = d[p]
    p += 1
    if first == 0:
        return None, p
    if first & 0x80:
        count = ((first & 0x7F) << 8) | d[p]
        p += 1
    else:
        count = first
    pts, last = [], 0
    while len(pts) < count:
        control = d[p]
        p += 1
        for _ in range((control & 0x7F) + 1):
            if control & 0x80:
                step = u16(d, p)
                p += 2
            else:
                step = d[p]
                p += 1
            last = (last + step) & 0xFFFF
            pts.append(last)
    return pts[:count], p


def read_deltas(d, p, count):
    out = []
    while len(out) < count:
        control = d[p]
        p += 1
        for _ in range((control & 0x3F) + 1):
            kind = control & 0xC0
            if kind == 0x80:
                out.append(0)
            elif kind == 0xC0:
                out.append(i32(d, p))
                p += 4
            elif kind == 0x40:
                out.append(i16(d, p))
                p += 2
            else:
                out.append(struct.unpack_from(">b", d, p)[0])
                p += 1
    return out[:count], p


def infer(original, ends, touched, raw):
    raw = list(raw)
    start = 0
    for end in ends:
        refs = [i for i in range(start, end + 1) if touched[i]]
        if len(refs) == 1:
            for i in range(start, end + 1):
                if not touched[i]:
                    raw[i] = raw[refs[0]]
        elif refs:
            for k, a in enumerate(refs):
                b = refs[(k + 1) % len(refs)]
                i = start if a == end else a + 1
                while i != b:
                    raw[i] = tuple(infer_axis(original[i][j], original[a][j], original[b][j], raw[a][j], raw[b][j])
                                   for j in (0, 1))
                    i = start if i == end else i + 1
        start = end + 1
    return raw


def infer_axis(v, a, b, da, db):
    if a == b:
        return da if da == db else 0.0
    lo, hi, dlo, dhi = (a, b, da, db) if a < b else (b, a, db, da)
    if v <= lo:
        return dlo
    if v >= hi:
        return dhi
    return dlo + (v - lo) * (dhi - dlo) / (hi - lo)


def main():
    path, weight, chars = sys.argv[1], float(sys.argv[2]), sys.argv[3]
    font = Font(open(path, "rb").read())
    coords = font.normalized({"wght": weight})
    print("coords=" + ",".join(str(c) for c in coords))
    for c in chars:
        g = font.cmap(ord(c))
        pts = font.points(g, coords)
        xs = [p[0] for p in pts] or [0.0]
        ys = [p[1] for p in pts] or [0.0]
        print("U+%04X glyph=%d advance=%r bounds=%r,%r,%r,%r" % (
            ord(c), g, font.advance(g, coords), min(xs), min(ys), max(xs), max(ys)))


if __name__ == "__main__":
    main()
