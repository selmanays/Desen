//! Actual AVFoundation video/audio ownership for the Frame media contract.
//! The shell polls native state at its real display/clock cadence. No pixels
//! go through core, and no desired state is reported as successful playback.
use super::{
    ffi,
    foundation::NSString,
    http::{DownloadPart, HttpClient},
    objc::{ClassRef, Error, Id, MainThread, Message, NSSize, autoreleasepool, bool_of, sel, send, to_bool},
};
use desen_frame::{DataPart, DataReply, MediaKind, MediaOpen, MediaSettings, MediaSource, ReplyValue};
use desen_shell_native::files::{Files, GrantReader};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
mod composition;
mod events;
mod loader;
mod pixels;
mod seek;
pub(crate) mod time;
pub use pixels::VideoFrame;
use seek::{CompletionState, Lifetime};
use time::CMTime;
type Obj = *mut ffi::Object;
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub status: &'static str,
    pub time_ms: Option<f64>,
    pub duration_ms: Option<f64>,
    pub natural_size: Option<[f64; 2]>,
}
impl Snapshot {
    fn reply(&self, id: u64) -> DataReply {
        let mut values = vec![
            ("status".into(), ReplyValue::Text(self.status.into())),
            ("duration".into(), self.duration_ms.map_or(ReplyValue::None, ReplyValue::Number)),
            (
                "natural-size".into(),
                self.natural_size.map_or(ReplyValue::None, |[width, height]| {
                    ReplyValue::Record(vec![
                        ("width".into(), ReplyValue::Number(width)),
                        ("height".into(), ReplyValue::Number(height)),
                    ])
                }),
            ),
        ];
        if let Some(time) = self.time_ms {
            values.push(("time".into(), ReplyValue::Number(time)));
        }
        DataReply { request: id, part: DataPart::Update { value: ReplyValue::Record(values) } }
    }
}
pub struct MediaReply {
    pub data: DataReply,
    lifetime: Arc<Lifetime>,
    revision: u64,
}
impl MediaReply {
    pub fn current(&self) -> bool {
        !self.lifetime.closed.load(Ordering::Acquire)
            && self.revision == self.lifetime.revision.load(Ordering::Acquire)
    }
}
#[derive(Default)]
pub struct Poll {
    pub data: Vec<MediaReply>,
    pub frames: Vec<VideoFrame>,
}
enum AssetOwner {
    Local(loader::LocalAsset),
    Downloaded { asset: Id<ffi::Object>, path: PathBuf },
}
impl AssetOwner {
    fn object(&self) -> Obj {
        match self {
            Self::Local(local) => local.asset.as_ptr(),
            Self::Downloaded { asset, .. } => asset.as_ptr(),
        }
    }
    fn failure(&self) -> bool {
        matches!(self,Self::Local(local)if local.failure().is_some())
    }
}
impl Drop for AssetOwner {
    fn drop(&mut self) {
        if let Self::Downloaded { asset, path } = self {
            // SAFETY: native pending reads stop before this actual downloaded file
            // owner deletes it. No permanent account/project data is involved.
            unsafe {
                send::<_, ()>(asset.as_ptr(), sel!(c"cancelLoading"), ());
            }
            let _ = std::fs::remove_file(path);
        }
    }
}
struct Player {
    player: Id<ffi::Object>,
    item: Id<ffi::Object>,
    output: Option<Id<ffi::Object>>,
    events: events::Events,
    source: AssetOwner,
    ready: bool,
    ended: bool,
    seek: Option<Arc<CompletionState>>,
    seek_revision: u64,
    attempted_play: bool,
    has_frame: bool,
    buffer_empty: Option<bool>,
    composition: Option<composition::Request>,
    video: bool,
}
impl Player {
    fn new(kind: MediaKind, source: AssetOwner, lifetime: Arc<Lifetime>) -> Result<Self, Error> {
        let item_class = ClassRef::get(c"AVPlayerItem")?;
        // SAFETY: factory methods return live autoreleased AVFoundation objects.
        let item: Id<ffi::Object> = unsafe {
            Id::retain(send(item_class.as_object(), sel!(c"playerItemWithAsset:"), (source.object(),)))
        }
        .ok_or(Error::Nil("AVPlayerItem"))?;
        let composition = if kind == MediaKind::Video {
            Some(composition::Request::start(source.object(), lifetime.clone())?)
        } else {
            None
        };
        let output = None;
        let player_class = ClassRef::get(c"AVPlayer")?;
        // SAFETY: AVPlayer playerWithPlayerItem: takes the retained AVPlayerItem and returns a +0 player; Id::retain
        // acquires its +1 within this main-thread native pool.
        let player: Id<ffi::Object> = unsafe {
            Id::retain(send(player_class.as_object(), sel!(c"playerWithPlayerItem:"), (item.as_ptr(),)))
        }
        .ok_or(Error::Nil("AVPlayer"))?;
        // SAFETY: Pause is the SDK's AVPlayerActionAtItemEnd value1; looping
        // is explicit and begins only after a real native item-end receipt.
        unsafe {
            send::<_, ()>(player.as_ptr(), sel!(c"setActionAtItemEnd:"), (1isize,));
        }
        if matches!(&source, AssetOwner::Local(_)) {
            // The SDK explicitly requires NO for client-supplied byte data;
            // the default network buffering prediction cannot model this grant.
            // SAFETY: the retained main-thread AVPlayer setter takes platform BOOL and returns void; disabling
            // buffering prediction for a client byte grant matches this exact SDK property.
            unsafe {
                send::<_, ()>(
                    player.as_ptr(),
                    sel!(c"setAutomaticallyWaitsToMinimizeStalling:"),
                    (to_bool(false),),
                );
            }
        }
        let events = events::Events::new(item.as_ptr(), lifetime)?;
        Ok(Self {
            player,
            item,
            output,
            events,
            source,
            ready: false,
            ended: false,
            seek: None,
            seek_revision: 0,
            attempted_play: false,
            has_frame: false,
            buffer_empty: None,
            composition,
            video: kind == MediaKind::Video,
        })
    }
    fn seek(&mut self, milliseconds: f64) -> Result<(), Error> {
        let time =
            CMTime::from_milliseconds(milliseconds).ok_or(Error::Unavailable("media seek timestamp"))?;
        self.seek_revision =
            self.seek_revision.checked_add(1).ok_or(Error::Unavailable("media seek revision overflow"))?;
        let completion = CompletionState::new(self.events.signals.lifetime.clone(), self.seek_revision);
        self.seek = Some(completion.clone());
        self.ended = false;
        if let Ok(mut end) = self.events.signals.ended.lock() {
            *end = None;
        }
        // SAFETY: callbacks receive BOOL with the exact SDK signature. Prior
        // seeks are cancelled before the current revision is submitted. A
        // copied completion owns only its Arc, never a view or mutable borrow.
        unsafe {
            send::<_, ()>(self.item.as_ptr(), sel!(c"cancelPendingSeeks"), ());
            send::<_, ()>(self.player.as_ptr(), sel!(c"pause"), ());
        }
        // SAFETY: the retained main-thread player seek selector takes three exact CMTime values and a BOOL completion
        // block; with_completion keeps its Arc-backed block alive through native copies, without borrowing the
        // player across callbacks.
        seek::with_completion(&completion, |block| unsafe {
            send::<_, ()>(
                self.player.as_ptr(),
                sel!(c"seekToTime:toleranceBefore:toleranceAfter:completionHandler:"),
                (time, ffi::kCMTimeZero, ffi::kCMTimeZero, block),
            );
        });
        Ok(())
    }
    fn controls(&mut self, settings: MediaSettings) {
        // SAFETY: finite validated values map to the actual platform setters;
        // volume/rate are never inferred as evidence that playback succeeded.
        unsafe {
            send::<_, ()>(self.player.as_ptr(), sel!(c"setMuted:"), (to_bool(settings.muted),));
            send::<_, ()>(self.player.as_ptr(), sel!(c"setVolume:"), (settings.volume as f32,));
        }
        if settings.playing && !self.ended && self.seek.is_none() {
            self.attempted_play = true;
            // SAFETY: the retained main-thread AVPlayer playImmediatelyAtRate: method takes float and returns void;
            // settings rate was validated, and this call is not treated as playback success.
            unsafe {
                send::<_, ()>(self.player.as_ptr(), sel!(c"playImmediatelyAtRate:"), (settings.rate as f32,));
            }
        } else {
            // SAFETY: the retained main-thread AVPlayer pause selector takes no arguments and returns void, while its
            // item/source owners remain alive.
            unsafe {
                send::<_, ()>(self.player.as_ptr(), sel!(c"pause"), ());
            }
            if !settings.playing {
                self.attempted_play = false;
            }
        }
    }
    fn poll(
        &mut self,
        id: u64,
        settings: MediaSettings,
        pending_time: &mut Option<f64>,
    ) -> Result<(Snapshot, Option<VideoFrame>), Error> {
        if let Some(request) = self.composition.as_ref() {
            let Some(result) = request.take() else {
                return Ok((
                    Snapshot { status: "loading", time_ms: None, duration_ms: None, natural_size: None },
                    None,
                ));
            };
            let composition = result?;
            let output = pixels::output()?;
            // SAFETY: attach the actual platform composition before observing
            // readiness. AVFoundation supplies real render size, transforms
            // and temporal instructions, including rotated source tracks.
            unsafe {
                send::<_, ()>(self.item.as_ptr(), sel!(c"setVideoComposition:"), (composition.as_ptr(),));
                // Seek timing must follow the composed frame, including a
                // paused seek whose video output is presented by our renderer.
                send::<_, ()>(
                    self.item.as_ptr(),
                    sel!(c"setSeekingWaitsForVideoCompositionRendering:"),
                    (to_bool(true),),
                );
                send::<_, ()>(self.item.as_ptr(), sel!(c"addOutput:"), (output.as_ptr(),));
            }
            self.output = Some(output);
            self.composition = None;
        }
        // SAFETY: self.item is the retained AVPlayerItem; status is the SDK NSInteger enum and typed send returns isize
        // without borrowing an autoreleased object.
        let status: isize = unsafe { send(self.item.as_ptr(), sel!(c"status"), ()) };
        if status == 2 || self.events.signals.failed.load(Ordering::Acquire) || self.source.failure() {
            return Err(Error::Unavailable("native media decode/playback failed"));
        }
        if status != 1 {
            return Ok((
                Snapshot { status: "loading", time_ms: None, duration_ms: None, natural_size: None },
                None,
            ));
        }
        let became_ready = !self.ready;
        self.ready = true;
        let buffer_empty =
            // SAFETY: the retained AVPlayerItem isPlaybackBufferEmpty getter takes no arguments and returns the
            // platform BOOL read via the matching ABI.
            bool_of(unsafe { send::<_, ffi::BOOL>(self.item.as_ptr(), sel!(c"isPlaybackBufferEmpty"), ()) });
        let recovered = self.buffer_empty == Some(true) && !buffer_empty;
        self.buffer_empty = Some(buffer_empty);
        if let Some(time) = pending_time.take() {
            self.seek(time)?;
            self.controls(settings);
        } else if became_ready || recovered {
            self.controls(settings);
        }
        if let Some(completion) = self.seek.as_ref()
            && let Some(finished) = completion.take()
            && completion.revision == self.seek_revision
        {
            self.seek = None;
            if !finished {
                return Err(Error::Unavailable("current native media seek was interrupted"));
            }
            if let Ok(mut end) = self.events.signals.ended.lock() {
                *end = None;
            }
            self.controls(settings);
        }
        // SAFETY: self.player is a retained main-thread AVPlayer; currentTime returns the repr(C) CMTime through the
        // existing architecture-specific typed send trampoline.
        let current: CMTime = unsafe { send(self.player.as_ptr(), sel!(c"currentTime"), ()) };
        let ended = self.events.signals.ended.lock().ok().and_then(|mut end| end.take());
        // An endpoint from an older seek cannot terminate the new timeline.
        // SAFETY: current and end are actual CMTime values from this player/item timeline; the C CMTimeCompare
        // signature takes both by value and returns int32.
        if self.seek.is_none() && ended.is_some_and(|end| unsafe { ffi::CMTimeCompare(current, end) } == 0) {
            if settings.looping && settings.playing {
                self.seek(0.0)?;
                self.controls(settings);
            } else {
                self.ended = true;
            }
        }
        // SAFETY: the retained AVPlayerItem duration getter returns exact CMTime by value; nonnumeric/indefinite values
        // are rejected by milliseconds below.
        let duration: CMTime = unsafe { send(self.item.as_ptr(), sel!(c"duration"), ()) };
        // SAFETY: the retained AVPlayerItem presentationSize getter returns CGSize, represented by this bridge NSSize
        // two-CGFloat ABI on supported 64-bit Apple targets.
        let size: NSSize = unsafe { send(self.item.as_ptr(), sel!(c"presentationSize"), ()) };
        let natural_size = (self.output.is_some()
            && size.width.is_finite()
            && size.height.is_finite()
            && size.width > 0.0
            && size.height > 0.0)
            .then_some([size.width, size.height]);
        // SAFETY: the retained main-thread player timeControlStatus getter returns its SDK NSInteger enum/isize; no
        // desired state is substituted for the native result.
        let control: isize = unsafe { send(self.player.as_ptr(), sel!(c"timeControlStatus"), ()) };
        let status = if self.ended {
            "ended"
        } else if control == 2 {
            "playing"
        } else if self.seek.is_some() || control == 1 {
            "loading"
        } else if settings.playing
            && self.attempted_play
            && !settings.muted
            && settings.volume > 0.0
            && !buffer_empty
        {
            "blocked"
        } else {
            "ready"
        };
        let frame = if self.seek.is_none() {
            match &self.output {
                Some(output) => {
                    pixels::copy(output.as_ptr(), current, id, self.events.signals.lifetime.clone())?
                }
                None => None,
            }
        } else {
            None
        };
        self.has_frame |= frame.is_some();
        Ok((
            Snapshot {
                status,
                time_ms: if self.seek.is_none() { current.milliseconds() } else { None },
                duration_ms: duration.milliseconds(),
                natural_size,
            },
            frame,
        ))
    }
}
impl Player {
    fn quiesce(&mut self) {
        // SAFETY: all objects remain retained while actual playback, seek,
        // video-output and asset work are cancelled and detached in order.
        unsafe {
            send::<_, ()>(self.player.as_ptr(), sel!(c"pause"), ());
            send::<_, ()>(self.item.as_ptr(), sel!(c"cancelPendingSeeks"), ());
            if let Some(output) = self.output.take() {
                send::<_, ()>(self.item.as_ptr(), sel!(c"removeOutput:"), (output.as_ptr(),));
            }
            send::<_, ()>(
                self.player.as_ptr(),
                sel!(c"replaceCurrentItemWithPlayerItem:"),
                (std::ptr::null_mut::<ffi::Object>(),),
            );
            send::<_, ()>(self.source.object(), sel!(c"cancelLoading"), ());
        }
        self.seek = None;
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.events.signals.lifetime.closed.store(true, Ordering::Release);
        self.quiesce();
    }
}

