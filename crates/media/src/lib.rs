// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! WeaveSignal's media worker, as a library: decode an untrusted audio file, measure its
//! loudness (EBU R128 integrated loudness and true peak), and write clean FLAC with the gain
//! that brings it to the station's target.
//!
//! The parsing is the dangerous part (ADR-0048 rule 2), so it runs in its own process (the
//! `weavesignal-media` binary), restricted before it reads a byte; and every parser here is
//! memory-safe Rust: Symphonia for WAV, FLAC, MP3, Ogg Vorbis and AAC in MP4, and a pure-Rust
//! Opus decoder for Ogg Opus. Playout only ever reads the FLAC this writes, never the upload.
//!
//! Loudness is set at import, stored as a gain, never measured at play time (report 08): the
//! file keeps the sound as it came (lowered only if it would clip), and playout applies the
//! stored gain when the cart fires.

use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::sync::Arc;

use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymErr;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

pub mod attachment;
pub mod avatar;
pub mod brand;
pub mod disk;
mod multistream;
pub mod picture;
pub mod still;
pub mod worker;

use serde::{Deserialize, Serialize};

/// The longest file a cart may be, in seconds, unless the caller says otherwise.
pub const DEFAULT_MAX_SECONDS: f64 = 600.0;
/// The quietest and loudest gain playout accepts (its `carts.fire` checks the same range).
pub const GAIN_MIN_DB: f64 = -40.0;
pub const GAIN_MAX_DB: f64 = 20.0;
/// EBU R128 needs 400 ms blocks; a shorter sound is measured padded with silence to this.
const MIN_MEASURE_S: f64 = 0.4;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum MediaError {
    #[error("the file is empty")]
    Empty,
    #[error(
        "not an audio file this worker reads (WAV, FLAC, MP3, Ogg Vorbis, Ogg Opus, AAC in MP4): {0}"
    )]
    Unsupported(String),
    #[error("the file is damaged: {0}")]
    Malformed(String),
    #[error("the file has {0} channels in a layout this worker cannot fold to stereo")]
    Channels(usize),
    #[error("the file is longer than {0:.0} s")]
    TooLong(f64),
    #[error("the file is silent")]
    Silent,
    #[error("cannot write the result: {0}")]
    Encode(String),
    /// The converted file would be larger than the space the station can spare, in MB.
    #[error(
        "the converted file would leave too little free disk space (at most {0} MB could be written)"
    )]
    NoRoom(u64),
    #[error("not a picture this worker reads (PNG or JPEG)")]
    NotAnImage,
    /// A picture that is whole but not what its place takes: the sentence says what.
    #[error("{0}")]
    Picture(String),
    #[error(
        "the picture is {width} by {height} pixels; the most is {max_side} on a side and {max_pixels} in all"
    )]
    ImageTooBig {
        width: usize,
        height: usize,
        max_side: usize,
        max_pixels: usize,
    },
    #[error("the picture is {width} by {height} pixels; the least is {min_side} on a side")]
    ImageTooSmall {
        width: usize,
        height: usize,
        min_side: usize,
    },
}

impl MediaError {
    /// The refusal's kind as the worker reports it: `no-room`, `too-long`, or `not-audio`.
    pub fn kind(&self) -> &'static str {
        match self {
            MediaError::NoRoom(_) => "no-room",
            MediaError::TooLong(_) => "too-long",
            _ => "not-audio",
        }
    }
}

/// Decoded audio: interleaved samples, nominally within -1.0 to 1.0.
#[derive(Clone, Debug, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub channels: usize,
    pub samples: Vec<f32>,
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1)
    }

    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / f64::from(self.rate.max(1))
    }
}

/// What the worker settles on: the station's target and the ceiling the gain must respect.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    /// Integrated loudness to aim for, in LUFS.
    pub lufs: f64,
    /// True peak the gain must not push the sound above, in dBTP.
    pub ceiling_dbtp: f64,
}

impl Default for Target {
    fn default() -> Self {
        Self {
            lufs: -23.0,
            ceiling_dbtp: -1.0,
        }
    }
}

/// What the worker found and decided, as it reports it (one JSON line).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// The container and codec it read, e.g. `ogg/opus`, `flac`, `wav`.
    pub format: String,
    pub sample_rate: u32,
    pub channels: usize,
    pub duration_ms: u64,
    /// The sound as it came: integrated loudness (LUFS) and true peak (dBTP).
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    /// The gain already in the FLAC (0, or negative if the decoded sound went over full scale).
    pub file_gain_db: f64,
    /// The gain playout applies when the cart fires, so the cart sounds at the target.
    pub play_gain_db: f64,
    /// The loudness the cart then sounds at, which is under the target when the ceiling held
    /// the gain back.
    pub result_lufs: f64,
    pub target: Target,
    /// The words the file's own tags give (ID3, MP4, Vorbis or Opus comments), for a library
    /// track added without them (1.5).
    #[serde(default)]
    pub tags: Tags,
}

/// A file's own title, artist and album, where its tags give them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tags {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
}

impl Tags {
    /// Keep a value: trimmed, not empty, at most 300 characters (as a track's words are).
    fn set(slot: &mut Option<String>, v: &str) {
        let v = v.trim();
        if slot.is_none() && !v.is_empty() {
            *slot = Some(v.chars().take(300).collect());
        }
    }

