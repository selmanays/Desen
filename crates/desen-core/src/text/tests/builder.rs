//! Builds small TrueType fonts for tests.

pub struct TestFont {
    pub units_per_em: u16,
    /// (character, glyph) pairs for `cmap`, ascending by character.
    pub cmap: Vec<(char, u16)>,
    pub advances: Vec<u16>,
    /// Raw `glyf` data of each glyph.
    pub glyphs: Vec<Vec<u8>>,
    /// Format 0 kerning pairs (left, right, value), ascending.
    pub kern: Vec<(u16, u16, i16)>,
}

fn be16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn be32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

/// A simple glyph from contours of (x, y, on-curve) points.
pub fn simple_glyph(contours: &[&[(i16, i16, bool)]]) -> Vec<u8> {
    let points: Vec<(i16, i16, bool)> = contours.iter().flat_map(|c| c.iter().copied()).collect();
    let x_min = points.iter().map(|p| p.0).min().unwrap_or(0);
    let y_min = points.iter().map(|p| p.1).min().unwrap_or(0);
    let x_max = points.iter().map(|p| p.0).max().unwrap_or(0);
    let y_max = points.iter().map(|p| p.1).max().unwrap_or(0);
    let mut out = Vec::new();
    be16(&mut out, contours.len() as u16);
    for v in [x_min, y_min, x_max, y_max] {
        be16(&mut out, v as u16);
    }
    let mut end = 0usize;
    for contour in contours {
        end += contour.len();
        be16(&mut out, (end - 1) as u16);
    }
    be16(&mut out, 0);
    for p in &points {
        out.push(u8::from(p.2));
    }
    let mut last = 0i16;
    for p in &points {
        be16(&mut out, (p.0 - last) as u16);
        last = p.0;
    }
    last = 0;
    for p in &points {
        be16(&mut out, (p.1 - last) as u16);
        last = p.1;
    }
    out
}

pub enum Transform {
    None,
    Scale(f64),
    Matrix([f64; 4]),
}

pub enum Placement {
    Offset(i16, i16),
    /// Parent point, child point.
    Match(u16, u16),
}

