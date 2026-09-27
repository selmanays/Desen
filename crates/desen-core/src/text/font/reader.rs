//! Bounds-checked big-endian reads. Every read returns `None` past the end
//! of the data, so a malformed font can never index out of bounds.

pub(crate) fn u8_at(data: &[u8], at: usize) -> Option<u8> {
    data.get(at).copied()
}

pub(crate) fn i8_at(data: &[u8], at: usize) -> Option<i8> {
    u8_at(data, at).map(|b| b as i8)
}

pub(crate) fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes: [u8; 2] = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_be_bytes(bytes))
}

pub(crate) fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    u16_at(data, at).map(|v| v as i16)
}

pub(crate) fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes: [u8; 4] = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes))
}

pub(crate) fn i32_at(data: &[u8], at: usize) -> Option<i32> {
    u32_at(data, at).map(|v| v as i32)
}

/// A 2.14 fixed-point number as its raw bits.
pub(crate) fn f2dot14_at(data: &[u8], at: usize) -> Option<i16> {
    i16_at(data, at)
}

/// A 16.16 fixed-point number.
pub(crate) fn fixed_at(data: &[u8], at: usize) -> Option<f64> {
    i32_at(data, at).map(|v| f64::from(v) / 65536.0)
}

pub(crate) fn tag_at(data: &[u8], at: usize) -> Option<[u8; 4]> {
    data.get(at..at.checked_add(4)?)?.try_into().ok()
}

/// A non-null 16-bit offset from `base`; a zero offset means "absent".
pub(crate) fn offset16(data: &[u8], at: usize) -> Option<usize> {
    match u16_at(data, at)? {
        0 => None,
        offset => Some(usize::from(offset)),
    }
}

/// A non-null 32-bit offset; a zero offset means "absent".
pub(crate) fn offset32(data: &[u8], at: usize) -> Option<usize> {
    match u32_at(data, at)? {
        0 => None,
        offset => usize::try_from(offset).ok(),
    }
}

/// `base + index * size`, or `None` on overflow. Offsets built from 32-bit
/// font fields can exceed a 32-bit `usize`.
pub(crate) fn element(base: usize, index: usize, size: usize) -> Option<usize> {
    base.checked_add(index.checked_mul(size)?)
}

/// A sequential reader over a slice.
#[derive(Clone, Copy)]
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(data: &'a [u8], pos: usize) -> Self {
        Reader { data, pos }
    }

    pub(crate) fn pos(&self) -> usize {
        self.pos
    }

    pub(crate) fn skip(&mut self, count: usize) -> Option<()> {
        let pos = self.pos.checked_add(count)?;
        if pos > self.data.len() {
            return None;
        }
        self.pos = pos;
        Some(())
    }

    pub(crate) fn u8(&mut self) -> Option<u8> {
        let value = u8_at(self.data, self.pos)?;
        self.pos += 1;
        Some(value)
    }

    pub(crate) fn i8(&mut self) -> Option<i8> {
        self.u8().map(|v| v as i8)
    }

    pub(crate) fn u16(&mut self) -> Option<u16> {
        let value = u16_at(self.data, self.pos)?;
        self.pos += 2;
        Some(value)
    }

    pub(crate) fn i16(&mut self) -> Option<i16> {
        self.u16().map(|v| v as i16)
    }

    pub(crate) fn u32(&mut self) -> Option<u32> {
        let value = u32_at(self.data, self.pos)?;
        self.pos += 4;
        Some(value)
    }

    pub(crate) fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_are_big_endian_and_bounds_checked() {
        let data = [0x12, 0x34, 0x56, 0x78, 0xFF];
        assert_eq!(u16_at(&data, 0), Some(0x1234));
        assert_eq!(u32_at(&data, 0), Some(0x1234_5678));
        assert_eq!(i8_at(&data, 4), Some(-1));
        assert_eq!(u16_at(&data, 4), None);
        assert_eq!(u32_at(&data, 2), None);
        assert_eq!(u16_at(&data, usize::MAX), None);
        assert_eq!(offset16(&[0, 0], 0), None);
    }

    #[test]
    fn reader_stops_at_the_end() {
        let data = [0, 1, 0, 2, 3];
        let mut reader = Reader::new(&data, 0);
        assert_eq!(reader.u16(), Some(1));
        assert_eq!(reader.u16(), Some(2));
        assert_eq!(reader.u16(), None);
        assert_eq!(reader.u8(), Some(3));
        assert_eq!(reader.skip(1), None);
    }
}