    /// From Vorbis-style comments (`TITLE=...`), as Ogg Opus carries them.
    fn from_comments(packet: &[u8]) -> Tags {
        let mut t = Tags::default();
        let u32_at = |i: usize| -> Option<usize> {
            packet
                .get(i..i + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        };
        if packet.len() < 16 || &packet[..8] != b"OpusTags" {
            return t;
        }
        let Some(vendor) = u32_at(8) else { return t };
        let mut i = 12usize.saturating_add(vendor);
        let Some(n) = u32_at(i) else { return t };
        i += 4;
        for _ in 0..n.min(1000) {
            let Some(len) = u32_at(i) else { break };
            i += 4;
            let Some(c) = packet.get(i..i.saturating_add(len)) else {
                break;
            };
            i += len;
            let c = String::from_utf8_lossy(c);
            if let Some((k, v)) = c.split_once('=') {
                match k.to_ascii_uppercase().as_str() {
                    "TITLE" => Self::set(&mut t.title, v),
                    "ARTIST" => Self::set(&mut t.artist, v),
                    "ALBUM" => Self::set(&mut t.album, v),
                    _ => {}
                }
            }
        }
        t
    }

    /// From what symphonia read: the container's tags and any read before it (ID3).
    fn from_symphonia(format: &mut dyn FormatReader) -> Tags {
        use symphonia::core::meta::StandardTag as S;
        let mut t = Tags::default();
        let mut meta = format.metadata();
        loop {
            if let Some(rev) = meta.current() {
                let per_track = rev.per_track.iter().flat_map(|p| p.metadata.tags.iter());
                for tag in rev.media.tags.iter().chain(per_track) {
                    match &tag.std {
                        Some(S::TrackTitle(v)) => Self::set(&mut t.title, v),
                        Some(S::Artist(v)) => Self::set(&mut t.artist, v),
                        Some(S::Album(v)) => Self::set(&mut t.album, v),
                        _ => {}
                    }
                }
            }
            if meta.pop().is_none() {
                break;
            }
        }
        t
    }
}

/// An upload as the worker reads it: bytes in memory (a cart, a pipe), or a file it is handed
/// already open (the control plane's temporary file, as standard input). Each pass opens it
/// afresh from the start, so nothing of the decoded sound is kept between passes.
pub enum Input {
    Bytes(Arc<[u8]>),
    File(std::fs::File),
}

impl Input {
    fn reader(&self) -> Result<Box<dyn MediaSource>, MediaError> {
        let io = |e: std::io::Error| MediaError::Malformed(format!("cannot read the file: {e}"));
        Ok(match self {
            Input::Bytes(b) => Box::new(Cursor::new(Arc::clone(b))),
            Input::File(f) => {
                // A duplicate shares the offset; the passes run one after the other.
                let mut f = f.try_clone().map_err(io)?;
                f.seek(SeekFrom::Start(0)).map_err(io)?;
                Box::new(f)
            }
        })
    }

    fn is_empty(&self) -> Result<bool, MediaError> {
        Ok(match self {
            Input::Bytes(b) => b.is_empty(),
            Input::File(f) => {
                f.metadata()
                    .map_err(|e| MediaError::Malformed(format!("cannot read the file: {e}")))?
                    .len()
                    == 0
            }
        })
    }

    /// The first bytes, to tell an Ogg Opus stream from the rest.
    fn head(&self) -> Result<Vec<u8>, MediaError> {
        let mut r = self.reader()?;
        let mut head = Vec::with_capacity(512);
        r.by_ref()
            .take(512)
            .read_to_end(&mut head)
            .map_err(|e| MediaError::Malformed(format!("cannot read the file: {e}")))?;
        Ok(head)
    }
}

/// Decode any file the worker reads, whole: for tests and short sounds. The worker itself
/// never holds a whole file's samples ([`process_input`]).
pub fn decode(bytes: &[u8], max_seconds: f64) -> Result<(Pcm, String), MediaError> {
    let input = Input::Bytes(Arc::from(bytes));
    let mut blocks = Blocks::open(&input, max_seconds)?;
    let mut samples = Vec::new();
    while let Some(b) = blocks.next()? {
        samples.extend_from_slice(b);
    }
    Ok((
        Pcm {
            rate: blocks.rate,
            channels: blocks.channels,
            samples,
        },
        blocks.format.clone(),
    ))
}

/// An Ogg stream whose first packet is an Opus identification header.
fn is_ogg_opus(bytes: &[u8]) -> bool {
    // The first page's header is 27 bytes plus its segment table; the packet follows.
    if bytes.len() < 28 || &bytes[..4] != b"OggS" {
        return false;
    }
    let segments = usize::from(bytes[26]);
    let start = 27 + segments;
    bytes.get(start..start + 8) == Some(b"OpusHead")
}

/// The decoded sound, a block at a time (a packet's worth): interleaved, mono or stereo, at the
/// file's own rate. Never more than one block is held.
struct Blocks {
    rate: u32,
    channels: usize,
    format: String,
    buf: Vec<f32>,
    /// The first block, decoded to learn the rate and channels, not yet handed out.
    first_pending: bool,
    max_seconds: f64,
    tags: Tags,
    kind: Kind,
}

enum Kind {
    Symphonia {
        format: Box<dyn FormatReader>,
        decoder: Box<dyn AudioDecoder>,
        track_id: u32,
        chunk: Vec<f32>,
        frames: u64,
        max_frames: f64,
    },
    Opus(Box<OpusBlocks>),
}

struct OpusBlocks {
    reader: ogg::PacketReader<Box<dyn MediaSource>>,
    decoder: OpusDec,
    serial: u32,
    in_channels: usize,
    out: Vec<f32>,
    gain: f32,
    /// Frames decoded so far, the encoder's priming included.
    pos: u64,
    /// The sound is the frames from the pre-skip to the last granule position (RFC 7845 4).
    start: u64,
    end: u64,
    max_frames: u64,
    max_seconds: f64,
    done: bool,
}

enum OpusDec {
    One(Box<opus_decoder::OpusDecoder>),
    Multi(multistream::Multistream),
}

impl Blocks {
    fn open(input: &Input, max_seconds: f64) -> Result<Self, MediaError> {
        if input.is_empty()? {
            return Err(MediaError::Empty);
        }
        if is_ogg_opus(&input.head()?) {
            return Self::open_opus(input, max_seconds);
        }
        Self::open_symphonia(input, max_seconds)
    }

    /// The next block, or `None` at the end.
    fn next(&mut self) -> Result<Option<&[f32]>, MediaError> {
        if self.first_pending {
            self.first_pending = false;
            return Ok(Some(&self.buf));
        }
        let more = match &mut self.kind {
            Kind::Symphonia {
                format,
                decoder,
                track_id,
                chunk,
                frames,
                max_frames,
            } => symphonia_block(
                format.as_mut(),
                decoder.as_mut(),
                *track_id,
                chunk,
                &mut self.buf,
                Some((self.rate, self.channels)),
            )?
            .map(|_| {
                *frames += (self.buf.len() / self.channels) as u64;
                *frames as f64 > *max_frames
            }),
            Kind::Opus(o) => o.block(&mut self.buf)?.map(|()| false),
        };
        match more {
            None => Ok(None),
            Some(true) => Err(MediaError::TooLong(self.max_seconds)),
            Some(false) => Ok(Some(&self.buf)),
        }
    }

