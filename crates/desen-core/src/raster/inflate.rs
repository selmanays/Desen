//! Streaming zlib/DEFLATE decoding (RFC 1950/1951), no I/O or dependencies.
use super::{Allocation, DecodeError, Memory};

struct Bytes<'a> {
    chunks: &'a [&'a [u8]],
    chunk: usize,
    offset: usize,
}
impl Bytes<'_> {
    fn next(&mut self) -> Option<u8> {
        while let Some(chunk) = self.chunks.get(self.chunk) {
            if let Some(&byte) = chunk.get(self.offset) {
                self.offset += 1;
                return Some(byte);
            }
            self.chunk += 1;
            self.offset = 0;
        }
        None
    }
}
struct Bits<'a> {
    bytes: Bytes<'a>,
    byte: u8,
    remaining: u8,
}
impl Bits<'_> {
    fn take(&mut self, count: usize) -> Result<usize, DecodeError> {
        let mut value = 0;
        for shift in 0..count {
            if self.remaining == 0 {
                self.byte = self.bytes.next().ok_or(DecodeError::Malformed)?;
                self.remaining = 8;
            }
            value |= usize::from(self.byte & 1) << shift;
            self.byte >>= 1;
            self.remaining -= 1;
        }
        Ok(value)
    }
    fn align(&mut self) {
        self.remaining = 0;
    }
}
#[derive(Clone, Copy)]
enum Alphabet {
    Codes,
    Literals,
    Distances,
}
struct Huffman {
    counts: [usize; 16],
    symbols: Vec<usize>,
    _allocation: Allocation,
}
impl Huffman {
    fn new(lengths: &[usize], alphabet: Alphabet, memory: &Memory) -> Result<Self, DecodeError> {
        let mut counts = [0usize; 16];
        for &length in lengths {
            if length > 15 {
                return Err(DecodeError::Malformed);
            }
            counts[length] += 1;
        }
        counts[0] = 0;
        let mut left = 1isize;
        for &count in counts.iter().skip(1) {
            left = left * 2 - count as isize;
            if left < 0 {
                return Err(DecodeError::Malformed);
            }
        }
        let used: usize = counts.iter().sum();
        // The code-length alphabet is complete. Literal/distance tables may
        // have one length-one symbol; an absent distance table is valid only
        // while the block contains no match (symbol() then rejects its use).
        let singleton = used == 1 && counts[1] == 1;
        let empty_distances = used == 0 && matches!(alphabet, Alphabet::Distances);
        let incomplete_allowed = empty_distances || singleton && !matches!(alphabet, Alphabet::Codes);
        if left > 0 && !incomplete_allowed {
            return Err(DecodeError::Malformed);
        }
        let mut offsets = [0usize; 16];
        for i in 1..15 {
            offsets[i + 1] = offsets[i] + counts[i];
        }
        let mut symbols = Vec::new();
        symbols.try_reserve_exact(used).map_err(|_| DecodeError::Limit)?;
        symbols.resize(used, 0);
        for (symbol, &length) in lengths.iter().enumerate() {
            if length != 0 {
                symbols[offsets[length]] = symbol;
                offsets[length] += 1;
            }
        }
        let allocation = memory.own(symbols.capacity() * std::mem::size_of::<usize>());
        Ok(Self { counts, symbols, _allocation: allocation })
    }
    fn symbol(&self, bits: &mut Bits<'_>) -> Result<usize, DecodeError> {
        let (mut code, mut first, mut index) = (0usize, 0usize, 0usize);
        for length in 1..16 {
            code |= bits.take(1)?;
            let count = self.counts[length];
            if code >= first && code < first + count {
                return self.symbols.get(index + code - first).copied().ok_or(DecodeError::Malformed);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(DecodeError::Malformed)
    }
}
fn trees(bits: &mut Bits<'_>, kind: usize, memory: &Memory) -> Result<(Huffman, Huffman), DecodeError> {
    if kind == 1 {
        let mut lengths = [8; 288];
        lengths[144..256].fill(9);
        lengths[256..280].fill(7);
        return Ok((
            Huffman::new(&lengths, Alphabet::Literals, memory)?,
            Huffman::new(&[5; 32], Alphabet::Distances, memory)?,
        ));
    }
    let literals = bits.take(5)? + 257;
    let distances = bits.take(5)? + 1;
    let codes = bits.take(4)? + 4;
    if literals > 286 {
        return Err(DecodeError::Malformed);
    }
    let order = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let mut lengths = [0usize; 19];
    for &i in order.iter().take(codes) {
        lengths[i] = bits.take(3)?;
    }
    let code = Huffman::new(&lengths, Alphabet::Codes, memory)?;
    let mut lengths = [0usize; 318];
    let mut at = 0;
    while at < literals + distances {
        let symbol = code.symbol(bits)?;
        if symbol < 16 {
            lengths[at] = symbol;
            at += 1;
            continue;
        }
        let (count, value) = match symbol {
            16 if at > 0 => (bits.take(2)? + 3, lengths[at - 1]),
            17 => (bits.take(3)? + 3, 0),
            18 => (bits.take(7)? + 11, 0),
            _ => return Err(DecodeError::Malformed),
        };
        if count > literals + distances - at {
            return Err(DecodeError::Malformed);
        }
        lengths[at..at + count].fill(value);
        at += count;
    }
    if lengths[256] == 0 {
        return Err(DecodeError::Malformed);
    }
    Ok((
        Huffman::new(&lengths[..literals], Alphabet::Literals, memory)?,
        Huffman::new(&lengths[literals..at], Alphabet::Distances, memory)?,
    ))
}
const LENGTH: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195,
    227, 258,
];
const LENGTH_BITS: [usize; 29] =
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DISTANCE: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073,
    4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_BITS: [usize; 30] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// Calls `emit` as bytes leave the 32 KiB DEFLATE history window. It never
/// retains a second full copy of the image's uncompressed scanlines.
pub(super) fn decode(
    chunks: &[&[u8]],
    expected: usize,
    memory: &Memory,
    mut emit: impl FnMut(u8) -> Result<(), DecodeError>,
) -> Result<(), DecodeError> {
    let mut bits = Bits { bytes: Bytes { chunks, chunk: 0, offset: 0 }, byte: 0, remaining: 0 };
    let cmf = bits.take(8)?;
    let flags = bits.take(8)?;
    if cmf & 15 != 8 || cmf >> 4 > 7 || flags & 32 != 0 || (cmf * 256 + flags) % 31 != 0 {
        return Err(DecodeError::Malformed);
    }
    let window = 1usize << ((cmf >> 4) + 8);
    let mut history = Vec::new();
    history.try_reserve_exact(window).map_err(|_| DecodeError::Limit)?;
    history.resize(window, 0);
    let _history_allocation = memory.own(history.capacity());
    let (mut count, mut a, mut b) = (0usize, 1u32, 0u32);
    // Keep emission in one routine without borrowing history across a match
    // lookup: each match reads its byte before writing the next circular slot.
    macro_rules! emit_byte {
        ($byte:expr) => {{
            let byte = $byte;
            if count == expected {
                return Err(DecodeError::Malformed);
            }
            emit(byte)?;
            history[count % window] = byte;
            count += 1;
            a = (a + u32::from(byte)) % 65521;
            b = (b + a) % 65521;
        }};
    }
    loop {
        let last = bits.take(1)? != 0;
        let kind = bits.take(2)?;
        if kind == 0 {
            bits.align();
            let length = bits.take(16)?;
            let inverse = bits.take(16)?;
            if length ^ inverse != 65535 || length > expected - count {
                return Err(DecodeError::Malformed);
            }
            for _ in 0..length {
                emit_byte!(bits.take(8)? as u8);
            }
        } else if kind == 1 || kind == 2 {
            let (literal, distance) = trees(&mut bits, kind, memory)?;
            loop {
                match literal.symbol(&mut bits)? {
                    symbol @ 0..=255 => emit_byte!(symbol as u8),
                    256 => break,
                    symbol @ 257..=285 => {
                        let index = symbol - 257;
                        let length = LENGTH[index] + bits.take(LENGTH_BITS[index])?;
                        let index = distance.symbol(&mut bits)?;
                        if index >= 30 {
                            return Err(DecodeError::Malformed);
                        }
                        let back = DISTANCE[index] + bits.take(DISTANCE_BITS[index])?;
                        if back > count || back > window || length > expected - count {
                            return Err(DecodeError::Malformed);
                        }
                        for _ in 0..length {
                            let byte = history[(count - back) % window];
                            emit_byte!(byte);
                        }
                    }
                    _ => return Err(DecodeError::Malformed),
                }
            }
        } else {
            return Err(DecodeError::Malformed);
        }
        if last {
            break;
        }
    }
    bits.align();
    let checksum = (bits.take(8)? << 24) | (bits.take(8)? << 16) | (bits.take(8)? << 8) | bits.take(8)?;
    if count != expected || bits.bytes.next().is_some() || checksum != (((b as usize) << 16) | a as usize) {
        return Err(DecodeError::Malformed);
    }
    Ok(())
}
