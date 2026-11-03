//! Shell-owned self-contained media admission, before a platform decoder.
//! No MIME/extension guess, filesystem access, network, pixels or Core input.
#![forbid(unsafe_code)]

use std::io;
mod flac;
mod mpeg_audio;

pub const MAX_METADATA: usize = 16 * 1024 * 1024;
pub const MAX_BOXES: usize = 65_536;
pub const MAX_SNAPSHOT: usize = MAX_METADATA + MAX_BOXES * 12 + 16;
const MAX_DEPTH: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Mp4Video,
    Mp4Audio,
    QuickTime,
    Wave,
    MpegAudio,
    Flac,
}
impl Format {
    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Mp4Video => "video/mp4",
            Self::Mp4Audio => "audio/mp4",
            Self::QuickTime => "video/quicktime",
            Self::Wave => "audio/wav",
            Self::MpegAudio => "audio/mpeg",
            Self::Flac => "audio/flac",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admission {
    pub format: Format,
    pub start: u64,
    pub end: u64,
    pub prefix: Vec<u8>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(pub &'static str);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;
type Tag = [u8; 4];

struct Reader<F> {
    source: F,
    size: u64,
    bytes: usize,
    boxes: usize,
}
impl<F: FnMut(u64, &mut [u8]) -> io::Result<usize>> Reader<F> {
    fn read(&mut self, at: u64, out: &mut [u8]) -> Result<()> {
        let end = at.checked_add(out.len() as u64).ok_or(Error("media offset overflow"))?;
        if end > self.size {
            return Err(Error("media metadata exceeds source"));
        }
        self.bytes = self.bytes.checked_add(out.len()).ok_or(Error("media metadata budget"))?;
        if self.bytes > MAX_METADATA {
            return Err(Error("media metadata budget"));
        }
        let mut done = 0;
        while done < out.len() {
            let count = (self.source)(at + done as u64, &mut out[done..])
                .map_err(|_| Error("media source changed or unavailable"))?;
            if count == 0 || count > out.len() - done {
                return Err(Error("short media metadata"));
            }
            done += count;
        }
        Ok(())
    }
    fn fixed<const N: usize>(&mut self, at: u64) -> Result<[u8; N]> {
        let mut out = [0; N];
        self.read(at, &mut out)?;
        Ok(out)
    }
    fn vector(&mut self, at: u64, len: u64, max: usize) -> Result<Vec<u8>> {
        let len = usize::try_from(len).map_err(|_| Error("media metadata size"))?;
        if len > max {
            return Err(Error("unsupported media metadata size"));
        }
        let mut out = vec![0; len];
        self.read(at, &mut out)?;
        Ok(out)
    }
    fn atom(&mut self, at: u64, end: u64) -> Result<Atom> {
        self.boxes += 1;
        if self.boxes > MAX_BOXES {
            return Err(Error("media box count"));
        }
        if end.saturating_sub(at) < 8 {
            return Err(Error("trailing media bytes"));
        }
        let h = self.fixed::<8>(at)?;
        let tag = h[4..8].try_into().map_err(|_| Error("media tag"))?;
        let mut size = u64::from(be32(&h));
        let mut header = 8;
        if size == 1 {
            size = u64::from_be_bytes(self.fixed::<8>(at + 8)?);
            header = 16;
        }
        if size == 0 {
            if tag != *b"mdat" {
                return Err(Error("unbounded non-media atom"));
            }
            size = end - at;
        }
        if size < header {
            return Err(Error("invalid media atom size"));
        }
        let next = at.checked_add(size).ok_or(Error("media atom overflow"))?;
        if next > end {
            return Err(Error("media atom exceeds parent"));
        }
        Ok(Atom { tag, start: at, payload: at + header, end: next })
    }
    fn full_zero(&mut self, atom: Atom) -> Result<u64> {
        if atom.end - atom.payload < 4 || self.fixed::<4>(atom.payload)? != [0; 4] {
            return Err(Error("unsupported media version or flags"));
        }
        Ok(atom.payload + 4)
    }
    fn ftyp(&mut self, atom: Atom) -> Result<bool> {
        let b = self.vector(atom.payload, atom.end - atom.payload, 4096)?;
        if b.len() < 8 || b.len() % 4 != 0 {
            return Err(Error("invalid media brands"));
        }
        let allowed = |tag: &[u8]| {
            matches!(
                tag,
                b"isom"
                    | b"iso2"
                    | b"iso3"
                    | b"iso4"
                    | b"iso5"
                    | b"iso6"
                    | b"mp41"
                    | b"mp42"
                    | b"avc1"
                    | b"hvc1"
                    | b"M4A "
                    | b"M4V "
                    | b"qt  "
            )
        };
        if !allowed(&b[..4]) || b[8..].chunks_exact(4).any(|tag| !allowed(tag)) {
            return Err(Error("unsupported media brand"));
        }
        Ok(&b[..4] == b"qt  ")
    }
    fn dref(&mut self, atom: Atom, track: &mut Track) -> Result<()> {
        if track.dref {
            return Err(Error("duplicate media data references"));
        }
        let at = self.full_zero(atom)?;
        if self.fixed::<4>(at)? != 1u32.to_be_bytes() {
            return Err(Error("unsupported media data reference count"));
        }
        let entry = self.atom(at + 4, atom.end)?;
        // A self-contained QuickTime alias has no alias record. Any URL,
        // alias/URN payload or other flag is rejected before the decoder.
        if !matches!(&entry.tag, b"url " | b"alis")
            || entry.end != atom.end
            || entry.end - entry.payload != 4
            || self.fixed::<4>(entry.payload)? != [0, 0, 0, 1]
        {
            return Err(Error("external media data reference"));
        }
        track.dref = true;
        Ok(())
    }
    fn stsd(&mut self, atom: Atom, track: &mut Track, depth: usize) -> Result<()> {
        if track.stsd {
            return Err(Error("duplicate media sample descriptions"));
        }
        let at = self.full_zero(atom)?;
        let count = be32(&self.fixed::<4>(at)?);
        if count == 0 || count as usize > MAX_BOXES {
            return Err(Error("media sample description count"));
        }
        let mut at = at + 4;
        for _ in 0..count {
            let entry = self.atom(at, atom.end)?;
            let prefix = self.fixed::<8>(entry.payload)?;
            if prefix[..6] != [0; 6] || prefix[6..8] != [0, 1] {
                return Err(Error("media sample references another data source"));
            }
            let (header, context) = match &entry.tag {
                b"avc1" | b"avc3" | b"hvc1" | b"hev1" | b"BGRA" | b"raw " => {
                    track.video_entry = true;
                    (78, Context::Video)
                }
                b"mp4a" => {
                    track.audio_entry = true;
                    if self.fixed::<2>(entry.payload + 8)? != [0, 0] {
                        return Err(Error("unsupported audio sample description version"));
                    }
                    (28, Context::Audio)
                }
                _ => return Err(Error("unsupported media codec description")),
            };
            let children = entry.payload.checked_add(header).ok_or(Error("media sample overflow"))?;
            if children > entry.end {
                return Err(Error("short media sample description"));
            }
            self.walk(children, entry.end, context, track, depth + 1)?;
            at = entry.end;
        }
        if at != atom.end {
            return Err(Error("trailing media sample descriptions"));
        }
        track.stsd = true;
        Ok(())
    }
    fn esds(&mut self, atom: Atom) -> Result<()> {
        let at = self.full_zero(atom)?;
        let b = self.vector(at, atom.end - at, 64 * 1024)?;
        let (tag, es, rest) = descriptor(&b)?;
        if tag != 3 || !rest.is_empty() || es.len() < 3 || es[2] & 0xe0 != 0 {
            return Err(Error("external or unsupported elementary stream descriptor"));
        }
        let mut at = &es[3..];
        let mut decoder = false;
        let mut sl = false;
        while !at.is_empty() {
            let (tag, payload, rest) = descriptor(at)?;
            at = rest;
            match tag {
                4 if !decoder => {
                    if payload.len() < 13 || payload[0] != 0x40 || payload[1] != 0x15 {
                        return Err(Error("unsupported elementary stream codec"));
                    }
                    let (tag, config, tail) = descriptor(&payload[13..])?;
                    if tag != 5 || config.is_empty() || !tail.is_empty() {
                        return Err(Error("unsupported audio configuration"));
                    }
                    decoder = true;
                }
                6 if !sl && payload == [2] => sl = true,
                _ => return Err(Error("unsupported elementary stream descriptor")),
            }
        }
        if !decoder || !sl {
            return Err(Error("incomplete audio descriptors"));
        }
        Ok(())
    }
    fn passive(&mut self, atom: Atom) -> Result<()> {
        let len = atom.end - atom.payload;
        if len < 4 {
            return Err(Error("short media field"));
        }
        let h = self.fixed::<4>(atom.payload)?;
        let version = h[0];
        if h[1..] != [0, 0, 0] && !(atom.tag == *b"vmhd" && h == [0, 0, 0, 1]) {
            return Err(Error("unsupported media field flags"));
        }
        let fixed = match &atom.tag {
            b"mvhd" => Some(if version == 0 {
                100
            } else if version == 1 {
                112
            } else {
                0
            }),
            b"mdhd" => Some(if version == 0 {
                24
            } else if version == 1 {
                36
            } else {
                0
            }),
            b"vmhd" => Some(if version == 0 { 12 } else { 0 }),
            b"smhd" => Some(if version == 0 { 8 } else { 0 }),
            b"clef" | b"prof" | b"enof" => Some(if version == 0 { 12 } else { 0 }),
            _ => None,
        };
        if let Some(expected) = fixed {
            return if expected != 0 && len == expected {
                Ok(())
            } else {
                Err(Error("invalid media fixed field extent"))
            };
        }
        if atom.tag == *b"sdtp" {
            return if version == 0 {
                Ok(())
            } else {
                Err(Error("unsupported media dependency table version"))
            };
        }
        if len < 8 {
            return Err(Error("short media sample table"));
        }
        let count = u64::from(be32(&self.fixed::<4>(atom.payload + 4)?));
        let stride = match &atom.tag {
            b"elst" if version <= 1 => {
                if version == 0 {
                    12
                } else {
                    20
                }
            }
            b"ctts" if version <= 1 => 8,
            b"stts" if version == 0 => 8,
            b"stss" | b"stco" if version == 0 => 4,
            b"stsc" if version == 0 => 12,
            b"co64" if version == 0 => 8,
            b"stsz" if version == 0 && len >= 12 => {
                let samples = u64::from(be32(&self.fixed::<4>(atom.payload + 8)?));
                let expected = if count == 0 { 12 + samples * 4 } else { 12 };
                return if len == expected { Ok(()) } else { Err(Error("invalid media size table")) };
            }
            _ => return Err(Error("unsupported media sample table version")),
        };
        if len != 8 + count * stride {
            return Err(Error("invalid media sample table extent"));
        }
        Ok(())
    }
    fn walk(
        &mut self,
        mut at: u64,
        end: u64,
        context: Context,
        track: &mut Track,
        depth: usize,
    ) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(Error("media metadata nesting"));
        }
        while at < end {
            if matches!(context, Context::Video | Context::Audio)
                && end - at == 4
                && self.fixed::<4>(at)? == [0; 4]
            {
                return Ok(());
            }
            let a = self.atom(at, end)?;
            at = a.end;
            let next = match (context, &a.tag) {
                (Context::Movie, b"mvhd")
                | (Context::Edit, b"elst")
                | (Context::Media, b"mdhd")
                | (Context::Minf, b"vmhd" | b"smhd")
                | (
                    Context::Samples,
                    b"stts" | b"ctts" | b"stss" | b"stsc" | b"stsz" | b"stco" | b"co64" | b"sdtp",
                )
                | (Context::Aperture, b"clef" | b"prof" | b"enof") => {
                    self.passive(a)?;
                    None
                }
                (Context::Track, b"tkhd") => {
                    let h = self.fixed::<4>(a.payload)?;
                    let len = a.end - a.payload;
                    if h[1] != 0
                        || h[2] != 0
                        || h[3] & !(if track.quicktime { 15 } else { 7 }) != 0
                        || !(h[0] == 0 && len == 84 || h[0] == 1 && len == 96)
                    {
                        return Err(Error("unsupported track header"));
                    }
                    None
                }
                (Context::Movie, b"trak") => {
                    let mut child = Track { quicktime: track.quicktime, ..Track::default() };
                    self.walk(a.payload, a.end, Context::Track, &mut child, depth + 1)?;
                    if !child.dref
                        || !child.stsd
                        || child.handler.is_none()
                        || child.video_entry == child.audio_entry
                        || child.handler == Some(*b"vide") && !child.video_entry
                        || child.handler == Some(*b"soun") && !child.audio_entry
                    {
                        return Err(Error("incomplete self-contained audiovisual track"));
                    }
                    track.tracks += 1;
                    track.video_entry |= child.video_entry;
                    track.audio_entry |= child.audio_entry;
                    None
                }
                (Context::Track, b"mdia") => Some(Context::Media),
                (Context::Track, b"edts") => Some(Context::Edit),
                (Context::Track, b"tapt") => Some(Context::Aperture),
                (Context::Media, b"minf") => Some(Context::Minf),
                (Context::Minf, b"dinf") => Some(Context::Data),
                (Context::Minf, b"stbl") => Some(Context::Samples),
                (Context::Media, b"hdlr") => {
                    if a.end - a.payload < 24 {
                        return Err(Error("short media handler"));
                    }
                    let h = self.fixed::<12>(a.payload)?;
                    let handler: Tag = h[8..12].try_into().map_err(|_| Error("media handler"))?;
                    if h[..4] != [0; 4]
                        || !matches!(&handler, b"vide" | b"soun")
                        || track.handler.replace(handler).is_some()
                    {
                        return Err(Error("unsupported or duplicate media handler"));
                    }
                    None
                }
                (Context::Minf, b"hdlr") => {
                    if a.end - a.payload < 24 {
                        return Err(Error("short media data handler"));
                    }
                    let h = self.fixed::<12>(a.payload)?;
                    if h[..4] != [0; 4] || !matches!(&h[8..12], b"alis" | b"url ") {
                        return Err(Error("unsupported media data handler"));
                    }
                    None
                }
                (Context::Data, b"dref") => {
                    self.dref(a, track)?;
                    None
                }
                (Context::Samples, b"stsd") => {
                    self.stsd(a, track, depth)?;
                    None
                }
                (Context::Video, b"avcC") if a.end - a.payload >= 7 => None,
                (Context::Video, b"hvcC") if a.end - a.payload >= 23 => None,
                (Context::Video, b"pasp") if a.end - a.payload == 8 => None,
                (Context::Video, b"btrt") if a.end - a.payload == 12 => None,
                (Context::Video, b"clap") if a.end - a.payload == 32 => None,
                (Context::Video, b"fiel" | b"chrm") if a.end - a.payload == 2 => None,
                (Context::Video, b"gama" | b"rowb") if a.end - a.payload == 4 => None,
                (Context::Video, b"colr") => {
                    let color = self.fixed::<4>(a.payload)?;
                    if !(color == *b"nclc" && a.end - a.payload == 10
                        || color == *b"nclx" && a.end - a.payload == 11)
                    {
                        return Err(Error("unsupported media color profile"));
                    }
                    None
                }
                (Context::Audio, b"esds") => {
                    self.esds(a)?;
                    None
                }
                (Context::Audio, b"btrt") if a.end - a.payload == 12 => None,
                (_, b"free" | b"skip") => None,
                _ => return Err(Error("unsupported or referential media atom")),
            };
            if let Some(next) = next {
                self.walk(a.payload, a.end, next, track, depth + 1)?;
            }
        }
        Ok(())
    }
    fn wave(&mut self) -> Result<Admission> {
        let h = self.fixed::<12>(0)?;
        if &h[..4] != b"RIFF" || &h[8..] != b"WAVE" || u64::from(le32(&h[4..])) + 8 != self.size {
            return Err(Error("unsupported or non-self-contained WAVE"));
        }
        let mut at = 12;
        let mut format = false;
        let mut data = false;
        while at < self.size {
            self.boxes += 1;
            if self.boxes > MAX_BOXES {
                return Err(Error("media chunk count"));
            }
            let h = self.fixed::<8>(at)?;
            let size = u64::from(le32(&h[4..]));
            let payload = at + 8;
            at = payload
                .checked_add(size)
                .and_then(|n| n.checked_add(size % 2))
                .ok_or(Error("WAVE extent overflow"))?;
            if at > self.size {
                return Err(Error("WAVE chunk exceeds source"));
            }
            match &h[..4] {
                b"fmt " if !format => {
                    let b = self.vector(payload, size, 40)?;
                    if b.len() != 16 && b.len() != 18 {
                        return Err(Error("unsupported WAVE format extension"));
                    }
                    let code = u16::from_le_bytes([b[0], b[1]]);
                    if !matches!(code, 1 | 3) || b.len() == 18 && b[16..] != [0, 0] {
                        return Err(Error("unsupported WAVE codec"));
                    }
                    format = true;
                }
                b"data" if !data && format => data = size != 0,
                b"JUNK" | b"PAD " | b"fact" => {}
                _ => return Err(Error("unsupported or referential WAVE chunk")),
            }
        }
        if !format || !data {
            return Err(Error("incomplete WAVE source"));
        }
        Ok(Admission { format: Format::Wave, start: 0, end: self.size, prefix: Vec::new() })
    }
}

#[derive(Clone, Copy)]
struct Atom {
    tag: Tag,
    start: u64,
    payload: u64,
    end: u64,
}
#[derive(Clone, Copy)]
enum Context {
    Movie,
    Track,
    Edit,
    Aperture,
    Media,
    Minf,
    Data,
    Samples,
    Video,
    Audio,
}
#[derive(Default)]
struct Track {
    quicktime: bool,
    dref: bool,
    stsd: bool,
    handler: Option<Tag>,
    video_entry: bool,
    audio_entry: bool,
    tracks: usize,
}
fn be32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
fn le32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
fn descriptor(bytes: &[u8]) -> Result<(u8, &[u8], &[u8])> {
    let (&tag, bytes) = bytes.split_first().ok_or(Error("short media descriptor"))?;
    let mut size = 0usize;
    for i in 0..4 {
        let b = *bytes.get(i).ok_or(Error("short media descriptor length"))?;
        size = size
            .checked_mul(128)
            .and_then(|n| n.checked_add(usize::from(b & 127)))
            .ok_or(Error("media descriptor overflow"))?;
        if b & 128 == 0 {
            let rest = &bytes[i + 1..];
            return Ok((
                tag,
                rest.get(..size).ok_or(Error("short media descriptor payload"))?,
                &rest[size..],
            ));
        }
    }
    Err(Error("media descriptor length overflow"))
}

/// Reads only format metadata through an already-owned immutable source.
pub fn inspect(size: u64, source: impl FnMut(u64, &mut [u8]) -> io::Result<usize>) -> Result<Admission> {
    let mut r = Reader { source, size, bytes: 0, boxes: 0 };
    if size < 12 {
        return Err(Error("short media source"));
    }
    let first = r.fixed::<4>(0)?;
    if first == *b"RIFF" {
        return r.wave();
    }
    if first == *b"fLaC" {
        return flac::inspect(&mut r);
    }
    if &first[..3] == b"ID3" || first[0] == 255 && first[1] & 0xe0 == 0xe0 {
        let window = mpeg_audio::inspect(size, &mut r.source)?;
        return Ok(Admission {
            format: Format::MpegAudio,
            start: window.start,
            end: window.end,
            prefix: Vec::new(),
        });
    }
    let mut at = 0;
    let mut movie = false;
    let mut data = false;
    let mut quicktime = false;
    let mut tracks = Track::default();
    while at < size {
        let a = r.atom(at, size)?;
        at = a.end;
        match &a.tag {
            b"ftyp" if a.start == 0 => quicktime = r.ftyp(a)?,
            b"moov" if !movie && a.start != 0 => {
                if a.end - a.payload > MAX_METADATA as u64 {
                    return Err(Error("unsupported media metadata size"));
                }
                tracks.quicktime = quicktime;
                r.walk(a.payload, a.end, Context::Movie, &mut tracks, 0)?;
                movie = true;
            }
            b"mdat" if a.start != 0 => data |= a.end > a.payload,
            b"free" | b"skip" if a.start != 0 => {}
            b"wide" if a.start != 0 && a.end - a.payload == 0 => {}
            _ => return Err(Error("unsupported or referential media container")),
        }
    }
    if !movie || !data || tracks.tracks == 0 {
        return Err(Error("incomplete media container"));
    }
    Ok(Admission {
        format: if quicktime {
            Format::QuickTime
        } else if tracks.video_entry {
            Format::Mp4Video
        } else {
            Format::Mp4Audio
        },
        start: 0,
        end: size,
        prefix: Vec::new(),
    })
}

/// Metadata-only Web bridge. DSM1: size + count + sorted positioned spans.
/// DSM2: the same small envelope spans followed by packed MPEG header/side
/// records (six bytes each). Both share the existing total metadata budget;
/// no encoded media payload or Core/renderer pixels enter either snapshot.
pub fn inspect_snapshot(snapshot: &[u8]) -> Result<Admission> {
    if snapshot.len() < 16 || snapshot.len() > MAX_SNAPSHOT || !matches!(&snapshot[..4], b"DSM1" | b"DSM2") {
        return Err(Error("invalid media metadata snapshot"));
    }
    let size = u64::from_le_bytes(snapshot[4..12].try_into().map_err(|_| Error("media source size"))?);
    let count = le32(&snapshot[12..16]) as usize;
    if count > MAX_BOXES {
        return Err(Error("media metadata span count"));
    }
    let mut ranges = Vec::with_capacity(count);
    let mut at = 16usize;
    let mut previous = 0u64;
    let mut total = 0usize;
    for _ in 0..count {
        let h = snapshot.get(at..at + 12).ok_or(Error("short media metadata span"))?;
        at += 12;
        let offset = u64::from_le_bytes(h[..8].try_into().map_err(|_| Error("media span offset"))?);
        let len = le32(&h[8..]) as usize;
        let end_at = at.checked_add(len).ok_or(Error("media metadata byte overflow"))?;
        let bytes = snapshot.get(at..end_at).ok_or(Error("short media metadata bytes"))?;
        at = end_at;
        let end = offset.checked_add(len as u64).ok_or(Error("media metadata span overflow"))?;
        if len == 0 || offset < previous || end > size {
            return Err(Error("overlapping or foreign media metadata span"));
        }
        previous = end;
        total += len;
        if total > MAX_METADATA {
            return Err(Error("media metadata budget"));
        }
        ranges.push((offset, bytes));
    }
    let packed = &snapshot[at..];
    let mpeg = &snapshot[..4] == b"DSM2";
    if !mpeg && !packed.is_empty() {
        return Err(Error("trailing media metadata snapshot"));
    }
    if mpeg && total.checked_add(packed.len()).is_none_or(|bytes| bytes > MAX_METADATA) {
        return Err(Error("media metadata budget"));
    }
    let source = |offset: u64, out: &mut [u8]| {
        let index = ranges.partition_point(|(start, _)| *start <= offset);
        let (start, bytes) = index
            .checked_sub(1)
            .and_then(|i| ranges.get(i))
            .ok_or_else(|| io::Error::other("metadata range missing"))?;
        let at = usize::try_from(offset - *start).map_err(|_| io::Error::other("metadata offset"))?;
        let available = bytes.get(at..).ok_or_else(|| io::Error::other("metadata range missing"))?;
        let len = out.len().min(available.len());
        out[..len].copy_from_slice(&available[..len]);
        Ok(len)
    };
    if mpeg {
        let window = mpeg_audio::inspect_packed(size, source, packed)?;
        Ok(Admission { format: Format::MpegAudio, start: window.start, end: window.end, prefix: Vec::new() })
    } else {
        inspect(size, source)
    }
}