    fn open_opus(input: &Input, max_seconds: f64) -> Result<Self, MediaError> {
        let malformed = |e: &dyn std::fmt::Display| MediaError::Malformed(e.to_string());
        // A first read finds where the sound ends: the last page's granule position.
        let mut scan = ogg::PacketReader::new(input.reader()?);
        let (channels, pre_skip, output_gain_q8, multi, serial, tags) = opus_head(&mut scan)?;
        let mut last_granule = None;
        while let Some(p) = scan.read_packet().map_err(|e| malformed(&e))? {
            if p.stream_serial() != serial {
                return Err(MediaError::Unsupported(
                    "a chained or multiplexed Ogg stream".into(),
                ));
            }
            if p.last_in_page() {
                last_granule = Some(p.absgp_page());
            }
            if p.last_in_stream() {
                break;
            }
        }
        drop(scan);
        let mut reader = ogg::PacketReader::new(input.reader()?);
        opus_head(&mut reader)?;
        let rate = 48_000u32;
        let bad = |e: opus_decoder::OpusError| MediaError::Malformed(format!("Opus: {e:?}"));
        let decoder = match &multi {
            None => OpusDec::One(Box::new(
                opus_decoder::OpusDecoder::new(rate, channels).map_err(bad)?,
            )),
            Some((streams, coupled, mapping)) => OpusDec::Multi(
                multistream::Multistream::new(*streams, *coupled, mapping).map_err(bad)?,
            ),
        };
        let gain = if output_gain_q8 == 0 {
            1.0
        } else {
            10f32.powf(f32::from(output_gain_q8) / (20.0 * 256.0))
        };
        let pre_skip = pre_skip as u64;
        let mut o = OpusBlocks {
            reader,
            decoder,
            serial,
            in_channels: channels,
            out: vec![0f32; 5760 * channels],
            gain,
            pos: 0,
            start: pre_skip,
            end: last_granule.unwrap_or(u64::MAX).max(pre_skip),
            max_frames: (max_seconds * f64::from(rate)) as u64,
            max_seconds,
            done: false,
        };
        let mut buf = Vec::new();
        let first_pending = o.block(&mut buf)?.is_some();
        Ok(Blocks {
            rate,
            channels: channels.min(2),
            format: "ogg/opus".to_owned(),
            buf,
            first_pending,
            max_seconds,
            tags,
            kind: Kind::Opus(Box::new(o)),
        })
    }

    fn open_symphonia(input: &Input, max_seconds: f64) -> Result<Self, MediaError> {
        let mss = MediaSourceStream::new(input.reader()?, MediaSourceStreamOptions::default());
        let mut format = symphonia::default::get_probe()
            .probe(
                &Hint::new(),
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| MediaError::Unsupported(e.to_string()))?;
        let container = format.format_info().short_name.to_owned();
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| MediaError::Unsupported("no audio track".into()))?;
        let track_id = track.id;
        let Some(CodecParameters::Audio(params)) = track.codec_params.clone() else {
            return Err(MediaError::Unsupported("no audio codec parameters".into()));
        };
        let mut decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .map_err(|e| MediaError::Unsupported(e.to_string()))?;
        let codec = decoder.codec_info().short_name.to_owned();
        let format_name = if container == codec {
            container
        } else {
            format!("{container}/{codec}")
        };
        let tags = Tags::from_symphonia(format.as_mut());
        let mut chunk = Vec::new();
        let mut buf = Vec::new();
        let Some((rate, channels)) = symphonia_block(
            format.as_mut(),
            decoder.as_mut(),
            track_id,
            &mut chunk,
            &mut buf,
            None,
        )?
        else {
            return Err(MediaError::Malformed("no audio could be decoded".into()));
        };
        let max_frames = max_seconds * f64::from(rate);
        let frames = (buf.len() / channels) as u64;
        if frames as f64 > max_frames {
            return Err(MediaError::TooLong(max_seconds));
        }
        Ok(Blocks {
            rate,
            channels,
            format: format_name,
            buf,
            first_pending: true,
            max_seconds,
            tags,
            kind: Kind::Symphonia {
                format,
                decoder,
                track_id,
                chunk,
                frames,
                max_frames,
            },
        })
    }
}

/// The Opus identification header and the comment header after it: channels, pre-skip, output
/// gain, the multistream mapping, the stream's serial, and the title, artist and album.
#[allow(clippy::type_complexity)]
fn opus_head(
    reader: &mut ogg::PacketReader<Box<dyn MediaSource>>,
) -> Result<
    (
        usize,
        usize,
        i16,
        Option<(usize, usize, Vec<u8>)>,
        u32,
        Tags,
    ),
    MediaError,
> {
    let malformed = |e: &dyn std::fmt::Display| MediaError::Malformed(e.to_string());
    let head = reader
        .read_packet()
        .map_err(|e| malformed(&e))?
        .ok_or_else(|| MediaError::Malformed("no Opus header".into()))?;
    let h = &head.data;
    if h.len() < 19 || &h[..8] != b"OpusHead" {
        return Err(MediaError::Malformed("no Opus header".into()));
    }
    let channels = usize::from(h[9]);
    let pre_skip = usize::from(u16::from_le_bytes([h[10], h[11]]));
    let output_gain_q8 = i16::from_le_bytes([h[16], h[17]]);
    let family = h[18];
    // Family 0 is mono or stereo; family 1 is up to 7.1 in Vorbis order, downmixed below.
    let multi = match family {
        0 if (1..=2).contains(&channels) => None,
        1 if (1..=8).contains(&channels) && h.len() >= 21 + channels => {
            let streams = usize::from(h[19]);
            let coupled = usize::from(h[20]);
            let mapping = h[21..21 + channels].to_vec();
            Some((streams, coupled, mapping))
        }
        _ => return Err(MediaError::Channels(channels)),
    };
    let serial = head.stream_serial();
    let tags = reader
        .read_packet()
        .map_err(|e| malformed(&e))?
        .map(|p| Tags::from_comments(&p.data))
        .unwrap_or_default();
    Ok((channels, pre_skip, output_gain_q8, multi, serial, tags))
}