/// A composite glyph of (glyph, placement, transform) components.
pub fn composite_glyph(components: &[(u16, Placement, Transform)], bounds: [i16; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    be16(&mut out, 0xFFFF);
    for v in bounds {
        be16(&mut out, v as u16);
    }
    for (index, (glyph, placement, transform)) in components.iter().enumerate() {
        let mut flags: u16 = 0x0001;
        if index + 1 < components.len() {
            flags |= 0x0020;
        }
        if let Placement::Offset(..) = placement {
            flags |= 0x0002;
        }
        match transform {
            Transform::None => {}
            Transform::Scale(_) => flags |= 0x0008,
            Transform::Matrix(_) => flags |= 0x0080,
        }
        be16(&mut out, flags);
        be16(&mut out, *glyph);
        match placement {
            Placement::Offset(x, y) => {
                be16(&mut out, *x as u16);
                be16(&mut out, *y as u16);
            }
            Placement::Match(parent, child) => {
                be16(&mut out, *parent);
                be16(&mut out, *child);
            }
        }
        let f2dot14 = |v: f64| ((v * 16384.0).round() as i16) as u16;
        match transform {
            Transform::None => {}
            Transform::Scale(s) => be16(&mut out, f2dot14(*s)),
            Transform::Matrix(m) => m.iter().for_each(|v| be16(&mut out, f2dot14(*v))),
        }
    }
    out
}

impl TestFont {
    pub fn build(&self) -> Vec<u8> {
        let glyph_count = self.glyphs.len() as u16;
        let mut tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();

        let mut head = Vec::new();
        be32(&mut head, 0x0001_0000);
        be32(&mut head, 0x0001_0000);
        be32(&mut head, 0);
        be32(&mut head, 0x5F0F_3CF5);
        be16(&mut head, 0);
        be16(&mut head, self.units_per_em);
        head.extend_from_slice(&[0; 16]);
        for v in [0i16, -200, 1000, 800] {
            be16(&mut head, v as u16);
        }
        be16(&mut head, 0);
        be16(&mut head, 8);
        be16(&mut head, 2);
        be16(&mut head, 1); // long loca
        be16(&mut head, 0);
        tables.push((*b"head", head));

        let mut hhea = Vec::new();
        be32(&mut hhea, 0x0001_0000);
        for v in [800i16, -200, 100] {
            be16(&mut hhea, v as u16);
        }
        hhea.extend_from_slice(&[0; 24]);
        be16(&mut hhea, glyph_count);
        tables.push((*b"hhea", hhea));

        let mut maxp = Vec::new();
        be32(&mut maxp, 0x0000_5000);
        be16(&mut maxp, glyph_count);
        tables.push((*b"maxp", maxp));

        let mut os2 = vec![0u8; 96];
        os2[1] = 4;
        os2[4..6].copy_from_slice(&400u16.to_be_bytes());
        os2[26..28].copy_from_slice(&50u16.to_be_bytes());
        os2[28..30].copy_from_slice(&250u16.to_be_bytes());
        os2[68..70].copy_from_slice(&800u16.to_be_bytes());
        os2[70..72].copy_from_slice(&(-200i16 as u16).to_be_bytes());
        os2[86..88].copy_from_slice(&500u16.to_be_bytes());
        os2[88..90].copy_from_slice(&700u16.to_be_bytes());
        tables.push((*b"OS/2", os2));

        let mut post = Vec::new();
        be32(&mut post, 0x0003_0000);
        be32(&mut post, 0);
        be16(&mut post, (-100i16) as u16);
        be16(&mut post, 50);
        post.extend_from_slice(&[0; 20]);
        tables.push((*b"post", post));

        // cmap: one format 4 segment per character, then the 0xFFFF segment.
        let mut segments: Vec<(u16, u16, u16)> =
            self.cmap.iter().map(|&(c, g)| (c as u16, c as u16, g.wrapping_sub(c as u16))).collect();
        segments.push((0xFFFF, 0xFFFF, 1));
        let seg_count = segments.len() as u16;
        let mut sub = Vec::new();
        be16(&mut sub, 4);
        be16(&mut sub, 16 + seg_count * 8);
        be16(&mut sub, 0);
        be16(&mut sub, seg_count * 2);
        sub.extend_from_slice(&[0; 6]);
        segments.iter().for_each(|s| be16(&mut sub, s.1));
        be16(&mut sub, 0);
        segments.iter().for_each(|s| be16(&mut sub, s.0));
        segments.iter().for_each(|s| be16(&mut sub, s.2));
        segments.iter().for_each(|_| be16(&mut sub, 0));
        let mut cmap = Vec::new();
        be16(&mut cmap, 0);
        be16(&mut cmap, 1);
        be16(&mut cmap, 3);
        be16(&mut cmap, 1);
        be32(&mut cmap, 12);
        cmap.extend_from_slice(&sub);
        tables.push((*b"cmap", cmap));

        let mut hmtx = Vec::new();
        for &advance in &self.advances {
            be16(&mut hmtx, advance);
            be16(&mut hmtx, 0);
        }
        tables.push((*b"hmtx", hmtx));

        let mut loca = Vec::new();
        let mut glyf = Vec::new();
        for glyph in &self.glyphs {
            be32(&mut loca, glyf.len() as u32);
            glyf.extend_from_slice(glyph);
            while glyf.len() % 4 != 0 {
                glyf.push(0);
            }
        }
        be32(&mut loca, glyf.len() as u32);
        tables.push((*b"loca", loca));
        tables.push((*b"glyf", glyf));

        if !self.kern.is_empty() {
            let mut kern = Vec::new();
            be16(&mut kern, 0);
            be16(&mut kern, 1);
            be16(&mut kern, 0);
            be16(&mut kern, (14 + self.kern.len() * 6) as u16);
            be16(&mut kern, 0x0001);
            be16(&mut kern, self.kern.len() as u16);
            kern.extend_from_slice(&[0; 6]);
            for &(left, right, value) in &self.kern {
                be16(&mut kern, left);
                be16(&mut kern, right);
                be16(&mut kern, value as u16);
            }
            tables.push((*b"kern", kern));
        }

        tables.sort_by(|a, b| a.0.cmp(&b.0));
        let mut out = Vec::new();
        be32(&mut out, 0x0001_0000);
        be16(&mut out, tables.len() as u16);
        out.extend_from_slice(&[0; 6]);
        let mut offset = 12 + tables.len() * 16;
        let mut body = Vec::new();
        for (tag, data) in &tables {
            out.extend_from_slice(tag);
            be32(&mut out, 0);
            be32(&mut out, offset as u32);
            be32(&mut out, data.len() as u32);
            body.extend_from_slice(data);
            while body.len() % 4 != 0 {
                body.push(0);
            }
            offset = 12 + tables.len() * 16 + body.len();
        }
        out.extend_from_slice(&body);
        out
    }
}
