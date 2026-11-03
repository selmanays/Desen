//! Encoded Layer III source admission. The platform remains the decoder.
//! Only complete contiguous frames reach it; out-of-band ID3 is not served.
use super::{Error, MAX_METADATA, Result};
use std::io;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Window {
    pub start: u64,
    pub end: u64,
}
struct Probe<F> {
    source: F,
    size: u64,
    bytes: usize,
}
impl<F: FnMut(u64, &mut [u8]) -> io::Result<usize>> Probe<F> {
    fn fixed<const N: usize>(&mut self, at: u64) -> Result<[u8; N]> {
        if at.checked_add(N as u64).is_none_or(|end| end > self.size) {
            return Err(Error("truncated MPEG structural bytes"));
        }
        self.bytes = self.bytes.checked_add(N).ok_or(Error("MPEG metadata budget"))?;
        if self.bytes > MAX_METADATA {
            return Err(Error("MPEG metadata budget"));
        }
        let mut out = [0; N];
        let mut done = 0;
        while done < N {
            let count = (self.source)(at + done as u64, &mut out[done..])
                .map_err(|_| Error("MPEG source changed or unavailable"))?;
            if count == 0 || count > N - done {
                return Err(Error("short MPEG structural bytes"));
            }
            done += count;
        }
        Ok(out)
    }
    fn tag(&mut self, at: u64) -> Result<(u64, [u8; 10])> {
        let header = self.fixed::<10>(at)?;
        if &header[..3] != b"ID3"
            || !matches!(header[3], 2..=4)
            || header[4] == 255
            || header[6..].iter().any(|b| b & 128 != 0)
        {
            return Err(Error("invalid ID3 header"));
        }
        let reserved = match header[3] {
            2 => 0x3f,
            3 => 0x1f,
            _ => 0x0f,
        };
        if header[5] & reserved != 0 {
            return Err(Error("reserved ID3 flags"));
        }
        let size = header[6..].iter().fold(0u64, |n, b| (n << 7) | u64::from(*b));
        let footer = header[3] == 4 && header[5] & 0x10 != 0;
        let end = at
            .checked_add(10 + size + if footer { 10 } else { 0 })
            .filter(|end| *end <= self.size)
            .ok_or(Error("ID3 exceeds actual source"))?;
        if footer {
            let mut expected = header;
            expected[..3].copy_from_slice(b"3DI");
            if self.fixed::<10>(end - 10)? != expected {
                return Err(Error("ID3 footer mismatch"));
            }
        }
        Ok((end, header))
    }
}

