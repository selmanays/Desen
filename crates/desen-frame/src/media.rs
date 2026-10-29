//! Media requests in spec09 §5.7. Encoded bytes remain real File grants;
//! decoded video pixels belong only to the shell/renderer boundary.
use crate::File;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Audio,
}
#[derive(Debug, Clone, PartialEq)]
pub enum MediaSource {
    /// An actual opaque file capability already held by the shell.
    File(File),
    /// Core-owned immutable file content (for example a contract result)
    /// has real bytes but no shell reference; never invent an opaque id.
    Content {
        name: String,
        mime_type: String,
        bytes: Vec<u8>,
    },
    Url(String),
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaSettings {
    pub playing: bool,
    /// A seek only when Some; None lets native playback advance freely.
    pub time: Option<f64>,
    pub looping: bool,
    pub muted: bool,
    pub volume: f64,
    pub rate: f64,
}
impl MediaSettings {
    pub fn valid(&self) -> bool {
        self.time.is_none_or(|time| time.is_finite() && time >= 0.0)
            && self.volume.is_finite()
            && (0.0..=1.0).contains(&self.volume)
            && self.rate.is_finite()
            && (0.25..=4.0).contains(&self.rate)
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct MediaOpen {
    pub id: u64,
    pub kind: MediaKind,
    pub source: MediaSource,
    pub settings: MediaSettings,
}
