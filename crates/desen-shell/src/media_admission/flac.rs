//! Native FLAC metadata admission. Encoded audio remains platform-owned.
use super::{Admission, Error, Format, MAX_BOXES, MAX_METADATA, Reader, Result};
use std::io;

struct Info {
    bytes: [u8; 34],
    max_block: u32,
    rate: u32,
    channels: u32,
    bits: u32,
    samples: u64,
}
fn stream_info(bytes: [u8; 34]) -> Result<Info> {
    let min = u16::from_be_bytes([bytes[0], bytes[1]]);
    let max = u16::from_be_bytes([bytes[2], bytes[3]]);
    let lo = u32::from_be_bytes([0, bytes[4], bytes[5], bytes[6]]);
    let hi = u32::from_be_bytes([0, bytes[7], bytes[8], bytes[9]]);
    let config = u64::from_be_bytes(bytes[10..18].try_into().map_err(|_| Error("FLAC stream config"))?);
    let rate = (config >> 44) as u32;
    let channels = ((config >> 41) & 7) as u32 + 1;
    let bits = ((config >> 36) & 31) as u32 + 1;
    let samples = config & 0x0f_ffff_ffff;
    if min < 16
        || max < 16
        || min > max
        || lo != 0 && hi != 0 && lo > hi
        || rate == 0
        || !(4..=32).contains(&bits)
    {
        return Err(Error("invalid FLAC STREAMINFO audio fields"));
    }
    Ok(Info { bytes, max_block: u32::from(max), rate, channels, bits, samples })
}
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(n).ok_or(Error("FLAC metadata extent overflow"))?;
        let out = self.bytes.get(self.at..end).ok_or(Error("short FLAC metadata field"))?;
        self.at = end;
        Ok(out)
    }
    fn be32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().map_err(|_| Error("FLAC u32"))?))
    }
    fn le32(&mut self) -> Result<usize> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().map_err(|_| Error("FLAC u32"))?) as usize)
    }
    fn end(&self) -> Result<()> {
        if self.at == self.bytes.len() { Ok(()) } else { Err(Error("trailing FLAC metadata fields")) }
    }
}
fn comments(bytes: &[u8], info: &Info) -> Result<Option<u32>> {
    let mut c = Cursor { bytes, at: 0 };
    let n = c.le32()?;
    std::str::from_utf8(c.take(n)?).map_err(|_| Error("FLAC vendor UTF-8"))?;
    let count = c.le32()?;
    if count > bytes.len().saturating_sub(c.at) / 4 {
        return Err(Error("FLAC comment count exceeds block"));
    }
    let mut mask = None;
    for _ in 0..count {
        let n = c.le32()?;
        let field = std::str::from_utf8(c.take(n)?).map_err(|_| Error("FLAC comment UTF-8"))?;
        let (name, value) = field.split_once('=').ok_or(Error("FLAC comment missing separator"))?;
        if name.is_empty() || !name.bytes().all(|b| (32..=126).contains(&b) && b != b'=') {
            return Err(Error("FLAC comment field name"));
        }
        if name.eq_ignore_ascii_case("WAVEFORMATEXTENSIBLE_CHANNEL_MASK") {
            let digits = value
                .strip_prefix("0x")
                .or_else(|| value.strip_prefix("0X"))
                .ok_or(Error("FLAC channel mask prefix"))?;
            if digits.is_empty() {
                return Err(Error("FLAC channel mask digits"));
            }
            let mut n = 0u32;
            for b in digits.bytes() {
                let digit = char::from(b).to_digit(16).ok_or(Error("FLAC channel mask digit"))?;
                n = n
                    .checked_mul(16)
                    .and_then(|n| n.checked_add(digit))
                    .ok_or(Error("FLAC channel mask overflow"))?;
            }
            if n & !0x3_ffff != 0 || n.count_ones() > info.channels || mask.is_some_and(|old| old != n) {
                return Err(Error("unsupported or conflicting FLAC channel mask"));
            }
            mask = Some(n);
        }
    }
    c.end()?;
    Ok(mask)
}
fn picture(bytes: &[u8], icons: &mut u8) -> Result<()> {
    let mut c = Cursor { bytes, at: 0 };
    let kind = c.be32()?;
    if kind > 20 {
        return Err(Error("reserved FLAC picture type"));
    }
    if matches!(kind, 1 | 2) {
        let bit = 1 << kind;
        if *icons & bit != 0 {
            return Err(Error("duplicate FLAC picture icon"));
        }
        *icons |= bit;
    }
    let n = c.be32()? as usize;
    let mime = c.take(n)?;
    if !mime.iter().all(|b| (32..=126).contains(b)) {
        return Err(Error("FLAC picture media type"));
    }
    let n = c.be32()? as usize;
    std::str::from_utf8(c.take(n)?).map_err(|_| Error("FLAC picture description UTF-8"))?;
    c.take(16)?;
    let n = c.be32()? as usize;
    c.take(n)?;
    c.end()
}
fn cuesheet(bytes: &[u8]) -> Result<()> {
    let mut c = Cursor { bytes, at: 0 };
    let catalog = c.take(128)?;
    let mut nul = false;
    for b in catalog {
        if *b == 0 {
            nul = true;
        } else if nul || !(32..=126).contains(b) {
            return Err(Error("FLAC cue catalog"));
        }
    }
    let lead = u64::from_be_bytes(c.take(8)?.try_into().map_err(|_| Error("FLAC cue lead"))?);
    let flags = c.take(1)?[0];
    let cd = flags & 128 != 0;
    if flags & 127 != 0 || c.take(258)?.iter().any(|b| *b != 0) || cd && lead < 88_200 {
        return Err(Error("FLAC cue reserved fields or CD lead-in"));
    }
    let count = usize::from(c.take(1)?[0]);
    if count == 0 || cd && count > 100 {
        return Err(Error("FLAC cue track count"));
    }
    let mut seen = [false; 256];
    let mut previous = 0;
    for i in 0..count {
        let track = c.take(36)?;
        let offset = u64::from_be_bytes(track[..8].try_into().map_err(|_| Error("FLAC cue offset"))?);
        let number = track[8];
        let indices = usize::from(track[35]);
        let isrc = &track[9..21];
        if !isrc.iter().all(|b| *b == 0) && !isrc.iter().all(u8::is_ascii_alphanumeric) {
            return Err(Error("FLAC cue ISRC"));
        }
        if number == 0
            || seen[usize::from(number)]
            || i != 0 && offset < previous
            || cd && offset % 588 != 0
            || track[21] & 63 != 0
            || track[22..35].iter().any(|b| *b != 0)
        {
            return Err(Error("invalid FLAC cue track"));
        }
        seen[usize::from(number)] = true;
        previous = offset;
        let last = i + 1 == count;
        if last && (number != if cd { 170 } else { 255 } || indices != 0)
            || !last && (indices == 0 || cd && number > 99)
        {
            return Err(Error("FLAC cue lead-out/index count"));
        }
        let mut last_index: Option<u8> = None;
        let mut last_offset = 0;
        for _ in 0..indices {
            let entry = c.take(12)?;
            let offset =
                u64::from_be_bytes(entry[..8].try_into().map_err(|_| Error("FLAC cue index offset"))?);
            let number = entry[8];
            if entry[9..].iter().any(|b| *b != 0)
                || cd && (number > 99 || offset % 588 != 0)
                || last_index.map_or(number > 1, |n| n.checked_add(1) != Some(number) || offset < last_offset)
            {
                return Err(Error("invalid FLAC cue index"));
            }
            last_index = Some(number);
            last_offset = offset;
        }
    }
    c.end()
}
fn crc8(bytes: &[u8]) -> u8 {
    let mut crc = 0u8;
    for byte in bytes {
        crc ^= *byte;
        for _ in 0..8 {
            crc = (crc << 1) ^ if crc & 128 != 0 { 7 } else { 0 };
        }
    }
    crc
}
fn first_header<F: FnMut(u64, &mut [u8]) -> io::Result<usize>>(
    r: &mut Reader<F>,
    at: u64,
    info: &Info,
) -> Result<()> {
    let mut bytes = Vec::new();
    let mut cursor = at;
    let mut next = || -> Result<u8> {
        let byte = r.fixed::<1>(cursor)?[0];
        cursor += 1;
        bytes.push(byte);
        Ok(byte)
    };
    let a = next()?;
    let b = next()?;
    let c = next()?;
    let d = next()?;
    if a != 255 || b & 254 != 248 || c >> 4 == 0 || c & 15 == 15 || d & 1 != 0 || d >> 4 > 10 {
        return Err(Error("invalid first FLAC audio header"));
    }
    let code = next()?;
    let count = code.leading_ones() as usize;
    let mut number = if count == 0 {
        u64::from(code)
    } else {
        if !(2..=7).contains(&count) {
            return Err(Error("invalid FLAC coded number"));
        }
        u64::from(code & (127 >> count))
    };
    if count != 0 {
        for _ in 1..count {
            let b = next()?;
            if b & 192 != 128 {
                return Err(Error("invalid FLAC coded number continuation"));
            }
            number = (number << 6) | u64::from(b & 63);
        }
        let minimum = [0u64, 0, 128, 2048, 65536, 2_097_152, 67_108_864, 2_147_483_648][count];
        if number < minimum {
            return Err(Error("overlong FLAC coded number"));
        }
    }
    if number != 0 {
        return Err(Error("first FLAC audio frame does not start at source sample zero"));
    }
    let block = match c >> 4 {
        1 => 192,
        v @ 2..=5 => 144u32 << v,
        6 => u32::from(next()?) + 1,
        7 => {
            let hi = next()?;
            u32::from(u16::from_be_bytes([hi, next()?])) + 1
        }
        v @ 8..=15 => 1u32 << v,
        _ => return Err(Error("FLAC block size")),
    };
    let rate = match c & 15 {
        0 => info.rate,
        1 => 88_200,
        2 => 176_400,
        3 => 192_000,
        4 => 8_000,
        5 => 16_000,
        6 => 22_050,
        7 => 24_000,
        8 => 32_000,
        9 => 44_100,
        10 => 48_000,
        11 => 96_000,
        12 => u32::from(next()?) * 1000,
        v @ 13..=14 => {
            let hi = next()?;
            u32::from(u16::from_be_bytes([hi, next()?])) * if v == 14 { 10 } else { 1 }
        }
        _ => return Err(Error("FLAC sample rate")),
    };
    let channels = if d >> 4 <= 7 { u32::from(d >> 4) + 1 } else { 2 };
    let bits = match d >> 1 & 7 {
        0 => info.bits,
        1 => 8,
        2 => 12,
        4 => 16,
        5 => 20,
        6 => 24,
        7 => 32,
        _ => return Err(Error("reserved FLAC bit depth")),
    };
    if block > info.max_block
        || block == 65_536
        || info.samples != 0 && u64::from(block) > info.samples
        || rate != info.rate
        || channels != info.channels
        || bits != info.bits
    {
        return Err(Error("first FLAC frame contradicts STREAMINFO"));
    }
    let expected = crc8(&bytes);
    let actual = r.fixed::<1>(cursor)?[0];
    if expected != actual || r.size.saturating_sub(cursor + 1) < 3 {
        return Err(Error("FLAC header CRC or missing audio subframe/footer"));
    }
    Ok(())
}

