//! A small nonzero-winding rasterizer and PNG writer, for looking at glyph
//! outlines in tests.

use desen_frame::{Command, Point};

pub struct Canvas {
    pub width: usize,
    pub height: usize,
    /// Coverage 0..1 per pixel.
    pub coverage: Vec<f32>,
}

const SUBSAMPLES: usize = 4;

impl Canvas {
    pub fn new(width: usize, height: usize) -> Canvas {
        Canvas { width, height, coverage: vec![0.0; width * height] }
    }

    /// Fills em-unit `commands` scaled by `size` px and placed at (`x`, `y`).
    pub fn fill(&mut self, commands: &[Command], size: f32, x: f32, y: f32) {
        let map = |p: Point| (p.x * size + x, p.y * size + y);
        let mut edges: Vec<((f32, f32), (f32, f32))> = Vec::new();
        let mut start = (0.0, 0.0);
        let mut current = (0.0, 0.0);
        for command in commands {
            match *command {
                Command::Move(p) => {
                    start = map(p);
                    current = start;
                }
                Command::Line(p) => {
                    let next = map(p);
                    edges.push((current, next));
                    current = next;
                }
                Command::Quad(c, p) => {
                    let (c, next) = (map(c), map(p));
                    let steps = 12;
                    let mut previous = current;
                    for k in 1..=steps {
                        let t = k as f32 / steps as f32;
                        let u = 1.0 - t;
                        let point = (
                            u * u * current.0 + 2.0 * u * t * c.0 + t * t * next.0,
                            u * u * current.1 + 2.0 * u * t * c.1 + t * t * next.1,
                        );
                        edges.push((previous, point));
                        previous = point;
                    }
                    current = next;
                }
                Command::Cubic(..) | Command::Conic(..) => panic!("glyph outlines are quadratic"),
                Command::Close => {
                    edges.push((current, start));
                    current = start;
                }
            }
        }
        let rows = self.height * SUBSAMPLES;
        for row in 0..rows {
            let sy = (row as f32 + 0.5) / SUBSAMPLES as f32;
            let mut crossings: Vec<(f32, i32)> = edges
                .iter()
                .filter_map(|&((x0, y0), (x1, y1))| {
                    if (y0 <= sy && y1 > sy) || (y1 <= sy && y0 > sy) {
                        let t = (sy - y0) / (y1 - y0);
                        Some((x0 + t * (x1 - x0), if y1 > y0 { 1 } else { -1 }))
                    } else {
                        None
                    }
                })
                .collect();
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            for pair in crossings.windows(2) {
                winding += pair[0].1;
                if winding != 0 {
                    self.span(row / SUBSAMPLES, pair[0].0, pair[1].0);
                }
            }
        }
    }

    fn span(&mut self, y: usize, from: f32, to: f32) {
        let weight = 1.0 / SUBSAMPLES as f32;
        let from = from.max(0.0);
        let to = to.min(self.width as f32);
        if to <= from {
            return;
        }
        let first = from.floor() as usize;
        let last = (to.ceil() as usize).min(self.width);
        for x in first..last {
            let left = from.max(x as f32);
            let right = to.min(x as f32 + 1.0);
            if right > left {
                let cell = &mut self.coverage[y * self.width + x];
                *cell = (*cell + (right - left) * weight).min(1.0);
            }
        }
    }

    /// An 8-bit grayscale PNG, black text on white.
    pub fn png(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity((self.width + 1) * self.height);
        for row in self.coverage.chunks(self.width) {
            raw.push(0);
            raw.extend(row.iter().map(|c| 255 - (c * 255.0).round() as u8));
        }
        let mut zlib = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
        for (index, block) in blocks.iter().enumerate() {
            zlib.push(u8::from(index + 1 == blocks.len()));
            let len = block.len() as u16;
            zlib.extend_from_slice(&len.to_le_bytes());
            zlib.extend_from_slice(&(!len).to_le_bytes());
            zlib.extend_from_slice(block);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for &byte in &raw {
            a = (a + u32::from(byte)) % 65521;
            b = (b + a) % 65521;
        }
        zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());

        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(self.width as u32).to_be_bytes());
        ihdr.extend_from_slice(&(self.height as u32).to_be_bytes());
        ihdr.extend_from_slice(&[8, 0, 0, 0, 0]);
        chunk(&mut png, b"IHDR", &ihdr);
        chunk(&mut png, b"IDAT", &zlib);
        chunk(&mut png, b"IEND", &[]);
        png
    }
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    let crc = crc32(&png[start..]);
    png.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

#[test]
fn crc_matches_the_png_check_value() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
}
