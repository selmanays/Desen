//! PNG raster reconstruction: all PNG 1.2 color types/depths, tRNS and Adam7.
use super::{Allocation, DecodeError, Memory, Pixels};

fn word(bytes: &[u8]) -> Result<u32, DecodeError> {
    Ok(u32::from_be_bytes(
        bytes.get(..4).ok_or(DecodeError::Malformed)?.try_into().map_err(|_| DecodeError::Malformed)?,
    ))
}
fn crc(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320u32 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}
#[derive(Clone, Copy)]
struct Header {
    width: usize,
    height: usize,
    depth: usize,
    color: u8,
    channels: usize,
    interlace: bool,
}
impl Header {
    fn parse(data: &[u8]) -> Result<Self, DecodeError> {
        if data.len() != 13 || data[10] != 0 || data[11] != 0 || data[12] > 1 {
            return Err(DecodeError::Malformed);
        }
        let width = word(data)? as usize;
        let height = word(&data[4..])? as usize;
        if width == 0 || height == 0 {
            return Err(DecodeError::Malformed);
        }
        if width > 16384 || height > 16384 || width.checked_mul(height).is_none_or(|n| n > 67108864) {
            return Err(DecodeError::Limit);
        }
        let (depth, color) = (usize::from(data[8]), data[9]);
        let channels = match (color, depth) {
            (0, 1 | 2 | 4 | 8 | 16) => 1,
            (2, 8 | 16) => 3,
            (3, 1 | 2 | 4 | 8) => 1,
            (4, 8 | 16) => 2,
            (6, 8 | 16) => 4,
            _ => return Err(DecodeError::Malformed),
        };
        Ok(Self { width, height, depth, color, channels, interlace: data[12] == 1 })
    }
    fn passes(self) -> &'static [(usize, usize, usize, usize)] {
        if self.interlace {
            &[
                (0, 0, 8, 8),
                (4, 0, 8, 8),
                (0, 4, 4, 8),
                (2, 0, 4, 4),
                (0, 2, 2, 4),
                (1, 0, 2, 2),
                (0, 1, 1, 2),
            ]
        } else {
            &[(0, 0, 1, 1)]
        }
    }
    fn dimensions(self, p: (usize, usize, usize, usize)) -> (usize, usize) {
        (self.width.saturating_sub(p.0).div_ceil(p.2), self.height.saturating_sub(p.1).div_ceil(p.3))
    }
}
struct Read {
    width: u32,
    height: u32,
    output: Option<(Vec<u8>, Allocation)>,
}
pub(super) fn decode(bytes: &[u8], key: [u8; 32], memory: &Memory) -> Result<Pixels, DecodeError> {
    let read = read(bytes, memory, true)?;
    let (pixels, allocation) = read.output.ok_or(DecodeError::Malformed)?;
    Ok(Pixels { key, width: read.width, height: read.height, pixels, _allocation: allocation })
}
pub(super) fn inspect(bytes: &[u8], memory: &Memory) -> Result<(u32, u32), DecodeError> {
    let read = read(bytes, memory, false)?;
    Ok((read.width, read.height))
}
fn read(bytes: &[u8], memory: &Memory, output: bool) -> Result<Read, DecodeError> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(DecodeError::Unsupported);
    }
    let (mut at, mut header, mut palette, mut alpha, mut idat) =
        (8usize, None, Vec::new(), Vec::new(), Vec::new());
    let mut metadata_allocation = memory.own(0);
    let (mut seen_data, mut closed_data, mut seen_palette, mut seen_alpha, mut ended) =
        (false, false, false, false, false);
    while at < bytes.len() {
        let length = word(bytes.get(at..).ok_or(DecodeError::Malformed)?)? as usize;
        if length > 0x7fffffff {
            return Err(DecodeError::Malformed);
        }
        let end = at.checked_add(12).and_then(|n| n.checked_add(length)).ok_or(DecodeError::Malformed)?;
        let chunk = bytes.get(at + 4..end).ok_or(DecodeError::Malformed)?;
        let kind = chunk.get(..4).ok_or(DecodeError::Malformed)?;
        // PNG1.2 §3.3: do not reject a lowercase reserved bit. An
        // unrecognized type still follows ordinary critical/ancillary rules.
        if !kind.iter().all(u8::is_ascii_alphabetic) {
            return Err(DecodeError::Malformed);
        }
        let data = &chunk[4..4 + length];
        if crc(&chunk[..4 + length]) != word(&chunk[4 + length..])? {
            return Err(DecodeError::Malformed);
        }
        if header.is_none() && kind != b"IHDR" {
            return Err(DecodeError::Malformed);
        }
        if seen_data && kind != b"IDAT" {
            closed_data = true;
        }
        match kind {
            b"IHDR" => {
                if header.is_some() {
                    return Err(DecodeError::Malformed);
                }
                header = Some(Header::parse(data)?);
            }
            b"PLTE" => {
                let h = header.ok_or(DecodeError::Malformed)?;
                if seen_palette
                    || seen_alpha
                    || seen_data
                    || matches!(h.color, 0 | 4)
                    || data.is_empty()
                    || data.len() % 3 != 0
                    || data.len() > 768
                    || (h.color == 3 && data.len() / 3 > 1usize << h.depth)
                {
                    return Err(DecodeError::Malformed);
                }
                palette.extend_from_slice(data);
                seen_palette = true;
            }
            b"tRNS" => {
                let h = header.ok_or(DecodeError::Malformed)?;
                if seen_alpha
                    || seen_data
                    || !match h.color {
                        0 => data.len() == 2,
                        2 => data.len() == 6,
                        3 => seen_palette && !data.is_empty() && data.len() <= palette.len() / 3,
                        _ => false,
                    }
                {
                    return Err(DecodeError::Malformed);
                }
                // tRNS carries original-depth samples, including for sub-byte
                // grayscale. Out-of-range samples are malformed PNG data.
                if matches!(h.color, 0 | 2)
                    && data.chunks_exact(2).any(|sample| {
                        u32::from(u16::from_be_bytes([sample[0], sample[1]])) > (1u32 << h.depth) - 1
                    })
                {
                    return Err(DecodeError::Malformed);
                }
                alpha.extend_from_slice(data);
                seen_alpha = true;
            }
            b"IDAT" => {
                if closed_data {
                    return Err(DecodeError::Malformed);
                }
                seen_data = true;
                idat.try_reserve(1).map_err(|_| DecodeError::Limit)?;
                idat.push(data);
            }
            b"IEND" => {
                if !seen_data || !data.is_empty() || end != bytes.len() {
                    return Err(DecodeError::Malformed);
                }
                ended = true;
                break;
            }
            _ => {
                if kind[0].is_ascii_uppercase() {
                    return Err(DecodeError::Unsupported);
                }
            }
        }
        metadata_allocation
            .resize(palette.capacity() + alpha.capacity() + idat.capacity() * std::mem::size_of::<&[u8]>());
        at = end;
    }
    let h = header.ok_or(DecodeError::Malformed)?;
    if !ended || (h.color == 3 && palette.is_empty()) {
        return Err(DecodeError::Malformed);
    }
    let mut expected = 0usize;
    for &pass in h.passes() {
        let (w, height) = h.dimensions(pass);
        if w > 0 && height > 0 {
            expected = expected
                .checked_add(
                    (w * h.channels * h.depth)
                        .div_ceil(8)
                        .checked_add(1)
                        .and_then(|n| n.checked_mul(height))
                        .ok_or(DecodeError::Limit)?,
                )
                .ok_or(DecodeError::Limit)?;
        }
    }
    let mut rows = Rows::new(h, &palette, &alpha, memory, output)?;
    super::inflate::decode(&idat, expected, memory, |byte| rows.push(byte))?;
    if rows.pass != h.passes().len() || rows.input != 0 {
        return Err(DecodeError::Malformed);
    }
    Ok(Read {
        width: h.width as u32,
        height: h.height as u32,
        output: rows.pixels.zip(rows.output_allocation),
    })
}