impl OpusBlocks {
    /// The next packet's sound inside the pre-skip and the end, into `buf`; `None` at the end.
    fn block(&mut self, buf: &mut Vec<f32>) -> Result<Option<()>, MediaError> {
        let malformed = |e: &dyn std::fmt::Display| MediaError::Malformed(e.to_string());
        let ch = self.in_channels;
        loop {
            if self.done || self.pos >= self.end {
                return Ok(None);
            }
            let Some(p) = self.reader.read_packet().map_err(|e| malformed(&e))? else {
                self.done = true;
                return Ok(None);
            };
            if p.stream_serial() != self.serial {
                return Err(MediaError::Unsupported(
                    "a chained or multiplexed Ogg stream".into(),
                ));
            }
            if p.last_in_stream() {
                self.done = true;
            }
            let n = match &mut self.decoder {
                OpusDec::One(d) => d.decode_float(&p.data, &mut self.out, false),
                OpusDec::Multi(d) => d.decode_float(&p.data, &mut self.out),
            }
            .map_err(|e| MediaError::Malformed(format!("Opus packet: {e:?}")))?;
            let (from, to) = (self.pos, self.pos + n as u64);
            self.pos = to;
            if self.pos > self.max_frames + self.start {
                return Err(MediaError::TooLong(self.max_seconds));
            }
            let (a, b) = (from.max(self.start), to.min(self.end));
            if a >= b {
                continue;
            }
            let (a, b) = ((a - from) as usize, (b - from) as usize);
            let part = &mut self.out[a * ch..b * ch];
            if self.gain != 1.0 {
                part.iter_mut().for_each(|s| *s *= self.gain);
            }
            buf.clear();
            if ch > 2 {
                buf.extend(downmix_vorbis(part, ch));
            } else {
                buf.extend_from_slice(part);
            }
            return Ok(Some(()));
        }
    }
}

/// The next decoded packet of the track into `buf`, with its rate and channels; `None` at the
/// end. `known` is the rate and channels of the blocks before, which may not change.
fn symphonia_block(
    format: &mut dyn FormatReader,
    decoder: &mut dyn AudioDecoder,
    track_id: u32,
    chunk: &mut Vec<f32>,
    buf: &mut Vec<f32>,
    known: Option<(u32, usize)>,
) -> Result<Option<(u32, usize)>, MediaError> {
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => return Ok(None),
            Err(SymErr::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Ok(None);
            }
            Err(SymErr::ResetRequired) => {
                return Err(MediaError::Unsupported(
                    "the stream changes its format part-way".into(),
                ));
            }
            Err(e) => return Err(MediaError::Malformed(e.to_string())),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(b) => b,
            // A damaged packet is skipped, as players do; a file of nothing else is caught
            // later as silent or empty.
            Err(SymErr::DecodeError(_)) => continue,
            Err(e) => return Err(MediaError::Malformed(e.to_string())),
        };
        let spec = decoded.spec();
        let (r, c) = (spec.rate(), spec.channels().count());
        match known {
            None => {
                if !(1..=2).contains(&c) {
                    return Err(MediaError::Channels(c));
                }
                if !(8_000..=192_000).contains(&r) {
                    return Err(MediaError::Unsupported(format!("a sample rate of {r} Hz")));
                }
            }
            Some(k) if k != (r, c) => {
                return Err(MediaError::Unsupported(
                    "the stream changes its format part-way".into(),
                ));
            }
            Some(_) => {}
        }
        decoded.copy_to_vec_interleaved(chunk);
        if chunk.is_empty() {
            continue;
        }
        buf.clear();
        buf.extend_from_slice(chunk);
        return Ok(Some((r, c)));
    }
}

/// Down to stereo from Vorbis channel order (RFC 7845 section 5.1.1.2), ITU-style: centre and
/// surrounds at -3 dB into their side, the LFE left out. 3 to 8 channels.
fn downmix_vorbis(samples: &[f32], channels: usize) -> Vec<f32> {
    const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
    // (left weight, right weight) for each channel in order.
    let w: &[(f32, f32)] = match channels {
        3 => &[(1.0, 0.0), (H, H), (0.0, 1.0)],
        4 => &[(1.0, 0.0), (0.0, 1.0), (H, 0.0), (0.0, H)],
        5 => &[(1.0, 0.0), (H, H), (0.0, 1.0), (H, 0.0), (0.0, H)],
        6 => &[
            (1.0, 0.0),
            (H, H),
            (0.0, 1.0),
            (H, 0.0),
            (0.0, H),
            (0.0, 0.0),
        ],
        7 => &[
            (1.0, 0.0),
            (H, H),
            (0.0, 1.0),
            (H, 0.0),
            (0.0, H),
            (0.5, 0.5),
            (0.0, 0.0),
        ],
        _ => &[
            (1.0, 0.0),
            (H, H),
            (0.0, 1.0),
            (H, 0.0),
            (0.0, H),
            (H, 0.0),
            (0.0, H),
            (0.0, 0.0),
        ],
    };
    samples
        .chunks_exact(channels)
        .flat_map(|f| {
            let l: f32 = f.iter().zip(w).map(|(x, (a, _))| x * a).sum();
            let r: f32 = f.iter().zip(w).map(|(x, (_, b))| x * b).sum();
            [l, r]
        })
        .collect()
}

/// A loudness meter fed a block at a time.
struct Meter {
    meter: ebur128::EbuR128,
    rate: u32,
    channels: usize,
    frames: u64,
}

fn meter_error(e: ebur128::Error) -> MediaError {
    MediaError::Malformed(format!("loudness meter: {e:?}"))
}

impl Meter {
    fn new(rate: u32, channels: usize) -> Result<Self, MediaError> {
        use ebur128::{EbuR128, Mode};
        let c = u32::try_from(channels).map_err(|_| MediaError::Channels(channels))?;
        Ok(Self {
            meter: EbuR128::new(c, rate, Mode::I | Mode::TRUE_PEAK).map_err(meter_error)?,
            rate,
            channels,
            frames: 0,
        })
    }

    fn add(&mut self, samples: &[f32]) -> Result<(), MediaError> {
        self.frames += (samples.len() / self.channels.max(1)) as u64;
        self.meter.add_frames_f32(samples).map_err(meter_error)
    }

    /// Integrated loudness (LUFS) and true peak (dBTP).
    fn finish(mut self) -> Result<(f64, f64), MediaError> {
        // A sound shorter than one 400 ms block is measured with silence after it.
        let seconds = self.frames as f64 / f64::from(self.rate.max(1));
        let short = MIN_MEASURE_S - seconds;
        if short > 0.0 {
            let pad = vec![0f32; (short * f64::from(self.rate)).ceil() as usize * self.channels];
            self.meter.add_frames_f32(&pad).map_err(meter_error)?;
        }
        let lufs = self.meter.loudness_global().unwrap_or(f64::NEG_INFINITY);
        let mut peak = 0f64;
        for c in 0..self.channels as u32 {
            peak = peak.max(self.meter.true_peak(c).unwrap_or(0.0));
        }
        if !lufs.is_finite() || peak <= 0.0 {
            return Err(MediaError::Silent);
        }
        Ok((lufs, 20.0 * peak.log10()))
    }
}

/// Integrated loudness (LUFS) and true peak (dBTP) of the sound.
pub fn measure(pcm: &Pcm) -> Result<(f64, f64), MediaError> {
    let mut m = Meter::new(pcm.rate, pcm.channels)?;
    m.add(&pcm.samples)?;
    m.finish()
}

