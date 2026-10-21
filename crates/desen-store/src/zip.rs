//! Deterministic ZIP encoding for validated file trees and sequential exports.

use std::collections::BTreeSet;

use crate::{Error, Files, validate_files};

pub(super) struct Encoder {
    out: Vec<u8>,
    central: Vec<u8>,
    names: BTreeSet<String>,
    max_bytes: usize,
    max_entries: usize,
}

impl Encoder {
    pub(super) fn new(max_bytes: usize, max_entries: usize) -> Result<Self, Error> {
        if max_bytes < 22 {
            return Err(Error::Limit);
        }
        Ok(Self {
            out: Vec::new(),
            central: Vec::new(),
            names: BTreeSet::new(),
            max_bytes: max_bytes.min(u32::MAX as usize),
            max_entries: max_entries.min(usize::from(u16::MAX)),
        })
    }

    pub(super) fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), Error> {
        crate::validate_path(name)?;
        if self.names.len() >= self.max_entries {
            return Err(Error::Limit);
        }
        let name_len = u16::try_from(name.len()).map_err(|_| Error::Limit)?;
        let raw_size = u32::try_from(bytes.len()).map_err(|_| Error::Limit)?;
        if self.names.contains(name)
            || name.match_indices('/').any(|(at, _)| self.names.contains(&name[..at]))
            || self
                .names
                .range(format!("{name}/")..)
                .next()
                .is_some_and(|path| path.starts_with(&format!("{name}/")))
        {
            return Err(Error::Invalid("ZIP paths repeat or overlap".into()));
        }
        let overhead = 30usize
            .checked_add(name.len())
            .and_then(|size| size.checked_add(46))
            .and_then(|size| size.checked_add(name.len()))
            .and_then(|size| size.checked_add(22))
            .ok_or(Error::Limit)?;
        let used = self
            .out
            .len()
            .checked_add(self.central.len())
            .and_then(|size| size.checked_add(overhead))
            .ok_or(Error::Limit)?;
        let remaining = self.max_bytes.checked_sub(used).ok_or(Error::Limit)?;
        let compressed = crate::deflate::compress(bytes, remaining.min(bytes.len().saturating_sub(1)));
        let (method, data) = match &compressed {
            Ok(encoded) => (8_u16, encoded.as_slice()),
            Err(Error::Limit) if bytes.len() <= remaining => (0_u16, bytes),
            Err(Error::Limit) => return Err(Error::Limit),
            Err(_) => return Err(Error::Invalid("cannot encode ZIP data".into())),
        };
        let size = u32::try_from(data.len()).map_err(|_| Error::Limit)?;
        let offset = u32::try_from(self.out.len()).map_err(|_| Error::Limit)?;
        let crc = crc32(bytes);
        self.out.reserve_exact(30 + name.len() + data.len());
        self.out.extend(0x04034b50_u32.to_le_bytes());
        for value in [20_u16, 0x800, method, 0, 0x21] {
            self.out.extend(value.to_le_bytes());
        }
        for value in [crc, size, raw_size] {
            self.out.extend(value.to_le_bytes());
        }
        self.out.extend(name_len.to_le_bytes());
        self.out.extend(0_u16.to_le_bytes());
        self.out.extend(name.as_bytes());
        self.out.extend(data);
        self.central.reserve_exact(46 + name.len());
        self.central.extend(0x02014b50_u32.to_le_bytes());
        for value in [20_u16, 20, 0x800, method, 0, 0x21] {
            self.central.extend(value.to_le_bytes());
        }
        for value in [crc, size, raw_size] {
            self.central.extend(value.to_le_bytes());
        }
        for value in [name_len, 0, 0, 0, 0] {
            self.central.extend(value.to_le_bytes());
        }
        self.central.extend(0_u32.to_le_bytes());
        self.central.extend(offset.to_le_bytes());
        self.central.extend(name.as_bytes());
        self.names.insert(name.into());
        Ok(())
    }

    pub(super) fn finish(mut self) -> Result<Vec<u8>, Error> {
        let offset = u32::try_from(self.out.len()).map_err(|_| Error::Limit)?;
        let central_size = u32::try_from(self.central.len()).map_err(|_| Error::Limit)?;
        let count = u16::try_from(self.names.len()).map_err(|_| Error::Limit)?;
        self.out.reserve_exact(self.central.len() + 22);
        self.out.extend(self.central);
        self.out.extend(0x06054b50_u32.to_le_bytes());
        self.out.extend(0_u16.to_le_bytes());
        self.out.extend(0_u16.to_le_bytes());
        self.out.extend(count.to_le_bytes());
        self.out.extend(count.to_le_bytes());
        self.out.extend(central_size.to_le_bytes());
        self.out.extend(offset.to_le_bytes());
        self.out.extend(0_u16.to_le_bytes());
        Ok(self.out)
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320_u32 & (0_u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}

/// Encodes a complete ZIP only if its headers, paths and bytes fit the limit.
/// The output size is checked before allocating either output buffer.
pub fn zip_limited(files: &Files, max_bytes: usize) -> Result<Vec<u8>, Error> {
    validate_files(files)?;
    let count = u16::try_from(files.len()).map_err(|_| Error::Limit)?;
    let mut local_size = 0usize;
    let mut central_size = 0usize;
    for (name, bytes) in files {
        u16::try_from(name.len()).map_err(|_| Error::Limit)?;
        u32::try_from(bytes.len()).map_err(|_| Error::Limit)?;
        local_size = local_size
            .checked_add(30)
            .and_then(|size| size.checked_add(name.len()))
            .and_then(|size| size.checked_add(bytes.len()))
            .ok_or(Error::Limit)?;
        central_size =
            central_size.checked_add(46).and_then(|size| size.checked_add(name.len())).ok_or(Error::Limit)?;
    }
    let total =
        local_size.checked_add(central_size).and_then(|size| size.checked_add(22)).ok_or(Error::Limit)?;
    if total > max_bytes || total > u32::MAX as usize {
        return Err(Error::Limit);
    }
    let mut out = Vec::with_capacity(total);
    let mut central = Vec::with_capacity(central_size);
    for (name, bytes) in files {
        let name = name.as_bytes();
        let name_len = name.len() as u16;
        let size = bytes.len() as u32;
        let offset = out.len() as u32;
        let crc = crc32(bytes);
        out.extend(0x04034b50_u32.to_le_bytes());
        for value in [20_u16, 0x800, 0, 0, 0x21] {
            out.extend(value.to_le_bytes());
        }
        for value in [crc, size, size] {
            out.extend(value.to_le_bytes());
        }
        out.extend(name_len.to_le_bytes());
        out.extend(0_u16.to_le_bytes());
        out.extend(name);
        out.extend(bytes);
        central.extend(0x02014b50_u32.to_le_bytes());
        for value in [20_u16, 20, 0x800, 0, 0, 0x21] {
            central.extend(value.to_le_bytes());
        }
        for value in [crc, size, size] {
            central.extend(value.to_le_bytes());
        }
        for value in [name_len, 0, 0, 0, 0] {
            central.extend(value.to_le_bytes());
        }
        central.extend(0_u32.to_le_bytes());
        central.extend(offset.to_le_bytes());
        central.extend(name);
    }
    let offset = out.len() as u32;
    let size = central.len() as u32;
    out.extend(central);
    out.extend(0x06054b50_u32.to_le_bytes());
    out.extend(0_u16.to_le_bytes());
    out.extend(0_u16.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend(offset.to_le_bytes());
    out.extend(0_u16.to_le_bytes());
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn stored_zip_has_utf8_paths_standard_crc_and_exact_size_limits() {
        let name = "assets/é.txt";
        let files = Files::from([(name.into(), b"123456789".to_vec())]);
        let expected_size = 30 + name.len() + 9 + 46 + name.len() + 22;
        assert!(matches!(zip_limited(&files, expected_size - 1), Err(Error::Limit)));
        let zip = zip_limited(&files, expected_size).unwrap();
        assert_eq!(zip.len(), expected_size);
        assert_eq!(&zip[..4], b"PK\x03\x04");
        assert_eq!(&zip[6..8], &0x800_u16.to_le_bytes());
        assert_eq!(&zip[8..10], &0_u16.to_le_bytes());
        assert_eq!(&zip[14..18], &0xcbf43926_u32.to_le_bytes());
        assert_eq!(&zip[30..30 + name.len()], name.as_bytes());
        assert_eq!(&zip[30 + name.len()..39 + name.len()], b"123456789");
        let central = 39 + name.len();
        assert_eq!(&zip[central..central + 4], b"PK\x01\x02");
        assert_eq!(&zip[central + 16..central + 20], &0xcbf43926_u32.to_le_bytes());
        assert_eq!(&zip[central + 42..central + 46], &0_u32.to_le_bytes());
        let end = zip.len() - 22;
        assert_eq!(&zip[end..end + 4], b"PK\x05\x06");
        assert_eq!(&zip[end + 8..end + 12], &[1, 0, 1, 0]);
        assert_eq!(&zip[end + 16..end + 20], &(central as u32).to_le_bytes());
    }

    #[test]
    fn stored_zip_validates_paths_and_includes_empty_archives() {
        let zip = zip_limited(&Files::new(), 22).unwrap();
        assert_eq!(zip.len(), 22);
        assert_eq!(&zip[..4], b"PK\x05\x06");
        assert!(matches!(zip_limited(&Files::new(), 21), Err(Error::Limit)));
        for path in ["../outside", "folder\\file", "file\0name"] {
            let files = Files::from([(path.into(), Vec::new())]);
            assert!(matches!(zip_limited(&files, 4096), Err(Error::Invalid(_))));
        }
        let files = Files::from([("file".into(), Vec::new()), ("file/child".into(), Vec::new())]);
        assert!(matches!(zip_limited(&files, 4096), Err(Error::Invalid(_))));
    }
}
