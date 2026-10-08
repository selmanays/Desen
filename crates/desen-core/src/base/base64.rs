//! RFC 4648 standard base64, with required padding and canonical pad bits.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode(bytes: &[u8]) -> String {
    let mut result = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        result.push(ALPHABET[usize::from(a >> 2)] as char);
        result.push(ALPHABET[usize::from((a & 3) << 4 | b >> 4)] as char);
        result.push(if chunk.len() > 1 {
            ALPHABET[usize::from((b & 15) << 2 | c >> 6)] as char
        } else {
            '='
        });
        result.push(if chunk.len() > 2 { ALPHABET[usize::from(c & 63)] as char } else { '=' });
    }
    result
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    fn digit(byte: u8) -> Option<u8> {
        Some(match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        })
    }
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let mut result = Vec::with_capacity(text.len() / 4 * 3);
    for (index, chunk) in text.as_bytes().chunks_exact(4).enumerate() {
        let a = digit(chunk[0])?;
        let b = digit(chunk[1])?;
        result.push(a << 2 | b >> 4);
        if chunk[2] == b'=' {
            if chunk[3] != b'=' || b & 15 != 0 || (index + 1) * 4 != text.len() {
                return None;
            }
            continue;
        }
        let c = digit(chunk[2])?;
        result.push(b << 4 | c >> 2);
        if chunk[3] == b'=' {
            if c & 3 != 0 || (index + 1) * 4 != text.len() {
                return None;
            }
            continue;
        }
        result.push(c << 6 | digit(chunk[3])?);
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_vectors_and_canonical_padding() {
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(encode(plain.as_bytes()), encoded);
            assert_eq!(decode(encoded).as_deref(), Some(plain.as_bytes()));
        }
        for invalid in ["Zg", "Zg=", "Zh==", "Zm9=", "Zg==AAAA", "====", "Zg__", "Zg==\n"] {
            assert_eq!(decode(invalid), None, "{invalid:?}");
        }
        let bytes = (0..=255).collect::<Vec<u8>>();
        assert_eq!(decode(&encode(&bytes)), Some(bytes));
    }
}