/// FLAC written a frame at a time to `out`, its STREAMINFO written again at the end with the
/// length and checksum: nothing but one block of samples and one frame is held.
struct FlacWriter<W: Write + Seek> {
    out: W,
    info: flacenc::component::StreamInfo,
    config: flacenc::error::Verified<flacenc::config::Encoder>,
    fb: (flacenc::source::FrameBuf, flacenc::source::Context),
    pending: Vec<i32>,
    block: usize,
    channels: usize,
    sink: flacenc::bitsink::ByteSink,
    written: u64,
    limit: u64,
}

fn encode_error(e: impl std::fmt::Debug) -> MediaError {
    MediaError::Encode(format!("{e:?}"))
}

impl<W: Write + Seek> FlacWriter<W> {
    /// 24 bits, so a later gain loses nothing that matters. `limit` is the most it may write.
    fn new(out: W, rate: u32, channels: usize, limit: u64) -> Result<Self, MediaError> {
        use flacenc::error::Verify;
        let config = flacenc::config::Encoder::default()
            .into_verified()
            .map_err(encode_error)?;
        let block = config.block_size;
        let mut info = flacenc::component::StreamInfo::new(
            usize::try_from(rate).unwrap_or(48_000),
            channels,
            24,
        )
        .map_err(encode_error)?;
        info.set_block_sizes(block, block).map_err(encode_error)?;
        info.set_frame_sizes(0, 0).map_err(encode_error)?;
        let mut w = Self {
            out,
            fb: (
                flacenc::source::FrameBuf::with_size(channels, block).map_err(encode_error)?,
                flacenc::source::Context::new(24, channels),
            ),
            info,
            config,
            pending: Vec::with_capacity(block * channels),
            block,
            channels,
            sink: flacenc::bitsink::ByteSink::new(),
            written: 0,
            limit,
        };
        let header = w.header()?;
        w.emit_bytes(&header)?;
        Ok(w)
    }

    /// `fLaC` and the STREAMINFO block, the only metadata.
    fn header(&self) -> Result<Vec<u8>, MediaError> {
        use flacenc::component::BitRepr;
        let stream = flacenc::component::Stream::with_stream_info(self.info.clone());
        let mut sink = flacenc::bitsink::ByteSink::new();
        stream.write(&mut sink).map_err(encode_error)?;
        Ok(sink.as_slice().to_vec())
    }

    fn emit_bytes(&mut self, bytes: &[u8]) -> Result<(), MediaError> {
        self.written += bytes.len() as u64;
        if self.written > self.limit {
            return Err(MediaError::NoRoom(self.limit / 1024 / 1024));
        }
        self.out
            .write_all(bytes)
            .map_err(|e| MediaError::Encode(e.to_string()))
    }

    /// Samples as they come, times `gain`, clamped to full scale.
    fn push(&mut self, samples: &[f32], gain: f32) -> Result<(), MediaError> {
        const FULL: f32 = 8_388_607.0;
        let whole = self.block * self.channels;
        for s in samples {
            self.pending
                .push(((s * gain).clamp(-1.0, 1.0) * FULL).round() as i32);
            if self.pending.len() == whole {
                self.frame()?;
            }
        }
        Ok(())
    }

    fn frame(&mut self) -> Result<(), MediaError> {
        use flacenc::component::BitRepr;
        use flacenc::source::Fill;
        if self.pending.is_empty() {
            return Ok(());
        }
        self.fb
            .fill_interleaved(&self.pending)
            .map_err(encode_error)?;
        self.pending.clear();
        let n = self.fb.1.current_frame_number().unwrap_or(0);
        let frame = flacenc::encode_fixed_size_frame(&self.config, &self.fb.0, n, &self.info)
            .map_err(encode_error)?;
        self.info.update_frame_info(&frame);
        self.sink.clear();
        frame.write(&mut self.sink).map_err(encode_error)?;
        let bytes = std::mem::take(&mut self.sink);
        let done = self.emit_bytes(bytes.as_slice());
        self.sink = bytes;
        done
    }

    /// The last short block, then the STREAMINFO again with the length, the frame sizes and the
    /// checksum.
    fn finish(mut self) -> Result<W, MediaError> {
        self.frame()?;
        // flacenc 0.5.1 would write the short last block's size as the minimum block size; the
        // format excludes the last block, and a reader (Symphonia) then takes the stream for a
        // variable-block one and fails. The stream is fixed-block: minimum = maximum.
        self.info
            .set_block_sizes(self.block, self.block)
            .map_err(encode_error)?;
        self.info.set_md5_digest(&self.fb.1.md5_digest());
        let header = self.header()?;
        let io = |e: std::io::Error| MediaError::Encode(e.to_string());
        self.out.seek(SeekFrom::Start(0)).map_err(io)?;
        self.out.write_all(&header).map_err(io)?;
        self.out.seek(SeekFrom::End(0)).map_err(io)?;
        self.out.flush().map_err(io)?;
        Ok(self.out)
    }
}

/// Encode to FLAC at 24 bits, so a later gain loses nothing that matters.
pub fn encode_flac(pcm: &Pcm) -> Result<Vec<u8>, MediaError> {
    let mut w = FlacWriter::new(Cursor::new(Vec::new()), pcm.rate, pcm.channels, u64::MAX)?;
    w.push(&pcm.samples, 1.0)?;
    Ok(w.finish()?.into_inner())
}

/// What a published file is, read without decoding it (1.5): its container and codec as the
/// worker names them (`mp3`, `isomp4/aac`, `ogg/opus`), its rate, channels and length.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Probe {
    pub format: String,
    pub sample_rate: u32,
    pub channels: usize,
    pub duration_ms: u64,
}

