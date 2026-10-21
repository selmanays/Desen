//! Bounded raw DEFLATE with fixed Huffman codes and a sliding LZ77 window.
//! RFC 1951 sections 3.1.1, 3.2.5–3.2.6 and 4. ZIP framing is separate.

use crate::Error;

const WINDOW: usize = 32_768;
const MAX_MATCH: usize = 258;
const HASH_SIZE: usize = 8192;
const MAX_CHAIN: usize = 128;
const EMPTY: u32 = u32::MAX;
const LENGTH_BASE: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195,
    227, 258,
];
const LENGTH_EXTRA: [u8; 29] =
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DISTANCE_BASE: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073,
    4097, 6145, 8193, 12_289, 16_385, 24_577,
];
const DISTANCE_EXTRA: [u8; 30] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

struct Bits {
    out: Vec<u8>,
    pending: u32,
    used: u8,
    limit: usize,
}

impl Bits {
    fn new(limit: usize) -> Self {
        Self { out: Vec::new(), pending: 0, used: 0, limit }
    }

    fn byte(&mut self, value: u8) -> Result<(), Error> {
        if self.out.len() >= self.limit {
            return Err(Error::Limit);
        }
        if self.out.len() == self.out.capacity() {
            self.out.reserve_exact((self.limit - self.out.len()).min(4096));
        }
        self.out.push(value);
        Ok(())
    }

    fn write(&mut self, value: u16, count: u8) -> Result<(), Error> {
        self.pending |= u32::from(value) << self.used;
        self.used += count;
        while self.used >= 8 {
            self.byte(self.pending as u8)?;
            self.pending >>= 8;
            self.used -= 8;
        }
        Ok(())
    }

    fn huffman(&mut self, code: u16, count: u8) -> Result<(), Error> {
        self.write(code.reverse_bits() >> (16 - count), count)
    }

    fn literal(&mut self, symbol: u16) -> Result<(), Error> {
        let (code, count) = match symbol {
            0..=143 => (0x30 + symbol, 8),
            144..=255 => (0x190 + symbol - 144, 9),
            256..=279 => (symbol - 256, 7),
            _ => (0xc0 + symbol - 280, 8),
        };
        self.huffman(code, count)
    }

    fn matched(&mut self, length: usize, distance: usize) -> Result<(), Error> {
        let mut index = 0;
        while index + 1 < LENGTH_BASE.len() && length >= LENGTH_BASE[index + 1] {
            index += 1;
        }
        self.literal(257 + index as u16)?;
        self.write((length - LENGTH_BASE[index]) as u16, LENGTH_EXTRA[index])?;
        index = 0;
        while index + 1 < DISTANCE_BASE.len() && distance >= DISTANCE_BASE[index + 1] {
            index += 1;
        }
        self.huffman(index as u16, 5)?;
        self.write((distance - DISTANCE_BASE[index]) as u16, DISTANCE_EXTRA[index])
    }

    fn finish(mut self) -> Result<Vec<u8>, Error> {
        self.literal(256)?;
        if self.used != 0 {
            self.byte(self.pending as u8)?;
        }
        Ok(self.out)
    }
}

struct Matches<'a> {
    input: &'a [u8],
    heads: Vec<u32>,
    previous: Vec<u32>,
}

impl<'a> Matches<'a> {
    fn new(input: &'a [u8]) -> Self {
        let hashes = input.len().clamp(8, HASH_SIZE).next_power_of_two();
        Self { input, heads: vec![EMPTY; hashes], previous: vec![EMPTY; input.len().min(WINDOW)] }
    }

    fn hash(&self, position: usize) -> usize {
        let bytes = &self.input[position..position + 3];
        ((usize::from(bytes[0]) * 251 + usize::from(bytes[1])) * 251 + usize::from(bytes[2]))
            & (self.heads.len() - 1)
    }

    fn insert(&mut self, position: usize) {
        if self.input.len() - position < 3 {
            return;
        }
        let key = self.hash(position);
        self.previous[position & (WINDOW - 1)] = self.heads[key];
        self.heads[key] = position as u32;
    }

    fn find(&self, position: usize) -> (usize, usize) {
        let maximum = (self.input.len() - position).min(MAX_MATCH);
        if maximum < 3 {
            return (0, 0);
        }
        let mut candidate = self.heads[self.hash(position)];
        let first = position.saturating_sub(WINDOW);
        let mut best = (2, 0);
        for _ in 0..MAX_CHAIN {
            if candidate == EMPTY {
                break;
            }
            let prior = candidate as usize;
            if prior < first || prior >= position {
                break;
            }
            if self.input[prior + best.0 - 1] == self.input[position + best.0 - 1] {
                let mut length = 0;
                while length < maximum && self.input[prior + length] == self.input[position + length] {
                    length += 1;
                }
                if length > best.0 {
                    best = (length, position - prior);
                    if length == maximum {
                        break;
                    }
                }
            }
            candidate = self.previous[prior & (WINDOW - 1)];
        }
        if best.0 < 3 { (0, 0) } else { best }
    }
}

/// One final fixed-Huffman block, only if all encoded bytes fit `max_bytes`.
/// Match tables are bounded independently of the input; no source bytes change.
pub(super) fn compress(input: &[u8], max_bytes: usize) -> Result<Vec<u8>, Error> {
    if max_bytes < 2 || input.len() > u32::MAX as usize {
        return Err(Error::Limit);
    }
    let mut bits = Bits::new(max_bytes);
    bits.write(0b011, 3)?;
    let mut matches = Matches::new(input);
    let mut position = 0;
    while position < input.len() {
        let (length, distance) = matches.find(position);
        matches.insert(position);
        // One-byte lookahead avoids consuming the start of a longer match.
        if length >= 3 && (length == MAX_MATCH || matches.find(position + 1).0 <= length) {
            bits.matched(length, distance)?;
            for next in position + 1..position + length {
                matches.insert(next);
            }
            position += length;
        } else {
            bits.literal(u16::from(input[position]))?;
            position += 1;
        }
    }
    bits.finish()
}