struct Entry {
    kind: MediaKind,
    settings: MediaSettings,
    pending_time: Option<f64>,
    player: Option<Player>,
    lifetime: Arc<Lifetime>,
    last: Option<Snapshot>,
    failed: bool,
    downloading: bool,
}
impl Drop for Entry {
    fn drop(&mut self) {
        self.lifetime.closed.store(true, Ordering::Release);
    }
}
enum PreparedSource {
    Local { name: String, mime: String, size: u64, reader: GrantReader },
    Url(String),
}
pub struct PreparedMedia {
    id: u64,
    kind: MediaKind,
    settings: MediaSettings,
    source: PreparedSource,
}
impl PreparedMedia {
    pub fn new(request: MediaOpen, files: &Files) -> Result<Self, Error> {
        if !request.settings.valid() {
            return Err(Error::Unavailable("invalid media control values"));
        }
        let source = match request.source {
            MediaSource::File(file) => {
                let reader = files
                    .reader(&file)
                    .map_err(|_| Error::Unavailable("media file grant is unavailable or changed"))?;
                PreparedSource::Local { name: file.name, mime: file.mime_type, size: file.size, reader }
            }
            MediaSource::Content { name, mime_type, bytes } => {
                let size = bytes.len() as u64;
                PreparedSource::Local { name, mime: mime_type, size, reader: GrantReader::from_bytes(bytes) }
            }
            MediaSource::Url(url) => PreparedSource::Url(url),
        };
        Ok(Self { id: request.id, kind: request.kind, settings: request.settings, source })
    }
}
pub struct MediaClient {
    _main: MainThread,
    entries: BTreeMap<u64, Entry>,
    downloads: HttpClient,
    closed: bool,
}
impl MediaClient {
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            _main: MainThread::get()?,
            entries: BTreeMap::new(),
            downloads: HttpClient::default(),
            closed: false,
        })
    }
    pub fn check_platform() -> Result<(), String> {
        loader::check_delegate()
    }
    pub fn open(&mut self, request: MediaOpen, files: &Files) -> Result<(), Error> {
        self.open_prepared(PreparedMedia::new(request, files)?)
    }
    pub fn open_prepared(&mut self, prepared: PreparedMedia) -> Result<(), Error> {
        autoreleasepool(|| self.open_inner(prepared))
    }
    fn open_inner(&mut self, prepared: PreparedMedia) -> Result<(), Error> {
        if self.closed {
            return Err(Error::Closed("native media"));
        }
        let PreparedMedia { id, kind, settings, source } = prepared;
        self.close(id);
        if let PreparedSource::Url(url) = &source {
            checked_url(url)?;
        }
        let lifetime = Arc::new(Lifetime::default());
        let pending_time = settings.time;
        let mut entry = Entry {
            kind,
            settings,
            pending_time,
            player: None,
            lifetime: lifetime.clone(),
            last: None,
            failed: false,
            downloading: false,
        };
        match source {
            PreparedSource::Local { name, mime, size, reader } => {
                let local = loader::LocalAsset::new(id, &name, &mime, size, reader, lifetime)?;
                entry.player = Some(Player::new(kind, AssetOwner::Local(local), entry.lifetime.clone())?);
            }
            PreparedSource::Url(url) => {
                self.downloads.download(id, url)?;
                entry.downloading = true;
            }
        }
        self.entries.insert(id, entry);
        Ok(())
    }
    pub fn update(&mut self, id: u64, settings: MediaSettings) -> Result<(), Error> {
        autoreleasepool(|| self.update_inner(id, settings))
    }
    fn update_inner(&mut self, id: u64, settings: MediaSettings) -> Result<(), Error> {
        if self.closed {
            return Err(Error::Closed("native media"));
        }
        if !settings.valid() {
            return Err(Error::Unavailable("invalid media control values"));
        }
        let entry = self.entries.get_mut(&id).ok_or(Error::Unavailable("media resource is not open"))?;
        let revision = entry
            .lifetime
            .revision
            .load(Ordering::Acquire)
            .checked_add(1)
            .ok_or(Error::Unavailable("media control revision overflow"))?;
        entry.lifetime.revision.store(revision, Ordering::Release);
        let rising = !entry.settings.playing && settings.playing;
        entry.settings = settings;
        if let Some(time) = settings.time {
            entry.pending_time = Some(time);
        }
        if entry.failed {
            entry.last = None;
            return Ok(());
        }
        if let Some(player) = entry.player.as_mut() {
            if player.ended && rising && entry.pending_time.is_none() {
                entry.pending_time = Some(0.0);
            }
            if player.ready {
                if let Some(time) = entry.pending_time.take() {
                    player.seek(time)?;
                }
                player.controls(settings);
            }
        }
        entry.last = None;
        Ok(())
    }
    pub fn close(&mut self, id: u64) {
        autoreleasepool(|| {
            self.downloads.cancel(id);
            self.entries.remove(&id);
        });
    }
    pub fn close_all(&mut self) {
        autoreleasepool(|| self.close_all_inner());
    }
    fn close_all_inner(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        for entry in self.entries.values() {
            entry.lifetime.closed.store(true, Ordering::Release);
        }
        self.entries.clear();
        drop(self.downloads.close());
    }
    pub fn pending(&self) -> bool {
        self.downloads.pending()
            || self.entries.values().any(|entry| {
                !entry.failed
                    && (entry.downloading
                        || entry.player.as_ref().is_some_and(|player| {
                            !player.ready
                                || player.seek.is_some()
                                || entry.settings.playing
                                    && !player.ended
                                    && entry.last.as_ref().is_none_or(|snapshot| snapshot.status != "blocked")
                                || player.video && !player.has_frame
                        }))
            })
    }
    pub fn poll(&mut self) -> Poll {
        autoreleasepool(|| self.poll_inner())
    }
    fn poll_inner(&mut self) -> Poll {
        if self.closed {
            return Poll::default();
        }
        for reply in self.downloads.take_downloads() {
            let Some(entry) = self.entries.get_mut(&reply.request).filter(|entry| entry.downloading) else {
                if let DownloadPart::File(path) = reply.part {
                    let _ = std::fs::remove_file(path);
                }
                continue;
            };
            match reply.part {
                DownloadPart::File(path) => {
                    entry.downloading = false;
                    match downloaded(path)
                        .and_then(|source| Player::new(entry.kind, source, entry.lifetime.clone()))
                    {
                        Ok(player) => entry.player = Some(player),
                        Err(_) => entry.failed = true,
                    }
                }
                DownloadPart::Error(_) => {
                    entry.downloading = false;
                    entry.failed = true
                }
                DownloadPart::Progress(_) => {}
            }
        }
        let mut poll = Poll::default();
        for (&id, entry) in &mut self.entries {
            let (snapshot, frame) = if entry.failed {
                (Snapshot { status: "error", time_ms: None, duration_ms: None, natural_size: None }, None)
            } else if let Some(player) = entry.player.as_mut() {
                match player.poll(id, entry.settings, &mut entry.pending_time) {
                    Ok(value) => value,
                    Err(_) => {
                        entry.failed = true;
                        entry.lifetime.closed.store(true, Ordering::Release);
                        entry.player.take();
                        entry.lifetime = Arc::new(Lifetime::default());
                        (
                            Snapshot {
                                status: "error",
                                time_ms: None,
                                duration_ms: None,
                                natural_size: None,
                            },
                            None,
                        )
                    }
                }
            } else {
                (Snapshot { status: "loading", time_ms: None, duration_ms: None, natural_size: None }, None)
            };
            if entry.last.as_ref() != Some(&snapshot) {
                poll.data.push(MediaReply {
                    data: snapshot.reply(id),
                    lifetime: entry.lifetime.clone(),
                    revision: entry.lifetime.revision.load(Ordering::Acquire),
                });
                entry.last = Some(snapshot);
            }
            if let Some(frame) = frame {
                poll.frames.push(frame);
            }
        }
        poll
    }
}
impl Drop for MediaClient {
    fn drop(&mut self) {
        self.close_all();
    }
}
fn checked_url(source: &str) -> Result<(), Error> {
    let string = NSString::new(source)?;
    let class = ClassRef::get(c"NSURL")?;
    // SAFETY: NSURL URLWithString: accepts the live NSString and returns a nullable +0 NSURL held by this current
    // native pool while validated below.
    let url: Obj = unsafe { send(class.as_object(), sel!(c"URLWithString:"), (string.as_object(),)) };
    if url.is_null() {
        return Err(Error::Unavailable("invalid media URL"));
    }
    let property = |selector| {
        // SAFETY: this closure is used only with NSURL scheme/host/user/password NSString getters on the checked
        // non-null URL; NSString::retained retains the nullable +0 result before copying it.
        unsafe { super::foundation::NSString::retained(send::<_, Obj>(url, selector, ())) }
            .map(|s| s.to_string_lossy())
    };
    if property(sel!(c"scheme")).is_none_or(|scheme| !scheme.eq_ignore_ascii_case("https"))
        || property(sel!(c"host")).is_none_or(|host| host.is_empty())
        || property(sel!(c"user")).is_some()
        || property(sel!(c"password")).is_some()
    {
        return Err(Error::Unavailable("remote media requires credential-free HTTPS"));
    }
    Ok(())
}
fn asset_options() -> Result<Id<ffi::Object>, Error> {
    let dictionary_class = ClassRef::get(c"NSMutableDictionary")?;
    let number_class = ClassRef::get(c"NSNumber")?;
    let array_class = ClassRef::get(c"NSArray")?;
    let dictionary =
        // SAFETY: NSMutableDictionary +new returns one owned +1 object with no arguments; Id adopts that owner for all
        // subsequent option insertions.
        unsafe { Id::<ffi::Object>::from_owned(send(dictionary_class.as_object(), sel!(c"new"), ())) }
            .ok_or(Error::Nil("media asset options"))?;
    // The installed SDK's ForbidAll restriction permits only media bytes
    // inside the actual granted/downloaded container. A file must not open
    // a hidden external file, URL, cookie store or credential channel.
    // SAFETY: the retained mutable dictionary and Foundation class objects are live on this main-thread call; NSNumber
    // uses NSUInteger, setters take object/object, and the SDK AVURLAsset keys/CFBoolean have static lifetime
    // retained by the dictionary.
    unsafe {
        let restrictions: Obj =
            send(number_class.as_object(), sel!(c"numberWithUnsignedInteger:"), (0xffffusize,));
        let cookies: Obj = send(array_class.as_object(), sel!(c"array"), ());
        send::<_, ()>(
            dictionary.as_ptr(),
            sel!(c"setObject:forKey:"),
            (restrictions, ffi::AVURLAssetReferenceRestrictionsKey),
        );
        send::<_, ()>(
            dictionary.as_ptr(),
            sel!(c"setObject:forKey:"),
            (cookies, ffi::AVURLAssetHTTPCookiesKey),
        );
        send::<_, ()>(
            dictionary.as_ptr(),
            sel!(c"setObject:forKey:"),
            (
                ffi::kCFBooleanTrue.cast_mut().cast::<ffi::Object>(),
                ffi::AVURLAssetPreferPreciseDurationAndTimingKey,
            ),
        );
    }
    Ok(dictionary)
}
fn downloaded(path: PathBuf) -> Result<AssetOwner, Error> {
    let result = (|| {
        let text = path.to_str().ok_or(Error::Unavailable("downloaded media path encoding"))?;
        let path = NSString::new(text)?;
        let url_class = ClassRef::get(c"NSURL")?;
        // SAFETY: NSURL fileURLWithPath: takes the live NSString of this actual downloaded file path and returns a +0
        // URL alive in the current native pool through asset initialization.
        let url: Obj = unsafe { send(url_class.as_object(), sel!(c"fileURLWithPath:"), (path.as_object(),)) };
        if url.is_null() {
            return Err(Error::Nil("downloaded media file URL"));
        }
        let class = ClassRef::get(c"AVURLAsset")?;
        // SAFETY: AVURLAsset alloc returns the +1 receiver consumed by the matching URL/options initializer below.
        let allocated: Obj = unsafe { send(class.as_object(), sel!(c"alloc"), ()) };
        let options = asset_options()?;
        // SAFETY: allocated is the matching AVURLAsset alloc receipt; live NSURL and retained options are the exact two
        // object arguments, and Id adopts the returned +1 initialized asset.
        unsafe { Id::from_owned(send(allocated, sel!(c"initWithURL:options:"), (url, options.as_ptr()))) }
            .ok_or(Error::Nil("downloaded media asset"))
    })();
    match result {
        Ok(asset) => Ok(AssetOwner::Downloaded { asset, path }),
        Err(error) => {
            let _ = std::fs::remove_file(path);
            Err(error)
        }
    }
}