fn metadata_bytes<F: FnMut(u64, &mut [u8]) -> io::Result<usize>>(
    r: &mut Reader<F>,
    at: u64,
    len: u64,
) -> Result<Vec<u8>> {
    if len > MAX_METADATA.saturating_sub(r.bytes) as u64 {
        return Err(Error("media metadata budget"));
    }
    r.vector(at, len, MAX_METADATA)
}

pub(super) fn inspect<F: FnMut(u64, &mut [u8]) -> io::Result<usize>>(r: &mut Reader<F>) -> Result<Admission> {
    if r.fixed::<4>(0)? != *b"fLaC" {
        return Err(Error("not a native FLAC source"));
    }
    let mut at = 4u64;
    let mut info = None;
    let mut seen = 0u8;
    let mut icons = 0u8;
    let mut mask = None;
    let mut max_seek = 0u64;
    loop {
        r.boxes += 1;
        if r.boxes > MAX_BOXES {
            return Err(Error("media metadata block count"));
        }
        let h = r.fixed::<4>(at)?;
        at += 4;
        let kind = h[0] & 127;
        let len = u64::from(u32::from_be_bytes([0, h[1], h[2], h[3]]));
        let end = at
            .checked_add(len)
            .filter(|end| *end <= r.size)
            .ok_or(Error("FLAC metadata exceeds actual source"))?;
        if kind > 6 || info.is_none() && kind != 0 {
            return Err(Error("unsupported or misplaced FLAC metadata type"));
        }
        if matches!(kind, 0 | 3 | 4 | 5) && seen & (1 << kind) != 0 {
            return Err(Error("duplicate unique FLAC metadata block"));
        }
        seen |= 1 << kind;
        match kind {
            0 => {
                if len != 34 {
                    return Err(Error("FLAC STREAMINFO length"));
                }
                info = Some(stream_info(r.fixed::<34>(at)?)?);
            }
            1 => {
                let mut cursor = at;
                let mut bytes = [0; 4096];
                while cursor < end {
                    let count = (end - cursor).min(bytes.len() as u64) as usize;
                    r.read(cursor, &mut bytes[..count])?;
                    if bytes[..count].iter().any(|b| *b != 0) {
                        return Err(Error("FLAC padding is nonzero"));
                    }
                    cursor += count as u64;
                }
            }
            2 => {
                if len < 4 {
                    return Err(Error("short FLAC application identifier"));
                }
                r.fixed::<4>(at)?;
            }
            3 => {
                if len % 18 != 0 {
                    return Err(Error("FLAC seek table extent"));
                }
                let mut cursor = at;
                let mut previous = None;
                let mut placeholder = false;
                while cursor < end {
                    let point = r.fixed::<18>(cursor)?;
                    cursor += 18;
                    let sample =
                        u64::from_be_bytes(point[..8].try_into().map_err(|_| Error("FLAC seek sample"))?);
                    if sample == u64::MAX {
                        placeholder = true;
                        continue;
                    }
                    let offset =
                        u64::from_be_bytes(point[8..16].try_into().map_err(|_| Error("FLAC seek offset"))?);
                    let count = u16::from_be_bytes([point[16], point[17]]);
                    if placeholder
                        || previous.is_some_and(|old| old >= sample)
                        || count == 0
                        || info.as_ref().is_some_and(|i| {
                            u32::from(count) > i.max_block
                                || i.samples != 0
                                    && sample.checked_add(u64::from(count)).is_none_or(|end| end > i.samples)
                        })
                    {
                        return Err(Error("invalid FLAC seek point ordering"));
                    }
                    previous = Some(sample);
                    max_seek = max_seek.max(offset);
                }
            }
            4 => {
                mask = comments(
                    &metadata_bytes(r, at, len)?,
                    info.as_ref().ok_or(Error("missing FLAC STREAMINFO"))?,
                )?
            }
            5 => cuesheet(&metadata_bytes(r, at, len)?)?,
            6 => picture(&metadata_bytes(r, at, len)?, &mut icons)?,
            _ => return Err(Error("unsupported FLAC metadata")),
        }
        at = end;
        if h[0] & 128 != 0 {
            break;
        }
    }
    let info = info.ok_or(Error("missing FLAC STREAMINFO"))?;
    if at >= r.size || max_seek >= r.size - at {
        return Err(Error("FLAC audio/seek source extent"));
    }
    first_header(r, at, &info)?;
    let mut prefix = b"fLaC".to_vec();
    prefix.extend([if mask.is_some() { 0 } else { 128 }, 0, 0, 34]);
    prefix.extend(info.bytes);
    if let Some(mask) = mask {
        let field = format!("WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x{mask:x}");
        let mut comment = vec![0; 4];
        comment.extend(1u32.to_le_bytes());
        comment.extend((field.len() as u32).to_le_bytes());
        comment.extend(field.as_bytes());
        prefix.push(132);
        prefix.extend_from_slice(&(comment.len() as u32).to_be_bytes()[1..]);
        prefix.extend(comment);
    }
    Ok(Admission { format: Format::Flac, start: at, end: r.size, prefix })
}