/// Owns the sole RGBA output and two reusable scanlines. Adam7 scatters
/// each reconstructed row directly into the same output allocation.
struct Rows<'a> {
    h: Header,
    palette: &'a [u8],
    alpha: &'a [u8],
    pixels: Option<Vec<u8>>,
    output_allocation: Option<Allocation>,
    _scanline_allocation: Allocation,
    previous: Vec<u8>,
    row: Vec<u8>,
    pass: usize,
    y: usize,
    width: usize,
    height: usize,
    stride: usize,
    input: usize,
    filter: u8,
}
impl<'a> Rows<'a> {
    fn new(
        h: Header,
        palette: &'a [u8],
        alpha: &'a [u8],
        memory: &Memory,
        output: bool,
    ) -> Result<Self, DecodeError> {
        let length =
            h.width.checked_mul(h.height).and_then(|n| n.checked_mul(4)).ok_or(DecodeError::Limit)?;
        let pixels = if output {
            let mut pixels = Vec::new();
            pixels.try_reserve_exact(length).map_err(|_| DecodeError::Limit)?;
            pixels.resize(length, 0);
            Some(pixels)
        } else {
            None
        };
        let stride = (h.width * h.channels * h.depth).div_ceil(8);
        let mut previous = Vec::new();
        previous.try_reserve_exact(stride).map_err(|_| DecodeError::Limit)?;
        previous.resize(stride, 0);
        let mut row = Vec::new();
        row.try_reserve_exact(stride).map_err(|_| DecodeError::Limit)?;
        row.resize(stride, 0);
        let output_allocation = pixels.as_ref().map(|pixels| memory.own(pixels.capacity()));
        let scanline_allocation = memory.own(previous.capacity() + row.capacity());
        let mut rows = Self {
            h,
            palette,
            alpha,
            pixels,
            output_allocation,
            _scanline_allocation: scanline_allocation,
            previous,
            row,
            pass: 0,
            y: 0,
            width: 0,
            height: 0,
            stride: 0,
            input: 0,
            filter: 0,
        };
        rows.next_pass();
        Ok(rows)
    }
    fn next_pass(&mut self) {
        while let Some(&pass) = self.h.passes().get(self.pass) {
            let (w, height) = self.h.dimensions(pass);
            if w != 0 && height != 0 {
                self.width = w;
                self.height = height;
                self.stride = (w * self.h.channels * self.h.depth).div_ceil(8);
                self.previous.fill(0);
                self.y = 0;
                return;
            }
            self.pass += 1;
        }
    }
    fn push(&mut self, byte: u8) -> Result<(), DecodeError> {
        if self.pass >= self.h.passes().len() {
            return Err(DecodeError::Malformed);
        }
        if self.input == 0 {
            if byte > 4 {
                return Err(DecodeError::Malformed);
            }
            self.filter = byte;
            self.input = 1;
            return Ok(());
        }
        let i = self.input - 1;
        let bpp = (self.h.channels * self.h.depth).div_ceil(8);
        let a = if i >= bpp { self.row[i - bpp] } else { 0 };
        let b = self.previous[i];
        let c = if i >= bpp { self.previous[i - bpp] } else { 0 };
        let predict = match self.filter {
            0 => 0,
            1 => a,
            2 => b,
            3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
            4 => paeth(a, b, c),
            _ => return Err(DecodeError::Malformed),
        };
        self.row[i] = byte.wrapping_add(predict);
        self.input += 1;
        if self.input == self.stride + 1 {
            self.scatter()?;
            std::mem::swap(&mut self.row, &mut self.previous);
            self.input = 0;
            self.y += 1;
            if self.y == self.height {
                self.pass += 1;
                self.next_pass();
            }
        }
        Ok(())
    }
    fn scatter(&mut self) -> Result<(), DecodeError> {
        let h = self.h;
        let pass = h.passes()[self.pass];
        if self.pixels.is_none() && h.color != 3 {
            return Ok(());
        }
        for x in 0..self.width {
            let mut samples = [0u16; 4];
            for (c, sample) in samples.iter_mut().enumerate().take(h.channels) {
                *sample = sample_at(&self.row, x * h.channels + c, h.depth)?;
            }
            let max = (1u32 << h.depth) - 1;
            let scale = |s: u16| ((u32::from(s) * 255 + max / 2) / max) as u8;
            let transparent =
                |index: usize| u16::from_be_bytes([self.alpha[index * 2], self.alpha[index * 2 + 1]]);
            let rgba = match h.color {
                0 => {
                    let g = scale(samples[0]);
                    [g, g, g, if self.alpha.len() == 2 && samples[0] == transparent(0) { 0 } else { 255 }]
                }
                2 => [
                    scale(samples[0]),
                    scale(samples[1]),
                    scale(samples[2]),
                    if self.alpha.len() == 6 && (0..3).all(|c| samples[c] == transparent(c)) {
                        0
                    } else {
                        255
                    },
                ],
                3 => {
                    let index = usize::from(samples[0]);
                    let rgb = self.palette.get(index * 3..index * 3 + 3).ok_or(DecodeError::Malformed)?;
                    [rgb[0], rgb[1], rgb[2], self.alpha.get(index).copied().unwrap_or(255)]
                }
                4 => {
                    let g = scale(samples[0]);
                    [g, g, g, scale(samples[1])]
                }
                6 => [scale(samples[0]), scale(samples[1]), scale(samples[2]), scale(samples[3])],
                _ => return Err(DecodeError::Malformed),
            };
            let dest = ((pass.1 + self.y * pass.3) * h.width + pass.0 + x * pass.2) * 4;
            if let Some(pixels) = &mut self.pixels {
                for c in 0..3 {
                    pixels[dest + c] = ((u16::from(rgba[c]) * u16::from(rgba[3]) + 127) / 255) as u8;
                }
                pixels[dest + 3] = rgba[3];
            }
        }
        Ok(())
    }
}
fn sample_at(row: &[u8], index: usize, depth: usize) -> Result<u16, DecodeError> {
    if depth == 16 {
        let at = index * 2;
        return Ok(u16::from_be_bytes([
            *row.get(at).ok_or(DecodeError::Malformed)?,
            *row.get(at + 1).ok_or(DecodeError::Malformed)?,
        ]));
    }
    if depth == 8 {
        return row.get(index).copied().map(u16::from).ok_or(DecodeError::Malformed);
    }
    let bit = index * depth;
    let byte = *row.get(bit / 8).ok_or(DecodeError::Malformed)?;
    Ok(u16::from((byte >> (8 - depth - bit % 8)) & ((1u8 << depth) - 1)))
}
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (i32::from(a), i32::from(b), i32::from(c));
    let p = a + b - c;
    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}
