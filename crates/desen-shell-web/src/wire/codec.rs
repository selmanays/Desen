//! Primitive encoding shared by both directions of the wire format.
//!
//! Integers that count or identify are unsigned LEB128 varints in their
//! shortest form; floats and fixed-size integers are little-endian; a string
//! or byte string is a varint length followed by its bytes; an option is a
//! 0/1 byte followed by the value; a list is a varint count followed by its
//! items; an enum is one byte.

#![forbid(unsafe_code)]

use std::fmt;

/// The version byte every encoded buffer starts with. Version 6 adds
/// renderer-only media output while retaining the version 5 Tick/input layout.
pub const WIRE_VERSION: u8 = 6;

/// The deepest `ReplyValue` nesting the decoder accepts (spec 07 §16
/// VALUE_NESTING).
pub const MAX_NESTING: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    UnexpectedEnd,
    Version(u8),
    Tag { what: &'static str, tag: u8 },
    Bool(u8),
    Varint,
    Length,
    Utf8,
    Nesting,
    Bits { what: &'static str, bits: u64 },
    Trailing,
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WireError::UnexpectedEnd => write!(f, "unexpected end of buffer"),
            WireError::Version(v) => write!(f, "unsupported wire version {v} (expected {WIRE_VERSION})"),
            WireError::Tag { what, tag } => write!(f, "unknown {what} tag {tag}"),
            WireError::Bool(v) => write!(f, "invalid boolean byte {v}"),
            WireError::Varint => write!(f, "malformed or non-minimal varint"),
            WireError::Length => write!(f, "length exceeds the remaining bytes"),
            WireError::Utf8 => write!(f, "invalid UTF-8 in a string"),
            WireError::Nesting => write!(f, "value nesting deeper than {MAX_NESTING}"),
            WireError::Bits { what, bits } => write!(f, "unknown bits {bits:#x} in {what}"),
            WireError::Trailing => write!(f, "trailing bytes after the value"),
        }
    }
}

impl std::error::Error for WireError {}

pub type WireResult<T> = Result<T, WireError>;

/// A fieldless enum carried as one byte: its declaration index.
pub trait Code: Sized + Copy {
    const WHAT: &'static str;
    fn code(self) -> u8;
    fn from_code(code: u8) -> Option<Self>;
}

/// Implements [`Code`] for a fieldless enum. A variant's code is its
/// declaration index in `desen-frame`; the list must name every variant in
/// that order, which the `codes_match_declaration_order` test checks.
macro_rules! impl_code {
    ($ty:ty, $what:literal, [$($variant:ident),+ $(,)?]) => {
        impl $crate::wire::codec::Code for $ty {
            const WHAT: &'static str = $what;
            fn code(self) -> u8 {
                self as u8
            }
            fn from_code(code: u8) -> Option<Self> {
                const ALL: &[$ty] = &[$(<$ty>::$variant),+];
                ALL.get(usize::from(code)).copied()
            }
        }
    };
}
pub(crate) use impl_code;

#[derive(Debug, Default)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    /// A writer whose buffer already holds the version byte.
    pub fn new() -> Self {
        Writer { buf: vec![WIRE_VERSION] }
    }

    /// Reuses `buf`'s allocation: clears it and writes the version byte.
    pub fn reuse(mut buf: Vec<u8>) -> Self {
        buf.clear();
        buf.push(WIRE_VERSION);
        Writer { buf }
    }

    pub fn finish(self) -> Vec<u8> {
        self.buf
    }

    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    pub fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn varint(&mut self, mut v: u64) {
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                self.buf.push(byte);
                return;
            }
            self.buf.push(byte | 0x80);
        }
    }

    pub fn u32(&mut self, v: u32) {
        self.varint(u64::from(v));
    }

    pub fn len(&mut self, v: usize) {
        self.varint(v as u64);
    }

    pub fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn raw(&mut self, v: &[u8]) {
        self.buf.extend_from_slice(v);
    }

    pub fn bytes(&mut self, v: &[u8]) {
        self.len(v.len());
        self.raw(v);
    }

    pub fn str(&mut self, v: &str) {
        self.bytes(v.as_bytes());
    }

    pub fn code<T: Code>(&mut self, v: T) {
        self.u8(v.code());
    }

    pub fn option<T>(&mut self, v: Option<T>, f: impl FnOnce(&mut Self, T)) {
        match v {
            None => self.u8(0),
            Some(v) => {
                self.u8(1);
                f(self, v);
            }
        }
    }

    pub fn list<T>(&mut self, items: &[T], mut f: impl FnMut(&mut Self, &T)) {
        self.len(items.len());
        for item in items {
            f(self, item);
        }
    }
}