/// Read a file's packets, not its sound: what it is and how long. Refused like a file to
/// normalise when it is empty, not audio, damaged or longer than `max_seconds`.
pub fn probe(input: &Input, max_seconds: f64) -> Result<Probe, MediaError> {
    if input.is_empty()? {
        return Err(MediaError::Empty);
    }
    let malformed = |e: &dyn std::fmt::Display| MediaError::Malformed(e.to_string());
    if is_ogg_opus(&input.head()?) {
        let mut scan = ogg::PacketReader::new(input.reader()?);
        let (channels, pre_skip, _, _, serial, _) = opus_head(&mut scan)?;
        let mut last = 0u64;
        while let Some(p) = scan.read_packet().map_err(|e| malformed(&e))? {
            if p.stream_serial() != serial {
                return Err(MediaError::Unsupported(
                    "a chained or multiplexed Ogg stream".into(),
                ));
            }
            if p.last_in_page() {
                last = p.absgp_page();
            }
            if p.last_in_stream() {
                break;
            }
        }
        let frames = last.saturating_sub(pre_skip as u64);
        let seconds = frames as f64 / 48_000.0;
        if seconds > max_seconds {
            return Err(MediaError::TooLong(max_seconds));
        }
        if frames == 0 {
            return Err(MediaError::Malformed("no audio could be found".into()));
        }
        return Ok(Probe {
            format: "ogg/opus".into(),
            sample_rate: 48_000,
            channels,
            duration_ms: (seconds * 1000.0).round() as u64,
        });
    }
    let mss = MediaSourceStream::new(input.reader()?, MediaSourceStreamOptions::default());
    let mut format = symphonia::default::get_probe()
        .probe(
            &Hint::new(),
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| MediaError::Unsupported(e.to_string()))?;
    let container = format.format_info().short_name.to_owned();
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| MediaError::Unsupported("no audio track".into()))?;
    let track_id = track.id;
    let Some(CodecParameters::Audio(params)) = track.codec_params.clone() else {
        return Err(MediaError::Unsupported("no audio codec parameters".into()));
    };
    let base = track
        .time_base
        .ok_or_else(|| MediaError::Unsupported("the file gives no time base".into()))?;
    let codec = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| MediaError::Unsupported(e.to_string()))?
        .codec_info()
        .short_name
        .to_owned();
    let format_name = if container == codec {
        container
    } else {
        format!("{container}/{codec}")
    };
    let rate = params.sample_rate.unwrap_or(0);
    let channels = params.channels.as_ref().map_or(0, |c| c.count());
    if rate == 0 || channels == 0 {
        return Err(MediaError::Unsupported(
            "the file gives no rate or channels".into(),
        ));
    }
    let (numer, denom) = (f64::from(base.numer.get()), f64::from(base.denom.get()));
    let mut units = 0u64;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymErr::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(MediaError::Malformed(e.to_string())),
        };
        if packet.track_id != track_id {
            continue;
        }
        units = units.saturating_add(packet.dur.get());
        if units as f64 * numer / denom > max_seconds {
            return Err(MediaError::TooLong(max_seconds));
        }
    }
    let seconds = units as f64 * numer / denom;
    if units == 0 {
        return Err(MediaError::Malformed("no audio could be found".into()));
    }
    Ok(Probe {
        format: format_name,
        sample_rate: rate,
        channels,
        duration_ms: (seconds * 1000.0).round() as u64,
    })
}

/// The whole job on bytes in memory: decode, measure, settle the gain, write the FLAC.
pub fn process(
    bytes: &[u8],
    target: Target,
    max_seconds: f64,
) -> Result<(Vec<u8>, Report), MediaError> {
    let input = Input::Bytes(Arc::from(bytes));
    let (out, report) = process_input(
        &input,
        Cursor::new(Vec::new()),
        target,
        max_seconds,
        u64::MAX,
    )?;
    Ok((out.into_inner(), report))
}

/// The most decoded samples (all channels together) the first pass keeps for the second: ten
/// minutes of 48 kHz stereo, about 220 MiB of `f32`, the longest cart. 1.4.0 held a ten-minute
/// file's samples twice over (as floats and as integers) and the upload besides, so this is less.
pub const KEEP_SAMPLES: usize = 48_000 * 2 * 10 * 60;

/// The whole job, a block at a time: the first pass decodes and measures; the second applies the
/// file's gain and writes the FLAC to `out` (at most `max_out` bytes). Decoding is most of the
/// work (the pure-Rust Opus decoder especially: 1.5.0 as first built took twice 1.4.0's time for
/// an Opus file), so a file whose length, read first without decoding, comes to at most
/// [`KEEP_SAMPLES`] has its samples kept from the first pass and is decoded once. A longer file
/// is decoded twice, so an hour of sound still needs no more memory than a minute.
pub fn process_input<W: Write + Seek>(
    input: &Input,
    out: W,
    target: Target,
    max_seconds: f64,
    max_out: u64,
) -> Result<(W, Report), MediaError> {
    process_input_keeping(input, out, target, max_seconds, max_out, KEEP_SAMPLES)
}

