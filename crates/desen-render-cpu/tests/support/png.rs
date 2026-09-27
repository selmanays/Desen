//! A minimal PNG writer and reader for RGBA8 test images: stored (uncompressed)
//! deflate blocks, filter type 0, CRC-32 and Adler-32 written by hand.

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

pub fn encode(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    assert_eq!(rgba.len(), width as usize * height as usize * 4);
    let mut raw = Vec::with_capacity(rgba.len() + height as usize);
    for row in rgba.chunks_exact(width as usize * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65535).peekable();
    if blocks.peek().is_none() {
        z.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(block) = blocks.next() {
        let last = blocks.peek().is_none();
        z.push(u8::from(last));
        let len = block.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(block);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut out = SIGNATURE.to_vec();
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Reads PNGs written by `encode`.
pub fn decode(bytes: &[u8]) -> Result<Image, String> {
    if bytes.get(..8) != Some(&SIGNATURE[..]) {
        return Err("not a PNG".into());
    }
    let mut pos = 8;
    let mut width = 0;
    let mut height = 0;
    let mut z = Vec::new();
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let data = bytes.get(pos + 8..pos + 8 + len).ok_or("truncated chunk")?;
        let crc = bytes.get(pos + 8 + len..pos + 12 + len).ok_or("missing CRC")?;
        if crc32(&bytes[pos + 4..pos + 8 + len]).to_be_bytes() != crc {
            return Err("bad CRC".into());
        }
        match kind {
            b"IHDR" => {
                width = u32::from_be_bytes(data[0..4].try_into().unwrap());
                height = u32::from_be_bytes(data[4..8].try_into().unwrap());
                if data[8..13] != [8, 6, 0, 0, 0] {
                    return Err("only 8-bit RGBA without interlace".into());
                }
            }
            b"IDAT" => z.extend_from_slice(data),
            _ => {}
        }
        pos += 12 + len;
    }
    let mut raw = Vec::new();
    let mut p = 2;
    loop {
        let header = *z.get(p).ok_or("truncated deflate")?;
        if header & 0b110 != 0 {
            return Err("only stored deflate blocks".into());
        }
        let len = u16::from_le_bytes(z[p + 1..p + 3].try_into().unwrap()) as usize;
        raw.extend_from_slice(z.get(p + 5..p + 5 + len).ok_or("truncated block")?);
        p += 5 + len;
        if header & 1 == 1 {
            break;
        }
    }
    let adler = z.get(p..p + 4).ok_or("missing Adler-32")?;
    if adler32(&raw).to_be_bytes() != adler {
        return Err("bad Adler-32".into());
    }
    let stride = width as usize * 4;
    let mut pixels = Vec::with_capacity(stride * height as usize);
    for row in raw.chunks_exact(stride + 1) {
        if row[0] != 0 {
            return Err("only filter type 0".into());
        }
        pixels.extend_from_slice(&row[1..]);
    }
    if pixels.len() != stride * height as usize {
        return Err("wrong pixel count".into());
    }
    Ok(Image { width, height, pixels })
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in bytes {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

#[test]
fn png_round_trips() {
    let pixels: Vec<u8> = (0..(70 * 300 * 4)).map(|i| (i * 7 % 251) as u8).collect();
    let bytes = encode(70, 300, &pixels);
    let image = decode(&bytes).unwrap();
    assert_eq!((image.width, image.height), (70, 300));
    assert_eq!(image.pixels, pixels);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
}