#[derive(Debug)]
pub struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    /// Checks the version byte and returns a reader positioned after it.
    pub fn new(bytes: &'a [u8]) -> WireResult<Self> {
        let mut reader = Reader { bytes, pos: 0 };
        let version = reader.u8()?;
        if version != WIRE_VERSION {
            return Err(WireError::Version(version));
        }
        Ok(reader)
    }

    pub fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    /// Fails unless every byte was consumed.
    pub fn finish(self) -> WireResult<()> {
        if self.remaining() == 0 { Ok(()) } else { Err(WireError::Trailing) }
    }

    fn take(&mut self, n: usize) -> WireResult<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or(WireError::UnexpectedEnd)?;
        let slice = self.bytes.get(self.pos..end).ok_or(WireError::UnexpectedEnd)?;
        self.pos = end;
        Ok(slice)
    }

    fn array<const N: usize>(&mut self) -> WireResult<[u8; N]> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    pub fn u8(&mut self) -> WireResult<u8> {
        let [b] = self.array::<1>()?;
        Ok(b)
    }

    pub fn bool(&mut self) -> WireResult<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(WireError::Bool(other)),
        }
    }

    pub fn u16(&mut self) -> WireResult<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    /// A shortest-form LEB128 varint of at most 64 bits.
    pub fn varint(&mut self) -> WireResult<u64> {
        let mut value = 0u64;
        for index in 0..10u32 {
            let byte = self.u8()?;
            let payload = u64::from(byte & 0x7f);
            if index == 9 && payload > 1 {
                return Err(WireError::Varint);
            }
            value |= payload << (7 * index);
            if byte & 0x80 == 0 {
                if index > 0 && byte == 0 {
                    return Err(WireError::Varint);
                }
                return Ok(value);
            }
        }
        Err(WireError::Varint)
    }

    pub fn u32(&mut self) -> WireResult<u32> {
        u32::try_from(self.varint()?).map_err(|_| WireError::Varint)
    }

    /// A length or count; never more than the bytes left, which bounds
    /// every allocation by the input size (each item takes at least a byte).
    pub fn len(&mut self) -> WireResult<usize> {
        let n = usize::try_from(self.varint()?).map_err(|_| WireError::Length)?;
        if n > self.remaining() {
            return Err(WireError::Length);
        }
        Ok(n)
    }

    pub fn f32(&mut self) -> WireResult<f32> {
        Ok(f32::from_le_bytes(self.array()?))
    }

    pub fn f64(&mut self) -> WireResult<f64> {
        Ok(f64::from_le_bytes(self.array()?))
    }

    pub fn raw32(&mut self) -> WireResult<[u8; 32]> {
        self.array()
    }

    pub fn bytes(&mut self) -> WireResult<Vec<u8>> {
        let n = self.len()?;
        Ok(self.take(n)?.to_vec())
    }

    pub fn string(&mut self) -> WireResult<String> {
        let n = self.len()?;
        let slice = self.take(n)?;
        std::str::from_utf8(slice).map(str::to_owned).map_err(|_| WireError::Utf8)
    }

    pub fn code<T: Code>(&mut self) -> WireResult<T> {
        let tag = self.u8()?;
        T::from_code(tag).ok_or(WireError::Tag { what: T::WHAT, tag })
    }

    pub fn option<T>(&mut self, f: impl FnOnce(&mut Self) -> WireResult<T>) -> WireResult<Option<T>> {
        if self.bool()? { f(self).map(Some) } else { Ok(None) }
    }

    pub fn list<T>(&mut self, mut f: impl FnMut(&mut Self) -> WireResult<T>) -> WireResult<Vec<T>> {
        let n = self.len()?;
        let mut items = Vec::with_capacity(n);
        for _ in 0..n {
            items.push(f(self)?);
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip_varint(v: u64) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(v);
        let bytes = w.finish();
        let mut r = Reader::new(&bytes).unwrap();
        assert_eq!(r.varint().unwrap(), v);
        r.finish().unwrap();
        bytes
    }

    #[test]
    fn varints_are_shortest_leb128() {
        assert_eq!(roundtrip_varint(0), [WIRE_VERSION, 0]);
        assert_eq!(roundtrip_varint(127), [WIRE_VERSION, 0x7f]);
        assert_eq!(roundtrip_varint(128), [WIRE_VERSION, 0x80, 0x01]);
        assert_eq!(roundtrip_varint(300), [WIRE_VERSION, 0xac, 0x02]);
        assert_eq!(roundtrip_varint(u64::MAX).len(), 11);
    }

    #[test]
    fn rejects_overlong_and_oversized_varints() {
        let mut r = Reader::new(&[WIRE_VERSION, 0x80, 0x00]).unwrap();
        assert_eq!(r.varint(), Err(WireError::Varint));
        let mut too_big = vec![WIRE_VERSION];
        too_big.extend([0xff; 9]);
        too_big.push(0x02);
        let mut r = Reader::new(&too_big).unwrap();
        assert_eq!(r.varint(), Err(WireError::Varint));
        let mut r = Reader::new(&[WIRE_VERSION, 0x80]).unwrap();
        assert_eq!(r.varint(), Err(WireError::UnexpectedEnd));
    }

    #[test]
    fn rejects_bad_versions_bools_lengths_and_utf8() {
        assert_eq!(Reader::new(&[WIRE_VERSION + 1]).unwrap_err(), WireError::Version(WIRE_VERSION + 1));
        assert_eq!(Reader::new(&[]).unwrap_err(), WireError::UnexpectedEnd);
        assert_eq!(Reader::new(&[WIRE_VERSION, 2]).unwrap().bool(), Err(WireError::Bool(2)));
        assert_eq!(Reader::new(&[WIRE_VERSION, 5, b'a']).unwrap().string(), Err(WireError::Length));
        assert_eq!(Reader::new(&[WIRE_VERSION, 1, 0xff]).unwrap().string(), Err(WireError::Utf8));
        assert_eq!(Reader::new(&[WIRE_VERSION, 0]).unwrap().finish(), Err(WireError::Trailing));
    }

    #[test]
    fn huge_list_counts_do_not_allocate() {
        let mut w = Writer::new();
        w.varint(u64::MAX >> 1);
        let bytes = w.finish();
        let mut r = Reader::new(&bytes).unwrap();
        assert_eq!(r.list(|r| r.u8()), Err(WireError::Length));
    }
}