/// [`process_input`] with the most samples it may keep given (0: always decode twice).
pub fn process_input_keeping<W: Write + Seek>(
    input: &Input,
    out: W,
    target: Target,
    max_seconds: f64,
    max_out: u64,
    keep_samples: usize,
) -> Result<(W, Report), MediaError> {
    // Whether to keep the first pass's samples, from the file's length read without decoding
    // (a file the probe cannot read is decoded twice, and refused by the first pass as before).
    let fits = keep_samples > 0
        && probe(input, max_seconds).is_ok_and(|p| {
            let samples =
                p.duration_ms as f64 / 1000.0 * f64::from(p.sample_rate) * p.channels.min(2) as f64;
            samples <= keep_samples as f64
        });
    // Pass one: loudness, true peak and the highest sample; the blocks kept if the file fits.
    let mut blocks = Blocks::open(input, max_seconds)?;
    let (rate, channels, format) = (blocks.rate, blocks.channels, blocks.format.clone());
    let tags = std::mem::take(&mut blocks.tags);
    let mut meter = Meter::new(rate, channels)?;
    let mut sample_peak = 0f32;
    // A list of blocks rather than one vector, so keeping them never copies what is kept. Kept
    // only while within `keep_samples` whatever the probe said, then let go.
    let mut kept: Option<Vec<Vec<f32>>> = fits.then(Vec::new);
    let mut kept_samples = 0usize;
    while let Some(b) = blocks.next()? {
        sample_peak = b.iter().fold(sample_peak, |m, s| m.max(s.abs()));
        meter.add(b)?;
        if let Some(k) = kept.as_mut() {
            kept_samples += b.len();
            if kept_samples <= keep_samples {
                k.push(b.to_vec());
            } else {
                kept = None;
            }
        }
    }
    drop(blocks);
    let frames = meter.frames;
    if frames == 0 {
        return Err(MediaError::Empty);
    }
    let (lufs, true_peak) = meter.finish()?;
    // A lossy file can decode past full scale; lower it in the file rather than clip it, and
    // give the difference back at play time.
    let file_gain_db = if sample_peak > 0.999 {
        -20.0 * f64::from(sample_peak).log10() - 0.1
    } else {
        0.0
    };
    let g = 10f32.powf(file_gain_db as f32 / 20.0);
    // Pass two: the same sound again, into the FLAC: the kept blocks, or decoded afresh.
    let mut w = FlacWriter::new(out, rate, channels, max_out)?;
    if let Some(k) = kept {
        for b in k {
            w.push(&b, g)?;
        }
    } else {
        let mut blocks = Blocks::open(input, max_seconds)?;
        while let Some(b) = blocks.next()? {
            w.push(b, g)?;
        }
    }
    let out = w.finish()?;
    // The gain to the target, held back so the true peak stays under the ceiling.
    let to_target = target.lufs - lufs;
    let to_ceiling = target.ceiling_dbtp - true_peak;
    let gain = to_target.min(to_ceiling).clamp(GAIN_MIN_DB, GAIN_MAX_DB);
    let play_gain_db = round2(gain - file_gain_db);
    let seconds = frames as f64 / f64::from(rate.max(1));
    let report = Report {
        format,
        sample_rate: rate,
        channels,
        duration_ms: (seconds * 1000.0).round() as u64,
        integrated_lufs: round2(lufs),
        true_peak_dbtp: round2(true_peak),
        file_gain_db: round2(file_gain_db),
        play_gain_db,
        result_lufs: round2(lufs + gain),
        target,
        tags,
    };
    Ok((out, report))
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// A sine as 16-bit WAV: what the tests here, the control plane's and the stack test feed in.
pub fn wav_sine(rate: u32, channels: u16, secs: f64, freq: f64, amp: f64) -> Vec<u8> {
    let frames = (secs * f64::from(rate)) as u32;
    let data_len = frames * u32::from(channels) * 2;
    let mut w = Vec::with_capacity(44 + data_len as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&channels.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    w.extend_from_slice(&(channels * 2).to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..frames {
        let t = f64::from(i) / f64::from(rate);
        let v = (amp * (2.0 * std::f64::consts::PI * freq * t).sin() * 32767.0) as i16;
        for _ in 0..channels {
            w.extend_from_slice(&v.to_le_bytes());
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wav_is_brought_to_the_target_and_written_as_flac() {
        // A 1 kHz sine at half scale is -9 LUFS a channel, -6 LUFS in stereo: a gain of -17 dB.
        let wav = wav_sine(48_000, 2, 3.0, 1000.0, 0.5);
        let (flac, r) = process(&wav, Target::default(), DEFAULT_MAX_SECONDS).unwrap();
        assert_eq!(r.format, "wave/pcm_s16le", "{r:?}");
        assert_eq!(
            (r.sample_rate, r.channels, r.duration_ms),
            (48_000, 2, 3000)
        );
        assert!((r.integrated_lufs - -6.0).abs() < 0.1, "{r:?}");
        assert!((r.result_lufs - -23.0).abs() < 0.02, "{r:?}");
        assert!((r.play_gain_db - (-23.0 - r.integrated_lufs)).abs() < 0.02);
        assert_eq!(&flac[..4], b"fLaC");
        // The FLAC decodes back to the same sound, unchanged in level.
        let (back, fmt) = decode(&flac, DEFAULT_MAX_SECONDS).unwrap();
        assert_eq!(fmt, "flac");
        assert_eq!(back.frames(), 144_000);
        let (lufs, _) = measure(&back).unwrap();
        assert!((lufs - r.integrated_lufs).abs() < 0.05);
    }

    #[test]
    fn a_file_in_and_out_gives_the_same_flac_as_bytes_in_memory() {
        let wav = wav_sine(44_100, 2, 2.5, 330.0, 0.4);
        let (in_memory, r1) = process(&wav, Target::default(), DEFAULT_MAX_SECONDS).unwrap();
        let dir = std::env::temp_dir().join(format!("ws-media-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("in.wav"), &wav).unwrap();
        let input = Input::File(std::fs::File::open(dir.join("in.wav")).unwrap());
        let out = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(dir.join("out.flac"))
            .unwrap();
        let (_, r2) = process_input(
            &input,
            out,
            Target::default(),
            DEFAULT_MAX_SECONDS,
            u64::MAX,
        )
        .unwrap();
        assert_eq!(r1, r2);
        assert_eq!(std::fs::read(dir.join("out.flac")).unwrap(), in_memory);
        // A cap on what may be written is kept, and said in words.
        let err = process(&wav, Target::default(), DEFAULT_MAX_SECONDS).map(|_| ());
        assert!(err.is_ok());
        let small = Cursor::new(Vec::new());
        assert_eq!(
            process_input(&input, small, Target::default(), DEFAULT_MAX_SECONDS, 4096).unwrap_err(),
            MediaError::NoRoom(0)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn keeping_the_first_pass_gives_the_same_flac_as_decoding_twice() {
        // 1.5.0: the second pass reuses the first's samples when they fit; the FLAC and the
        // report must be exactly those of decoding twice, for every way the keeping can end.
        let opus = std::fs::read(format!(
            "{}/../../assets/carts-demo/ding-1.opus",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let wav = wav_sine(44_100, 2, 2.5, 330.0, 0.4);
        // A sine past full scale, so the file gain (the second pass's `g`) is not 1.
        let loud = wav_sine(48_000, 1, 1.5, 440.0, 1.0);
        for bytes in [&opus[..], &wav[..], &loud[..]] {
            let input = Input::Bytes(Arc::from(bytes));
            let run = |keep| {
                let (out, r) = process_input_keeping(
                    &input,
                    Cursor::new(Vec::new()),
                    Target::default(),
                    DEFAULT_MAX_SECONDS,
                    u64::MAX,
                    keep,
                )
                .unwrap();
                (out.into_inner(), r)
            };
            let twice = run(0);
            assert_eq!(run(KEEP_SAMPLES), twice, "kept whole");
            assert_eq!(run(1_000), twice, "a cap smaller than the file");
            assert_eq!(
                process(bytes, Target::default(), DEFAULT_MAX_SECONDS).unwrap(),
                twice
            );
        }
    }

    #[test]
    fn a_probe_names_mp3_aac_and_opus_and_their_length_without_decoding() {
        let fixture = |p: &str| {
            Input::Bytes(Arc::from(
                std::fs::read(format!("{}/{p}", env!("CARGO_MANIFEST_DIR"))).unwrap(),
            ))
        };
        let mp3 = probe(&fixture("../feeds/tests/fixtures/tone.mp3"), 60.0).unwrap();
        assert_eq!(mp3.format, "mp3");
        assert!((mp3.duration_ms as i64 - 1000).abs() < 60, "{mp3:?}");
        let m4a = probe(&fixture("../feeds/tests/fixtures/tone.m4a"), 60.0).unwrap();
        assert_eq!(m4a.format, "isomp4/aac");
        assert!((m4a.duration_ms as i64 - 1000).abs() < 60, "{m4a:?}");
        let opus = probe(&fixture("../../assets/carts-demo/ding-1.opus"), 60.0).unwrap();
        assert_eq!(
            (opus.format.as_str(), opus.sample_rate),
            ("ogg/opus", 48_000)
        );
        assert!((opus.duration_ms as i64 - 546).abs() <= 25, "{opus:?}");
        // Too long, and not audio, are refused by name.
        assert_eq!(
            probe(&fixture("../feeds/tests/fixtures/tone.mp3"), 0.5).unwrap_err(),
            MediaError::TooLong(0.5)
        );
        assert!(matches!(
            probe(&Input::Bytes(Arc::from(&b"<html>no</html>"[..])), 60.0).unwrap_err(),
            MediaError::Unsupported(_)
        ));
    }

    #[test]
    fn a_files_own_title_and_artist_are_reported() {
        // ID3v2.3 before an MP3: TIT2 and TPE1 frames, ISO-8859-1.
        let frame = |id: &[u8], text: &str| {
            let mut f = id.to_vec();
            f.extend_from_slice(&((text.len() + 1) as u32).to_be_bytes());
            f.extend_from_slice(&[0, 0, 0]);
            f.extend_from_slice(text.as_bytes());
            f
        };
        let mut frames = frame(b"TIT2", "Caledonia");
        frames.extend(frame(b"TPE1", "Moira Fraser"));
        let n = frames.len() as u32;
        let mut id3 = b"ID3\x03\x00\x00".to_vec();
        id3.extend([(n >> 21) & 127, (n >> 14) & 127, (n >> 7) & 127, n & 127].map(|b| b as u8));
        id3.extend(frames);
        id3.extend(
            std::fs::read(format!(
                "{}/../feeds/tests/fixtures/tone.mp3",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap(),
        );
        let (_, report) = process_input(
            &Input::Bytes(Arc::from(id3)),
            Cursor::new(Vec::new()),
            Target::default(),
            60.0,
            u64::MAX,
        )
        .unwrap();
        assert_eq!(report.tags.title.as_deref(), Some("Caledonia"));
        assert_eq!(report.tags.artist.as_deref(), Some("Moira Fraser"));
        assert_eq!(report.tags.album, None);
        // Opus comments, as the second packet of an Ogg Opus stream carries them.
        let mut c = b"OpusTags".to_vec();
        c.extend(3u32.to_le_bytes());
        c.extend(b"lib");
        c.extend(2u32.to_le_bytes());
        for kv in ["title=Skye Boat", "ALBUM=Isles"] {
            c.extend((kv.len() as u32).to_le_bytes());
            c.extend(kv.as_bytes());
        }
        let t = Tags::from_comments(&c);
        assert_eq!(
            (t.title.as_deref(), t.album.as_deref(), t.artist),
            (Some("Skye Boat"), Some("Isles"), None)
        );
        // A truncated packet gives what it can and never panics.
        assert_eq!(Tags::from_comments(&c[..20]), Tags::default());
    }

    #[test]
    fn the_ceiling_holds_the_gain_back() {
        // A short, peaky click wants a big lift that the ceiling refuses.
        let wav = wav_sine(48_000, 1, 0.05, 1000.0, 0.9);
        let target = Target {
            lufs: -9.0,
            ceiling_dbtp: -1.0,
        };
        let (_, r) = process(&wav, target, DEFAULT_MAX_SECONDS).unwrap();
        assert!(r.true_peak_dbtp + r.play_gain_db <= -0.99, "{r:?}");
        assert!(r.result_lufs < -9.0, "{r:?}");
    }

    #[test]
    fn rubbish_silence_and_length_are_refused_by_name() {
        assert_eq!(
            process(b"", Target::default(), 10.0).unwrap_err(),
            MediaError::Empty
        );
        assert!(matches!(
            process(b"<html>not audio</html>", Target::default(), 10.0).unwrap_err(),
            MediaError::Unsupported(_)
        ));
        let silent = wav_sine(48_000, 2, 1.0, 1000.0, 0.0);
        assert_eq!(
            process(&silent, Target::default(), 10.0).unwrap_err(),
            MediaError::Silent
        );
        let long = wav_sine(8_000, 1, 3.0, 440.0, 0.5);
        assert_eq!(
            process(&long, Target::default(), 2.0).unwrap_err(),
            MediaError::TooLong(2.0)
        );
        // A truncated WAV is refused, not a crash.
        let wav = wav_sine(48_000, 2, 1.0, 1000.0, 0.5);
        assert!(process(&wav[..30], Target::default(), 10.0).is_err());
    }

    #[test]
    fn a_five_one_opus_is_downmixed_to_stereo() {
        // A 5.1 Ogg Opus (mapping family 1): the 1.2.0 demo pack's drum roll, kept as a fixture
        // because the 1.2.1 pack has no 5.1 file.
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/five-one-drumroll.opus"
        );
        let (pcm, fmt) = decode(&std::fs::read(path).unwrap(), DEFAULT_MAX_SECONDS).unwrap();
        assert_eq!((fmt.as_str(), pcm.channels), ("ogg/opus", 2));
        assert!((pcm.seconds() - 3.82).abs() < 0.05, "{}", pcm.seconds());
        let (l, r) = measure(&pcm).unwrap();
        assert!(l > -30.0 && r < 0.0, "{l} {r}");
        // A centre-only frame lands in both sides at -3 dB.
        let m = downmix_vorbis(&[0.0, 1.0, 0.0, 0.0, 0.0, 0.5], 6);
        assert!((m[0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6 && m[0] == m[1]);
    }

    #[test]
    fn the_demo_packs_ogg_opus_decodes() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/carts-demo/ding-1.opus"
        );
        let bytes = std::fs::read(path).unwrap();
        assert!(is_ogg_opus(&bytes));
        let (_, r) = process(&bytes, Target::default(), DEFAULT_MAX_SECONDS).unwrap();
        assert_eq!(r.format, "ogg/opus");
        assert_eq!(r.sample_rate, 48_000);
        // The 1.2.1 pack's ding: 0.55 s, at about -16 LUFS with peaks well under -1 dBTP.
        assert!((r.duration_ms as i64 - 546).abs() <= 25, "{r:?}");
        assert!((r.integrated_lufs - -16.0).abs() < 1.0, "{r:?}");
        assert!(r.true_peak_dbtp < -0.5, "{r:?}");
    }
}
