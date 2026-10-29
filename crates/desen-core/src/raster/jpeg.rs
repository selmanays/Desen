//! 8-bit baseline/progressive Huffman JPEG (ITU T.81 B/C/F/G).
//! Coefficients persist across progressive scans; output uses bounded block rows.
use super::{Allocation, DecodeError, Memory, Pixels};
const ZIG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7,
    14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39,
    46, 53, 60, 61, 54, 47, 55, 62, 63,
];
fn be16(data: &[u8]) -> Result<usize, DecodeError> {
    Ok(usize::from(u16::from_be_bytes(
        data.get(..2).ok_or(DecodeError::Malformed)?.try_into().map_err(|_| DecodeError::Malformed)?,
    )))
}
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    value: u8,
    left: u8,
}
impl Bits<'_> {
    fn bit(&mut self) -> Result<u32, DecodeError> {
        if self.left == 0 {
            self.value = *self.data.get(self.at).ok_or(DecodeError::Malformed)?;
            self.at += 1;
            if self.value == 255 {
                if self.data.get(self.at) != Some(&0) {
                    return Err(DecodeError::Malformed);
                }
                self.at += 1;
            }
            self.left = 8;
        }
        self.left -= 1;
        Ok(u32::from((self.value >> self.left) & 1))
    }
    fn take(&mut self, count: usize) -> Result<u32, DecodeError> {
        let mut out = 0;
        for _ in 0..count {
            out = (out << 1) | self.bit()?;
        }
        Ok(out)
    }
    fn align(&mut self) -> Result<(), DecodeError> {
        let mask = (1u16 << self.left) - 1;
        if u16::from(self.value) & mask != mask {
            return Err(DecodeError::Malformed);
        }
        self.left = 0;
        Ok(())
    }
    fn restart(&mut self, number: u8) -> Result<(), DecodeError> {
        self.align()?;
        if self.data.get(self.at) != Some(&255) {
            return Err(DecodeError::Malformed);
        }
        while self.data.get(self.at) == Some(&255) {
            self.at += 1;
        }
        if self.data.get(self.at) != Some(&(0xd0 + number)) {
            return Err(DecodeError::Malformed);
        }
        self.at += 1;
        Ok(())
    }
}
struct Huffman {
    counts: [usize; 17],
    symbols: Vec<u8>,
    _allocation: Allocation,
}
impl Huffman {
    fn parse(counts: &[u8], symbols: &[u8], memory: &Memory) -> Result<Self, DecodeError> {
        if counts.len() != 16 {
            return Err(DecodeError::Malformed);
        }
        let mut table = [0usize; 17];
        let mut left = 1isize;
        for (i, &count) in counts.iter().enumerate() {
            table[i + 1] = usize::from(count);
            left = left * 2 - isize::from(count);
            if left < 0 {
                return Err(DecodeError::Malformed);
            }
        }
        if table.iter().sum::<usize>() != symbols.len()
            || symbols.is_empty()
            || symbols.len() > 256
            || left == 0
        {
            return Err(DecodeError::Malformed);
        }
        let symbols = symbols.to_vec();
        let allocation = memory.own(symbols.capacity());
        Ok(Self { counts: table, symbols, _allocation: allocation })
    }
    fn symbol(&self, bits: &mut Bits<'_>) -> Result<usize, DecodeError> {
        let (mut code, mut first, mut index) = (0usize, 0usize, 0usize);
        for length in 1..17 {
            code = (code << 1) | bits.bit()? as usize;
            let count = self.counts[length];
            if code >= first && code < first + count {
                return self
                    .symbols
                    .get(index + code - first)
                    .map(|v| usize::from(*v))
                    .ok_or(DecodeError::Malformed);
            }
            index += count;
            first = (first + count) << 1;
        }
        Err(DecodeError::Malformed)
    }
}
fn extend(bits: &mut Bits<'_>, count: usize) -> Result<i32, DecodeError> {
    if count == 0 {
        return Ok(0);
    }
    if count > 11 {
        return Err(DecodeError::Malformed);
    }
    let v = bits.take(count)? as i32;
    Ok(if v < (1i32 << (count - 1)) { v + 1 - (1i32 << count) } else { v })
}
struct Component {
    id: u8,
    h: usize,
    v: usize,
    q: usize,
    stride: usize,
    rows: usize,
    actual_x: usize,
    actual_y: usize,
    blocks: Vec<[i16; 64]>,
    _allocation: Allocation,
    quant: Option<[u16; 64]>,
    bits: [i8; 64],
}
struct Image {
    width: usize,
    height: usize,
    max_h: usize,
    max_v: usize,
    mcus_x: usize,
    mcus_y: usize,
    progressive: bool,
    components: Vec<Component>,
    _allocation: Allocation,
}
impl Image {
    fn parse(data: &[u8], progressive: bool, memory: &Memory) -> Result<Self, DecodeError> {
        if data.len() < 6 || data[0] != 8 {
            return Err(DecodeError::Unsupported);
        }
        let height = be16(&data[1..])?;
        let width = be16(&data[3..])?;
        let count = usize::from(data[5]);
        if count != 1 && count != 3 {
            return Err(DecodeError::Unsupported);
        }
        if data.len() != 6 + count * 3 || width == 0 || height == 0 {
            return Err(DecodeError::Malformed);
        }
        if width > 16384 || height > 16384 || width.checked_mul(height).is_none_or(|n| n > 67108864) {
            return Err(DecodeError::Limit);
        }
        let (mut max_h, mut max_v, mut total) = (0usize, 0usize, 0usize);
        let mut components: Vec<Component> = Vec::new();
        for part in data[6..].chunks_exact(3) {
            let (h, v) = (usize::from(part[1] >> 4), usize::from(part[1] & 15));
            let q = usize::from(part[2]);
            if h == 0 || h > 4 || v == 0 || v > 4 || q > 3 || components.iter().any(|c| c.id == part[0]) {
                return Err(DecodeError::Malformed);
            }
            max_h = max_h.max(h);
            max_v = max_v.max(v);
            total += h * v;
            components.push(Component {
                id: part[0],
                h,
                v,
                q,
                stride: 0,
                rows: 0,
                actual_x: 0,
                actual_y: 0,
                blocks: Vec::new(),
                _allocation: memory.own(0),
                quant: None,
                bits: [-1; 64],
            });
        }
        if total > 10 {
            return Err(DecodeError::Malformed);
        }
        let mcus_x = width.div_ceil(max_h * 8);
        let mcus_y = height.div_ceil(max_v * 8);
        for c in &mut components {
            c.stride = mcus_x * c.h;
            c.rows = mcus_y * c.v;
            c.actual_x = (width * c.h).div_ceil(max_h).div_ceil(8);
            c.actual_y = (height * c.v).div_ceil(max_v).div_ceil(8);
            let count = c.stride.checked_mul(c.rows).ok_or(DecodeError::Limit)?;
            c.blocks.try_reserve_exact(count).map_err(|_| DecodeError::Limit)?;
            c.blocks.resize(count, [0; 64]);
            c._allocation.resize(c.blocks.capacity() * std::mem::size_of::<[i16; 64]>());
        }
        let allocation = memory.own(components.capacity() * std::mem::size_of::<Component>());
        Ok(Self {
            width,
            height,
            max_h,
            max_v,
            mcus_x,
            mcus_y,
            progressive,
            components,
            _allocation: allocation,
        })
    }
}
fn put(value: i32) -> Result<i16, DecodeError> {
    i16::try_from(value).map_err(|_| DecodeError::Malformed)
}
fn refine(value: &mut i16, bits: &mut Bits<'_>, shift: usize) -> Result<(), DecodeError> {
    let bit = 1i32 << shift;
    if bits.bit()? != 0 && (i32::from(*value).abs() & bit) == 0 {
        *value = put(i32::from(*value) + if *value < 0 { -bit } else { bit })?;
    }
    Ok(())
}
struct Scan {
    components: Vec<(usize, usize, usize)>,
    ss: usize,
    se: usize,
    ah: usize,
    al: usize,
}
impl Scan {
    fn parse(data: &[u8], image: &Image) -> Result<Self, DecodeError> {
        let count = usize::from(*data.first().ok_or(DecodeError::Malformed)?);
        if count == 0 || count > image.components.len() || data.len() != 1 + count * 2 + 3 {
            return Err(DecodeError::Malformed);
        }
        let mut components = Vec::new();
        for part in data[1..1 + count * 2].chunks_exact(2) {
            let index =
                image.components.iter().position(|c| c.id == part[0]).ok_or(DecodeError::Malformed)?;
            if components.iter().any(|&(i, _, _)| i == index) {
                return Err(DecodeError::Malformed);
            }
            let (dc, ac) = (usize::from(part[1] >> 4), usize::from(part[1] & 15));
            if dc > 3 || ac > 3 {
                return Err(DecodeError::Malformed);
            }
            components.push((index, dc, ac));
        }
        let at = 1 + count * 2;
        let (ss, se, ah, al) = (
            usize::from(data[at]),
            usize::from(data[at + 1]),
            usize::from(data[at + 2] >> 4),
            usize::from(data[at + 2] & 15),
        );
        if image.progressive {
            if ss > se
                || se > 63
                || al > 13
                || ah > 13
                || (ss == 0 && se != 0)
                || (ss > 0 && count != 1)
                || (ah != 0 && ah != al + 1)
            {
                return Err(DecodeError::Malformed);
            }
        } else if ss != 0 || se != 63 || ah != 0 || al != 0 {
            return Err(DecodeError::Malformed);
        }
        for &(i, _, _) in &components {
            for k in ss..=se {
                if image.components[i].bits[k] != if ah == 0 { -1 } else { ah as i8 } {
                    return Err(DecodeError::Malformed);
                }
            }
        }
        Ok(Self { components, ss, se, ah, al })
    }
}
struct ScanTables<'a> {
    dc: Option<&'a Huffman>,
    ac: Option<&'a Huffman>,
}
fn decode_block(
    block: &mut [i16; 64],
    scan: &Scan,
    predictor: &mut i32,
    eob: &mut usize,
    tables: ScanTables<'_>,
    bits: &mut Bits<'_>,
    progressive: bool,
) -> Result<(), DecodeError> {
    let ScanTables { dc, ac } = tables;
    if scan.ss == 0 {
        if scan.ah == 0 {
            let category = dc.ok_or(DecodeError::Malformed)?.symbol(bits)?;
            if category > 11 {
                return Err(DecodeError::Malformed);
            }
            *predictor = predictor.checked_add(extend(bits, category)?).ok_or(DecodeError::Malformed)?;
            block[0] = put(predictor.checked_mul(1 << scan.al).ok_or(DecodeError::Malformed)?)?;
        } else if bits.bit()? != 0 {
            block[0] = put(i32::from(block[0]) | (1i32 << scan.al))?;
        }
        if progressive {
            return Ok(());
        }
    }
    let table = ac.ok_or(DecodeError::Malformed)?;
    let mut k = scan.ss.max(1);
    if scan.ah == 0 {
        if *eob > 0 {
            *eob -= 1;
            return Ok(());
        }
        while k <= scan.se {
            let rs = table.symbol(bits)?;
            let (run, size) = (rs >> 4, rs & 15);
            if size == 0 {
                if run == 15 {
                    k += 16;
                    if k > scan.se + 1 {
                        return Err(DecodeError::Malformed);
                    }
                    continue;
                }
                if progressive {
                    *eob = (1usize << run) + (bits.take(run)? as usize) - 1;
                } else if run != 0 {
                    return Err(DecodeError::Malformed);
                }
                break;
            }
            if size > 10 {
                return Err(DecodeError::Malformed);
            }
            k += run;
            if k > scan.se {
                return Err(DecodeError::Malformed);
            }
            block[ZIG[k]] =
                put(extend(bits, size)?.checked_mul(1 << scan.al).ok_or(DecodeError::Malformed)?)?;
            k += 1;
        }
    } else {
        if *eob == 0 {
            while k <= scan.se {
                let rs = table.symbol(bits)?;
                let (mut run, size) = (rs >> 4, rs & 15);
                let fresh = if size == 0 {
                    if run != 15 {
                        *eob = (1usize << run) + bits.take(run)? as usize;
                        break;
                    }
                    0
                } else {
                    if size != 1 {
                        return Err(DecodeError::Malformed);
                    }
                    if bits.bit()? != 0 { 1i32 << scan.al } else { -(1i32 << scan.al) }
                };
                while k <= scan.se {
                    let value = &mut block[ZIG[k]];
                    if *value != 0 {
                        refine(value, bits, scan.al)?;
                    } else if run == 0 {
                        break;
                    } else {
                        run -= 1;
                    }
                    k += 1;
                }
                if k > scan.se {
                    return Err(DecodeError::Malformed);
                }
                if fresh != 0 {
                    block[ZIG[k]] = put(fresh)?;
                }
                k += 1;
            }
        }
        if *eob > 0 {
            while k <= scan.se {
                let value = &mut block[ZIG[k]];
                if *value != 0 {
                    refine(value, bits, scan.al)?;
                }
                k += 1;
            }
            *eob -= 1;
        }
    }
    Ok(())
}
fn scan(
    image: &mut Image,
    scan: &Scan,
    dc: &[Option<Huffman>; 4],
    ac: &[Option<Huffman>; 4],
    quant: &[Option<[u16; 64]>; 4],
    data: &[u8],
    restart: usize,
) -> Result<usize, DecodeError> {
    let mut bits = Bits { data, at: 0, value: 0, left: 0 };
    let mut predictors = vec![0i32; image.components.len()];
    let (mut eob, mut rst) = (0usize, 0u8);
    for &(i, _, _) in &scan.components {
        let c = &mut image.components[i];
        if c.quant.is_none() {
            c.quant = Some(quant[c.q].ok_or(DecodeError::Malformed)?);
        }
    }
    let single = scan.components.len() == 1;
    let first = &image.components[scan.components[0].0];
    let (cols, rows) = if single { (first.actual_x, first.actual_y) } else { (image.mcus_x, image.mcus_y) };
    let progressive = image.progressive;
    for mcu in 0..cols * rows {
        if restart > 0 && mcu > 0 && mcu % restart == 0 {
            if eob != 0 {
                return Err(DecodeError::Malformed);
            }
            bits.restart(rst)?;
            rst = (rst + 1) % 8;
            predictors.fill(0);
        }
        for &(i, dt, at) in &scan.components {
            let c = &mut image.components[i];
            let (h, v) = if single { (1, 1) } else { (c.h, c.v) };
            for by in 0..v {
                for bx in 0..h {
                    let x = mcu % cols * h + bx;
                    let y = mcu / cols * v + by;
                    let block = c.blocks.get_mut(y * c.stride + x).ok_or(DecodeError::Malformed)?;
                    decode_block(
                        block,
                        scan,
                        &mut predictors[i],
                        &mut eob,
                        ScanTables { dc: dc[dt].as_ref(), ac: ac[at].as_ref() },
                        &mut bits,
                        progressive,
                    )?;
                }
            }
        }
    }
    if eob != 0 {
        return Err(DecodeError::Malformed);
    }
    bits.align()?;
    for &(i, _, _) in &scan.components {
        for k in scan.ss..=scan.se {
            image.components[i].bits[k] = scan.al as i8;
        }
    }
    Ok(bits.at)
}

