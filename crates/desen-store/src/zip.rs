//! Stored ZIP encoding for an ordinary validated file tree.

use crate::{Error, Files, validate_files};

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
        let mut crc = !0_u32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb88320_u32 & (0_u32.wrapping_sub(crc & 1)));
            }
        }
        let crc = !crc;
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