#[derive(Debug, Clone, Copy)]
struct Header {
    version: u8,
    rate: u32,
    length: u64,
    crc: u64,
    side: u64,
}
fn header(bytes: [u8; 4]) -> Result<Header> {
    let version = bytes[1] >> 3 & 3;
    if bytes[0] != 255
        || bytes[1] & 0xe0 != 0xe0
        || version == 1
        || bytes[1] >> 1 & 3 != 1
        || bytes[3] & 3 == 2
    {
        return Err(Error("invalid or unsupported Layer III frame header"));
    }
    let bitrate = usize::from(bytes[2] >> 4);
    let sample = usize::from(bytes[2] >> 2 & 3);
    if bitrate == 0 || bitrate == 15 || sample == 3 {
        return Err(Error("unsupported free-format or reserved MPEG rate"));
    }
    let high = [0u32, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    let low = [0u32, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let rate = [44_100u32, 48_000, 32_000][sample]
        / match version {
            3 => 1,
            2 => 2,
            _ => 4,
        };
    let kbps = if version == 3 { high[bitrate] } else { low[bitrate] };
    let length = (if version == 3 { 144_000u64 } else { 72_000u64 }) * u64::from(kbps) / u64::from(rate)
        + u64::from(bytes[2] >> 1 & 1);
    let crc = if bytes[1] & 1 == 0 { 2 } else { 0 };
    let mono = bytes[3] >> 6 == 3;
    let side = match (version == 3, mono) {
        (true, true) | (false, false) => 17,
        (true, false) => 32,
        _ => 9,
    };
    if length < 4 + crc + side {
        return Err(Error("MPEG frame cannot hold its side information"));
    }
    Ok(Header { version, rate, length, crc, side })
}

fn envelope<F: FnMut(u64, &mut [u8]) -> io::Result<usize>>(r: &mut Probe<F>) -> Result<Window> {
    let mut start = 0;
    let mut end = r.size;
    for n in 0..=64 {
        if end - start < 4 {
            return Err(Error("missing MPEG frames"));
        }
        if r.fixed::<3>(start)? != *b"ID3" {
            break;
        }
        if n == 64 {
            return Err(Error("ID3 tag count"));
        }
        start = r.tag(start)?.0;
    }
    // ID3v1 has no references interpreted by this owner and is never decoded.
    if end >= 128 && r.fixed::<3>(end - 128)? == *b"TAG" {
        end -= 128;
    }
    for n in 0..=64 {
        if end.saturating_sub(start) < 10 || r.fixed::<3>(end - 10)? != *b"3DI" {
            break;
        }
        if n == 64 {
            return Err(Error("ID3 tag count"));
        }
        let footer = r.fixed::<10>(end - 10)?;
        if footer[3] != 4
            || footer[4] == 255
            || footer[5] & 0x10 == 0
            || footer[6..].iter().any(|b| b & 128 != 0)
        {
            return Err(Error("invalid appended ID3 footer"));
        }
        let size = footer[6..].iter().fold(0u64, |n, b| (n << 7) | u64::from(*b));
        let at = end
            .checked_sub(size + 20)
            .filter(|at| *at >= start)
            .ok_or(Error("appended ID3 exceeds actual source"))?;
        let (actual_end, head) = r.tag(at)?;
        let mut expected = head;
        expected[..3].copy_from_slice(b"3DI");
        if actual_end != end || expected != footer {
            return Err(Error("appended ID3 mismatch"));
        }
        end = at;
    }
    if start >= end {
        return Err(Error("missing MPEG frames"));
    }
    Ok(Window { start, end })
}

fn scan(window: Window, mut next: impl FnMut(u64) -> Result<([u8; 4], [u8; 2])>) -> Result<()> {
    let Window { start, end } = window;
    let mut at = start;
    let mut stream = None;
    let mut reservoir = 0u64;
    while at < end {
        let (bytes, side) = next(at)?;
        let h = header(bytes)?;
        if stream.is_some_and(|previous| previous != (h.version, h.rate)) {
            return Err(Error("unsupported concatenated MPEG stream parameters"));
        }
        stream = Some((h.version, h.rate));
        let next =
            at.checked_add(h.length).filter(|next| *next <= end).ok_or(Error("truncated MPEG frame"))?;
        let back = if h.version == 3 {
            u64::from(side[0]) * 2 + u64::from(side[1] >> 7)
        } else {
            u64::from(side[0])
        };
        if back > reservoir {
            return Err(Error("MPEG reservoir references absent source bytes"));
        }
        reservoir = (reservoir + h.length - 4 - h.crc - h.side).min(if h.version == 3 { 511 } else { 255 });
        at = next;
    }
    Ok(())
}

/// Native reads still use the existing total structural-byte budget. Frame
/// count is not a container-box count; no separate media duration cap exists.
pub(super) fn inspect(size: u64, source: impl FnMut(u64, &mut [u8]) -> io::Result<usize>) -> Result<Window> {
    let mut r = Probe { source, size, bytes: 0 };
    let window = envelope(&mut r)?;
    scan(window, |at| {
        let bytes = r.fixed::<4>(at)?;
        let h = header(bytes)?;
        let side = r.fixed::<2>(at + 4 + h.crc)?;
        Ok((bytes, side))
    })?;
    Ok(window)
}

/// DSM2 carries six structural bytes per frame, not encoded samples or one
/// positioned span per frame. The same scanner derives every physical offset.
pub(super) fn inspect_packed(
    size: u64,
    source: impl FnMut(u64, &mut [u8]) -> io::Result<usize>,
    records: &[u8],
) -> Result<Window> {
    if records.is_empty() || !records.len().is_multiple_of(6) || records.len() > MAX_METADATA {
        return Err(Error("invalid packed MPEG structural section"));
    }
    let mut r = Probe { source, size, bytes: 0 };
    let window = envelope(&mut r)?;
    if r.fixed::<4>(window.start)?.as_slice() != &records[..4] {
        return Err(Error("packed MPEG first header differs from actual source window"));
    }
    // Match the native scanner's actual structural-read budget. The first
    // header witness above is already present in the packed frame section.
    if records.len().checked_add(r.bytes.saturating_sub(4)).is_none_or(|n| n > MAX_METADATA) {
        return Err(Error("MPEG metadata budget"));
    }
    let mut cursor = 0usize;
    scan(window, |_| {
        let end = cursor.checked_add(6).ok_or(Error("packed MPEG cursor overflow"))?;
        let record = records.get(cursor..end).ok_or(Error("missing packed MPEG frame"))?;
        cursor = end;
        Ok(([record[0], record[1], record[2], record[3]], [record[4], record[5]]))
    })?;
    if cursor != records.len() {
        return Err(Error("trailing packed MPEG frame records"));
    }
    Ok(window)
}