fn marker(data: &[u8], at: &mut usize) -> Result<u8, DecodeError> {
    if data.get(*at) != Some(&255) {
        return Err(DecodeError::Malformed);
    }
    while data.get(*at) == Some(&255) {
        *at += 1;
    }
    let marker = *data.get(*at).ok_or(DecodeError::Malformed)?;
    *at += 1;
    if marker == 0 {
        return Err(DecodeError::Malformed);
    }
    Ok(marker)
}
fn segment<'a>(data: &'a [u8], at: &mut usize) -> Result<&'a [u8], DecodeError> {
    let length = be16(data.get(*at..).ok_or(DecodeError::Malformed)?)?;
    if length < 2 {
        return Err(DecodeError::Malformed);
    }
    let end = (*at).checked_add(length).ok_or(DecodeError::Malformed)?;
    let value = data.get(*at + 2..end).ok_or(DecodeError::Malformed)?;
    *at = end;
    Ok(value)
}
fn exif(data: &[u8]) -> Option<u8> {
    let data = data.strip_prefix(b"Exif\0\0")?;
    let little = match data.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let a: [u8; 2] = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little { u16::from_le_bytes(a) } else { u16::from_be_bytes(a) })
    };
    let u32_at = |at: usize| -> Option<u32> {
        let a: [u8; 4] = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if little { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) })
    };
    if u16_at(2)? != 42 {
        return None;
    }
    let ifd = u32_at(4)? as usize;
    let count = usize::from(u16_at(ifd)?);
    for i in 0..count {
        let at = ifd.checked_add(2)?.checked_add(i.checked_mul(12)?)?;
        if u16_at(at)? == 0x112 && u16_at(at + 2)? == 3 && u32_at(at + 4)? == 1 {
            let orientation = u16_at(at + 8)?;
            return (1..=8).contains(&orientation).then_some(orientation as u8);
        }
    }
    None
}
pub(super) fn decode(data: &[u8], key: [u8; 32], memory: &Memory) -> Result<Pixels, DecodeError> {
    let (image, orientation) = read(data, memory)?;
    render(&image, orientation, key, memory)
}
pub(super) fn inspect(data: &[u8], memory: &Memory) -> Result<(u32, u32), DecodeError> {
    let (image, orientation) = read(data, memory)?;
    Ok(if orientation >= 5 {
        (image.height as u32, image.width as u32)
    } else {
        (image.width as u32, image.height as u32)
    })
}
/// Find the actual DNL that terminates the first entropy-coded scan.
/// Stuffed FF bytes and restart markers are data, never guessed heights.
fn deferred_height(data: &[u8], mut at: usize) -> Result<usize, DecodeError> {
    loop {
        let byte = *data.get(at).ok_or(DecodeError::Malformed)?;
        at += 1;
        if byte != 255 {
            continue;
        }
        while data.get(at) == Some(&255) {
            at += 1;
        }
        let code = *data.get(at).ok_or(DecodeError::Malformed)?;
        at += 1;
        match code {
            0 | 0xd0..=0xd7 => continue,
            0xdc => {
                let value = segment(data, &mut at)?;
                if value.len() != 2 {
                    return Err(DecodeError::Malformed);
                }
                let height = be16(value)?;
                if height == 0 {
                    return Err(DecodeError::Malformed);
                }
                return Ok(height);
            }
            _ => return Err(DecodeError::Malformed),
        }
    }
}
fn read(data: &[u8], memory: &Memory) -> Result<(Image, u8), DecodeError> {
    if !data.starts_with(&[255, 216]) {
        return Err(DecodeError::Unsupported);
    }
    let mut at = 2usize;
    let mut image: Option<Image> = None;
    let mut quant: [Option<[u16; 64]>; 4] = [None; 4];
    let mut dc: [Option<Huffman>; 4] = std::array::from_fn(|_| None);
    let mut ac: [Option<Huffman>; 4] = std::array::from_fn(|_| None);
    let (mut restart, mut orientation, mut scans, mut adobe) = (0usize, 1u8, 0usize, None);
    let mut deferred: Option<(&[u8], bool)> = None;
    let (mut expects_dnl, mut seen_dnl) = (false, false);
    loop {
        let code = marker(data, &mut at)?;
        if expects_dnl && scans == 1 && !seen_dnl && code != 0xdc {
            return Err(DecodeError::Malformed);
        }
        if code == 0xd9 {
            let image = image.ok_or(DecodeError::Malformed)?;
            if scans == 0 || image.components.iter().any(|c| c.bits[0] < 0) || at != data.len() {
                return Err(DecodeError::Malformed);
            }
            if image.components.len() == 3 && adobe.is_some_and(|v| v != 1) {
                return Err(DecodeError::Unsupported);
            }
            return Ok((image, orientation));
        }
        let value = segment(data, &mut at)?;
        match code {
            0xc0 | 0xc2 => {
                if image.is_some() || deferred.is_some() {
                    return Err(DecodeError::Malformed);
                }
                if value.len() >= 3 && value[1] == 0 && value[2] == 0 {
                    deferred = Some((value, code == 0xc2));
                } else {
                    image = Some(Image::parse(value, code == 0xc2, memory)?);
                }
            }
            0xdb => {
                let mut cursor = 0;
                while cursor < value.len() {
                    let info = value[cursor];
                    cursor += 1;
                    let precision = info >> 4;
                    let table = usize::from(info & 15);
                    if precision > 1 || table > 3 {
                        return Err(DecodeError::Malformed);
                    }
                    let mut entries = [0u16; 64];
                    for &natural in &ZIG {
                        let n = if precision == 0 {
                            let n = usize::from(*value.get(cursor).ok_or(DecodeError::Malformed)?);
                            cursor += 1;
                            n
                        } else {
                            let n = be16(value.get(cursor..).ok_or(DecodeError::Malformed)?)?;
                            cursor += 2;
                            n
                        };
                        if n == 0 {
                            return Err(DecodeError::Malformed);
                        }
                        entries[natural] = n as u16;
                    }
                    quant[table] = Some(entries);
                }
            }
            0xc4 => {
                let mut cursor = 0;
                while cursor < value.len() {
                    let info = value[cursor];
                    cursor += 1;
                    let class = info >> 4;
                    let table = usize::from(info & 15);
                    if class > 1 || table > 3 {
                        return Err(DecodeError::Malformed);
                    }
                    let counts = value.get(cursor..cursor + 16).ok_or(DecodeError::Malformed)?;
                    cursor += 16;
                    let count = counts.iter().map(|v| usize::from(*v)).sum::<usize>();
                    let symbols = value.get(cursor..cursor + count).ok_or(DecodeError::Malformed)?;
                    cursor += count;
                    let huffman = Huffman::parse(counts, symbols, memory)?;
                    if class == 0 {
                        dc[table] = Some(huffman);
                    } else {
                        ac[table] = Some(huffman);
                    }
                }
            }
            0xdd => {
                if value.len() != 2 {
                    return Err(DecodeError::Malformed);
                }
                restart = be16(value)?;
            }
            0xda => {
                if image.is_none() {
                    let (header, progressive) = deferred.take().ok_or(DecodeError::Malformed)?;
                    let height = deferred_height(data, at)?;
                    let mut header = header.to_vec();
                    header
                        .get_mut(1..3)
                        .ok_or(DecodeError::Malformed)?
                        .copy_from_slice(&(height as u16).to_be_bytes());
                    image = Some(Image::parse(&header, progressive, memory)?);
                    expects_dnl = true;
                }
                let image = image.as_mut().ok_or(DecodeError::Malformed)?;
                let spec = Scan::parse(value, image)?;
                let consumed = scan(
                    image,
                    &spec,
                    &dc,
                    &ac,
                    &quant,
                    data.get(at..).ok_or(DecodeError::Malformed)?,
                    restart,
                )?;
                at = at.checked_add(consumed).ok_or(DecodeError::Malformed)?;
                scans += 1;
            }
            0xdc => {
                if scans != 1 || seen_dnl || value.len() != 2 {
                    return Err(DecodeError::Malformed);
                }
                let height = be16(value)?;
                if image.as_ref().is_none_or(|image| height != image.height) {
                    return Err(DecodeError::Malformed);
                }
                seen_dnl = true;
            }
            0xe1 => {
                if let Some(value) = exif(value) {
                    orientation = value;
                }
            }
            0xee => {
                if value.starts_with(b"Adobe") && value.len() >= 12 {
                    adobe = Some(value[11]);
                }
            }
            0xe0..=0xef | 0xfe => {}
            0xc1 | 0xc3 | 0xc5..=0xcf | 0xde | 0xdf => return Err(DecodeError::Unsupported),
            _ => return Err(DecodeError::Malformed),
        }
    }
}
struct Row {
    block_y: Option<usize>,
    samples: Vec<u8>,
    _allocation: Allocation,
}
fn row(component: &Component, cache: &mut Row, sample_y: usize) -> Result<(), DecodeError> {
    let block_y = sample_y / 8;
    if cache.block_y == Some(block_y) {
        return Ok(());
    }
    let stride = component.stride * 8;
    if cache.samples.is_empty() {
        let bytes = stride.checked_mul(16).ok_or(DecodeError::Limit)?;
        cache.samples.try_reserve_exact(bytes).map_err(|_| DecodeError::Limit)?;
        cache.samples.resize(bytes, 0);
        cache._allocation.resize(cache.samples.capacity());
    }
    let reuse = cache.block_y.is_some_and(|previous| previous + 1 == block_y);
    if reuse {
        cache.samples.copy_within(stride * 8..stride * 16, 0);
    }
    let quant = component.quant.as_ref().ok_or(DecodeError::Malformed)?;
    for offset in usize::from(reuse)..2 {
        if block_y + offset >= component.actual_y {
            continue;
        }
        for block_x in 0..component.stride {
            let block = component
                .blocks
                .get((block_y + offset) * component.stride + block_x)
                .ok_or(DecodeError::Malformed)?;
            let samples = idct(block, quant);
            for y in 0..8 {
                let at = (offset * 8 + y) * stride + block_x * 8;
                cache.samples[at..at + 8].copy_from_slice(&samples[y * 8..y * 8 + 8]);
            }
        }
    }
    cache.block_y = Some(block_y);
    Ok(())
}
fn render(image: &Image, orientation: u8, key: [u8; 32], memory: &Memory) -> Result<Pixels, DecodeError> {
    let rotated = orientation >= 5;
    let (width, height) = if rotated { (image.height, image.width) } else { (image.width, image.height) };
    let bytes = width.checked_mul(height).and_then(|n| n.checked_mul(4)).ok_or(DecodeError::Limit)?;
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(bytes).map_err(|_| DecodeError::Limit)?;
    pixels.resize(bytes, 0);
    let mut rows: Vec<Row> = image
        .components
        .iter()
        .map(|_| Row { block_y: None, samples: Vec::new(), _allocation: memory.own(0) })
        .collect();
    let _rows_allocation = memory.own(rows.capacity() * std::mem::size_of::<Row>());
    let allocation = memory.own(pixels.capacity());
    let byte = |n: f64| n.round().clamp(0.0, 255.0) as u8;
    for y in 0..image.height {
        for (c, cache) in image.components.iter().zip(&mut rows) {
            let sample_height = (image.height * c.v).div_ceil(image.max_v);
            let sy = ((y as f64 + 0.5) * c.v as f64 / image.max_v as f64 - 0.5)
                .clamp(0.0, (sample_height - 1) as f64);
            row(c, cache, sy.floor() as usize)?;
        }
        for x in 0..image.width {
            let mut channels = [0.0f64; 3];
            for (i, c) in image.components.iter().enumerate() {
                let sample_width = (image.width * c.h).div_ceil(image.max_h);
                let sample_height = (image.height * c.v).div_ceil(image.max_v);
                let sx = ((x as f64 + 0.5) * c.h as f64 / image.max_h as f64 - 0.5)
                    .clamp(0.0, (sample_width - 1) as f64);
                let sy = ((y as f64 + 0.5) * c.v as f64 / image.max_v as f64 - 0.5)
                    .clamp(0.0, (sample_height - 1) as f64);
                let (x0, y0) = (sx.floor() as usize, sy.floor() as usize);
                let (x1, y1) = ((x0 + 1).min(sample_width - 1), (y0 + 1).min(sample_height - 1));
                let base = rows[i].block_y.ok_or(DecodeError::Malformed)? * 8;
                let stride = c.stride * 8;
                let read = |px: usize, py: usize| -> Result<f64, DecodeError> {
                    rows[i]
                        .samples
                        .get((py - base) * stride + px)
                        .copied()
                        .map(f64::from)
                        .ok_or(DecodeError::Malformed)
                };
                let (fx, fy) = (sx - sx.floor(), sy - sy.floor());
                channels[i] = read(x0, y0)? * (1.0 - fx) * (1.0 - fy)
                    + read(x1, y0)? * fx * (1.0 - fy)
                    + read(x0, y1)? * (1.0 - fx) * fy
                    + read(x1, y1)? * fx * fy;
            }
            let rgb = if image.components.len() == 1 {
                [byte(channels[0]); 3]
            } else {
                let y = channels[0];
                let cb = channels[1] - 128.0;
                let cr = channels[2] - 128.0;
                [byte(y + 1.402 * cr), byte(y - 0.344136 * cb - 0.714136 * cr), byte(y + 1.772 * cb)]
            };
            let (dx, dy) = match orientation {
                2 => (image.width - 1 - x, y),
                3 => (image.width - 1 - x, image.height - 1 - y),
                4 => (x, image.height - 1 - y),
                5 => (y, x),
                6 => (image.height - 1 - y, x),
                7 => (image.height - 1 - y, image.width - 1 - x),
                8 => (y, image.width - 1 - x),
                _ => (x, y),
            };
            let dest = (dy * width + dx) * 4;
            pixels[dest..dest + 3].copy_from_slice(&rgb);
            pixels[dest + 3] = 255;
        }
    }
    Ok(Pixels { key, width: width as u32, height: height as u32, pixels, _allocation: allocation })
}
fn idct(block: &[i16; 64], quant: &[u16; 64]) -> [u8; 64] {
    if block[1..].iter().all(|v| *v == 0) {
        return [((f64::from(block[0]) * f64::from(quant[0])) / 8.0 + 128.0).round().clamp(0.0, 255.0) as u8;
            64];
    }
    let mut temp = [0.0f64; 64];
    let mut out = [0u8; 64];
    for v in 0..8 {
        for x in 0..8 {
            let mut sum = 0.0;
            for u in 0..8 {
                sum += f64::from(block[v * 8 + u]) * f64::from(quant[v * 8 + u]) * BASIS[x][u];
            }
            temp[v * 8 + x] = sum;
        }
    }
    for y in 0..8 {
        for x in 0..8 {
            let mut sum = 0.0;
            for v in 0..8 {
                sum += temp[v * 8 + x] * BASIS[y][v];
            }
            out[y * 8 + x] = (sum / 4.0 + 128.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

// Fixed source constants keep the IDCT independent of platform libm.
const BASIS: [[f64; 8]; 8] = [
    [
        0.7071067811865475,
        0.9807852804032304,
        0.9238795325112867,
        0.8314696123025452,
        std::f64::consts::FRAC_1_SQRT_2,
        0.5555702330196023,
        0.38268343236508984,
        0.19509032201612833,
    ],
    [
        0.7071067811865475,
        0.8314696123025452,
        0.38268343236508984,
        -0.1950903220161282,
        -0.7071067811865475,
        -0.9807852804032304,
        -0.9238795325112868,
        -0.5555702330196022,
    ],
    [
        0.7071067811865475,
        0.5555702330196023,
        -0.3826834323650897,
        -0.9807852804032304,
        -0.7071067811865477,
        0.1950903220161283,
        0.9238795325112865,
        0.8314696123025455,
    ],
    [
        0.7071067811865475,
        0.19509032201612833,
        -0.9238795325112867,
        -0.5555702330196022,
        0.7071067811865474,
        0.8314696123025455,
        -0.3826834323650899,
        -0.9807852804032307,
    ],
    [
        0.7071067811865475,
        -0.1950903220161282,
        -0.9238795325112868,
        0.5555702330196018,
        0.7071067811865477,
        -0.8314696123025451,
        -0.38268343236509056,
        0.9807852804032304,
    ],
    [
        0.7071067811865475,
        -0.555570233019602,
        -0.38268343236509034,
        0.9807852804032304,
        -0.7071067811865467,
        -0.19509032201612803,
        0.9238795325112867,
        -0.831469612302545,
    ],
    [
        0.7071067811865475,
        -0.8314696123025453,
        0.38268343236509,
        0.19509032201612878,
        -0.7071067811865472,
        0.9807852804032307,
        -0.9238795325112864,
        0.5555702330196015,
    ],
    [
        0.7071067811865475,
        -0.9807852804032304,
        0.9238795325112865,
        -0.8314696123025451,
        0.7071067811865466,
        -0.5555702330196015,
        0.38268343236508956,
        -0.19509032201612858,
    ],
];