#[cfg(feature = "native-tests")]
#[derive(Debug, Clone, Copy)]
pub struct Observed {
    pub rate: f32,
    pub volume: f32,
    pub muted: bool,
    pub item_status: isize,
    pub control: isize,
    pub time_ms: Option<f64>,
    pub end_receipts: u64,
    pub reference_restrictions: usize,
    pub pending_time: Option<f64>,
    pub composition_pending: bool,
    pub output_attached: bool,
    pub seek_pending: bool,
    pub ready: bool,
    pub has_frame: bool,
    pub buffer_empty: Option<bool>,
}
#[cfg(feature = "native-tests")]
impl MediaClient {
    pub fn observed(&self, id: u64) -> Option<Observed> {
        autoreleasepool(|| {
            let entry = self.entries.get(&id)?;
            let player = entry.player.as_ref()?;
            // SAFETY: this main-thread MediaClient retains the actual AVPlayer/item/asset owners; each getter uses its SDK
            // float, BOOL, NSInteger, NSUInteger or CMTime ABI, and test-only observation does not alter native
            // state.
            Some(unsafe {
                Observed {
                    rate: send(player.player.as_ptr(), sel!(c"rate"), ()),
                    volume: send(player.player.as_ptr(), sel!(c"volume"), ()),
                    muted: bool_of(send::<_, ffi::BOOL>(player.player.as_ptr(), sel!(c"isMuted"), ())),
                    item_status: send(player.item.as_ptr(), sel!(c"status"), ()),
                    control: send(player.player.as_ptr(), sel!(c"timeControlStatus"), ()),
                    time_ms: send::<_, CMTime>(player.player.as_ptr(), sel!(c"currentTime"), ())
                        .milliseconds(),
                    end_receipts: player.events.signals.end_receipts.load(Ordering::Acquire),
                    reference_restrictions: send(player.source.object(), sel!(c"referenceRestrictions"), ()),
                    pending_time: entry.pending_time,
                    composition_pending: player.composition.is_some(),
                    output_attached: player.output.is_some(),
                    seek_pending: player.seek.is_some(),
                    ready: player.ready,
                    has_frame: player.has_frame,
                    buffer_empty: player.buffer_empty,
                }
            })
        })
    }
    pub fn native_objects(&self, id: u64) -> Vec<Obj> {
        let Some(player) = self.entries.get(&id).and_then(|entry| entry.player.as_ref()) else {
            return Vec::new();
        };
        let mut objects = vec![
            player.player.as_ptr(),
            player.item.as_ptr(),
            player.source.object(),
            player.events.native_object(),
        ];
        if let Some(output) = &player.output {
            objects.push(output.as_ptr());
        }
        if let Some(composition) = &player.composition {
            objects.push(composition.native_object());
        }
        if let AssetOwner::Local(local) = &player.source {
            objects.push(local.native_delegate());
        }
        objects
    }
}
