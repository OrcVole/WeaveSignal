// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The control plane's link to the desk: the desk's control socket, one JSON object per line
//! each way (ADR-0088). The link asks for the desk's status every `poll_ms` and passes on
//! commands (on air, mute, cue, talk); a desk that does not answer is reported, not hidden,
//! and the link keeps trying. The cart wall fires and stops its carts through it too, and
//! reads the play events the desk keeps for the per-play log (ADR-0117).

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use uuid::Uuid;
use weavesignal_proto::Role;

use weavesignal_model::carts::CartMode;

/// How long one request may take before the desk counts as not answering.
const TIMEOUT: Duration = Duration::from_secs(2);

/// A person as the desk reports them.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskPerson {
    pub identity: String,
    #[serde(default)]
    pub name: String,
    pub role: Role,
    pub on_air: bool,
    #[serde(default)]
    pub mute: bool,
    #[serde(default)]
    pub cue: bool,
    pub talk: bool,
    #[serde(default)]
    pub talk_to: Option<String>,
    pub present: bool,
    #[serde(default)]
    pub away_ms: Option<u64>,
    pub linked: bool,
    #[serde(default)]
    pub lufs: Option<f32>,
    #[serde(default)]
    pub lufs_peak: Option<f32>,
    /// A host's own studio (ADR-0280): how it came in and what the leveller does; absent for a
    /// person in the room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<DeskSource>,
}

/// A host's own studio as the desk reports it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskSource {
    /// `icecast`, `srt`, `whip`, `bridge` or `vban` (the host's software), or `pull` (the station opened it).
    pub way: String,
    /// What the host's software sends, as the ingest read it (`mp3 44.1 kHz stereo`).
    pub format: String,
    /// The show key's public id.
    pub key: String,
    /// The show's slug.
    pub show: String,
    /// How long the desk has had it, unbroken: its steady time.
    pub connected_ms: u64,
    /// What the leveller is doing to bring it to the desk's level, in dB (±12).
    pub leveller_db: f32,
    /// Its own level over the leveller's ten seconds, before the gain, in dBFS RMS; `None`
    /// until it has sounded.
    #[serde(default)]
    pub level_db: Option<f32>,
    /// Its monitor link is open: the desk is making its monitor mix (someone listens).
    #[serde(default)]
    pub monitor: bool,
    /// Its clock against the desk's in ppm, as the desk follows it (Phase 17g); `None` before
    /// the first estimate or from a desk that does not follow.
    #[serde(default)]
    pub clock_ppm: Option<f32>,
    /// Times it was placed afresh since it connected (a gap, or drift past the cushion).
    #[serde(default)]
    pub replaced: u64,
    /// For VBAN: packets lost on the way, filled with silence.
    #[serde(default)]
    pub lost: u64,
}

/// Whether playout is connected to the desk's programme output.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct PlayoutLink {
    pub connected: bool,
    pub for_ms: Option<u64>,
}

/// The profanity delay between the desk and playout, as the desk reports it.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DeskDelay {
    /// How far behind the programme listeners are now.
    pub delay_ms: u32,
    /// What it builds back up to; 0 when the delay is off.
    pub target_ms: u32,
    /// Building back up after a dump or a start; the desk refuses a dump meanwhile.
    pub rebuilding: bool,
    /// Dumps since the desk started.
    #[serde(default)]
    pub dumps: u64,
    /// How long ago the last dump was.
    #[serde(default)]
    pub dumped_ms_ago: Option<u64>,
}

/// Which of the desk's cart players a cart sounds in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Pool {
    /// Eight players for one-shots and sweepers.
    Shot,
    /// Two for beds: they loop, and dip under an open microphone.
    Bed,
}

impl Pool {
    pub fn of(mode: CartMode) -> Pool {
        match mode {
            CartMode::Bed => Pool::Bed,
            CartMode::OneShot | CartMode::Sweeper => Pool::Shot,
        }
    }
}

/// One cart sounding at the desk.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskSounding {
    pub cart: String,
    pub pool: Pool,
    pub player: u8,
    pub mode: CartMode,
    /// In the presenters' ears only, not on air.
    pub cue: bool,
    /// The play's number, as its play events carry it.
    pub play: u64,
    pub elapsed_ms: u64,
    pub remaining_ms: Option<u64>,
    #[serde(rename = "loop")]
    pub looping: bool,
    pub stopping: bool,
    #[serde(default)]
    pub ducked: bool,
}

/// The carts in the desk's status.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskCarts {
    /// Beds on air are dipped (a microphone open on air, or a sweeper sounding).
    pub ducked: bool,
    pub mic_open: bool,
    pub sounding: Vec<DeskSounding>,
    /// The number of the desk's last play event.
    pub play_seq: u64,
    /// When the desk started: a desk that started again numbers its events from 1 again.
    #[serde(default)]
    pub started_ms: u64,
}

/// A cart fired or ended at the desk: what the per-play log records.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct PlayEvent {
    /// The event's number at the desk (it starts again when the desk does).
    pub seq: u64,
    /// The play it belongs to: a fire and its end share it.
    pub play: u64,
    /// `fired` or `ended`.
    pub event: String,
    pub cart: String,
    pub mode: CartMode,
    pub pool: Pool,
    pub player: u8,
    /// Cued into the presenters' ears, not aired.
    pub cue: bool,
    /// When, in ms since the Unix epoch, at the desk; listeners hear it the delay later.
    pub at_ms: u64,
    /// How long it sounded (an end only).
    #[serde(default)]
    pub played_ms: Option<u64>,
    /// `ran_out`, `stopped` or `failed` (an end only).
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

/// Where a fired cart sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeskFired {
    pub pool: Pool,
    pub player: u8,
    pub play: u64,
}

/// The video path as the desk reports it (M5, ADR-0009): absent with video off.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskVideo {
    /// Who chooses the picture: `{"mode": "auto"}`, `{"mode": "slate"}` (F7), or
    /// `{"mode": "person", "identity": …}`.
    #[serde(default)]
    pub mode: serde_json::Value,
    /// What is on air: `slate` or `person` (with `identity`).
    #[serde(default)]
    pub shot: String,
    #[serde(default)]
    pub identity: Option<String>,
    /// Whose camera has a picture at the desk.
    #[serde(default)]
    pub cameras: Vec<String>,
    /// The encoders and the HLS writer are running.
    #[serde(default)]
    pub hls: bool,
    /// The programme picture is published into the room.
    #[serde(default)]
    pub room: bool,
    /// The slate has a picture (ADR-0010).
    #[serde(default)]
    pub still: bool,
    /// RTMP out (ADR-0230, `rtmp-out`): each destination (never its key) and the encoders;
    /// `None` from a desk without it.
    #[serde(default)]
    pub rtmp: Option<DeskRtmp>,
}

// --- rtmp-out ---------------------------------------------------------------------------

/// RTMP out as the desk reports it (ADR-0230).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskRtmp {
    /// The name of the set of destinations the desk holds (the control plane's; `None` until
    /// it is sent one).
    #[serde(default)]
    pub set: Option<String>,
    #[serde(default)]
    pub destinations: Vec<DeskRtmpDestination>,
    /// The encoders running now: one per profile in use.
    #[serde(default)]
    pub encoders: Vec<DeskRtmpEncoder>,
}

/// One destination at the desk.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskRtmpDestination {
    pub name: String,
    /// `compatible` or `open`.
    #[serde(default)]
    pub profile: String,
    #[serde(default)]
    pub enabled: bool,
    /// `off`, `waiting` (for its encoder's first keyframe), `connecting`, `live` or
    /// `retrying`.
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub connected: bool,
    #[serde(default)]
    pub connected_ms: Option<u64>,
    /// The last failure, with the stream key cut out.
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub last_error_ms_ago: Option<u64>,
    /// Bytes sent on this connection, and since the desk started.
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub bytes_total: u64,
    #[serde(default)]
    pub connects: u32,
    #[serde(default)]
    pub retry_in_ms: Option<u64>,
}

/// One RTMP encoder at the desk.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskRtmpEncoder {
    /// `compatible` or `open`.
    pub profile: String,
    /// `openh264` or `nvenc` (H.264); `svt` or `nvenc` (AV1).
    pub encoder: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub video_kbps: u32,
    #[serde(default)]
    pub ready: bool,
}

/// The station's mode as playout runs it (`programme.mode`, ADR-0045): `live`, the desk first
/// with automation on dead air, or `auto`, automation only (ADR-0183's AUTO lamp).
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum StationMode {
    #[default]
    Live,
    Auto,
}

impl StationMode {
    /// The settings' word (`live` or `auto`, as `put_settings` checks it).
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "live" => Some(StationMode::Live),
            "auto" => Some(StationMode::Auto),
            _ => None,
        }
    }
}

/// Which studio a desk mixes (1.3.0, rehearsal): the live studio, whose programme goes to
/// playout, or the rehearsal studio, built with no way to the air. The desk reports it as
/// `desk_mode` in its status (`mode` there is the station's mode, [`StationMode`]); a desk that
/// does not report one is a live desk from before rehearsal.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum DeskMode {
    #[default]
    Live,
    Rehearsal,
}

impl DeskMode {
    pub fn word(self) -> &'static str {
        match self {
            DeskMode::Live => "live",
            DeskMode::Rehearsal => "rehearsal",
        }
    }
}

/// The desk's answer to `status`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskStatus {
    pub people: Vec<DeskPerson>,
    #[serde(default)]
    pub playout: PlayoutLink,
    /// The station's mode as the desk was last told it (it starts live); `None` from a desk
    /// too old to take it.
    #[serde(default)]
    pub mode: Option<StationMode>,
    /// The profanity delay; `None` from a desk too old to have one.
    #[serde(default)]
    pub delay: Option<DeskDelay>,
    /// The carts sounding; `None` from a desk too old to play them.
    #[serde(default)]
    pub carts: Option<DeskCarts>,
    /// The video path; `None` with video off (or from a desk without it).
    #[serde(default)]
    pub video: Option<DeskVideo>,
    /// VBAN out (Phase 17g); `None` from a desk too old to send it.
    #[serde(default)]
    pub kit: Option<DeskKit>,
    /// The phone line's booths and keys (17f); `None` from a desk without it or with it off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<DeskPhone>,
    /// Which studio the desk mixes; absent from a desk before rehearsal, which is a live desk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desk_mode: Option<DeskMode>,
    /// When the desk was built (ms since the Unix epoch): a new value is a desk that started
    /// again. Absent from a desk before 1.3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_ms: Option<u64>,
}

/// The presenter kit's outputs as the desk holds them.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskKit {
    /// The set the control plane last sent (a digest); `None` before any.
    #[serde(default)]
    pub set: Option<String>,
    #[serde(default)]
    pub outs: Vec<DeskKitOut>,
}

/// One VBAN out.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskKitOut {
    pub name: String,
    pub address: String,
    pub source: String,
    /// Packets sent since it started.
    #[serde(default)]
    pub packets: u64,
    /// Blocks the mixing pass could not hand it (its sender fell behind).
    #[serde(default)]
    pub dropped: u64,
    /// Why it is not sending, when it is not (`its source is not at the desk`, a socket error).
    #[serde(default)]
    pub problem: Option<String>,
}

/// The phone line as the desk reports it (17f): every phone booth it has found, and the keys
/// it has seen since `after` (the control plane asks for keys after the last it acted on).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskPhone {
    #[serde(default)]
    pub booths: Vec<DeskPhoneBooth>,
    /// The keys pressed, oldest first, each numbered by the desk ([`crate::phone::gate::PhoneKey`]).
    #[serde(default)]
    pub keys: Vec<crate::phone::gate::PhoneKey>,
}

/// One phone booth at the desk.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, utoipa::ToSchema)]
pub struct DeskPhoneBooth {
    /// The caller's person key, `phone-<random>`.
    pub person: String,
    /// The last characters of the From user, from the booth's name (at most four).
    #[serde(default)]
    pub tail: String,
    /// LiveKit's identity for the caller (`sip_` and 16 hex digits): read only to make the ban
    /// key; never sent on by the control plane, never logged.
    #[serde(default, skip_serializing)]
    pub sip_identity: String,
    /// The desk has subscribed (the call is answered).
    #[serde(default)]
    pub answered: bool,
    /// Their sound reaches the queue (`phone_admit` was sent).
    #[serde(default)]
    pub admitted: bool,
    /// The words' version now playing into their return, if any.
    #[serde(default)]
    pub words_playing: Option<String>,
    /// How many plays of the words have finished.
    #[serde(default)]
    pub words_done: u32,
}

/// A command for the desk; the socket's own words.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum DeskCommand {
    OnAir {
        identity: String,
        on: bool,
        /// Fade over this many milliseconds instead of switching at once: the schedule's moves
        /// (the post, a grace's end, End show passing the air) ask for it, a person's press never
        /// does. Absent is at once. A desk before 1.1 does not know the field.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fade_ms: Option<u32>,
    },
    Mute {
        identity: String,
        on: bool,
    },
    Cue {
        identity: String,
        on: bool,
    },
    Talk {
        identity: String,
        on: bool,
    },
    TalkTo {
        identity: String,
        to: String,
        on: bool,
    },
    /// Dump the profanity delay (`Del Del`): listeners jump to the live programme, and the
    /// delay builds back up. Allowed while it rebuilds; refused only when nothing is held.
    Dump,
    /// Who chooses the picture (video on): `auto` follows the audio, `slate` holds the slate
    /// (the desk's F7), `person` holds one camera.
    Picture {
        mode: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        identity: Option<String>,
    },
    /// A line over the picture for `ms` (a featured chat message); `text` empty takes it down.
    Caption {
        #[serde(default)]
        text: Option<String>,
        #[serde(default = "caption_ms")]
        ms: u32,
    },
    /// The slate's text (ADR-0010), from what playout says is playing.
    NowPlaying {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        station: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        show: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        artist: Option<String>,
    },
    /// The station's mode (ADR-0045): in auto mode the video's sound is playout's feed whoever
    /// is live at the desk (ADR-0172). Sent when the desk's status says another.
    Mode {
        mode: StationMode,
    },
}

impl DeskCommand {
    /// The person the command acts on; none for a dump.
    pub fn identity(&self) -> Option<&str> {
        match self {
            DeskCommand::OnAir { identity, .. }
            | DeskCommand::Mute { identity, .. }
            | DeskCommand::Cue { identity, .. }
            | DeskCommand::Talk { identity, .. }
            | DeskCommand::TalkTo { identity, .. } => Some(identity),
            DeskCommand::Picture { identity, .. } => identity.as_deref(),
            DeskCommand::Dump
            | DeskCommand::NowPlaying { .. }
            | DeskCommand::Caption { .. }
            | DeskCommand::Mode { .. } => None,
        }
    }
}

fn caption_ms() -> u32 {
    8_000
}

#[derive(Debug, thiserror::Error)]
pub enum DeskError {
    #[error("the desk's control socket is not configured (`desk.socket`)")]
    NotConfigured,
    #[error("the desk is not answering on {path}: {reason}")]
    Unreachable { path: String, reason: String },
    #[error("the desk refused: {0}")]
    Refused(String),
    /// A refusal with the desk's word for it (`busy`, `missing`, `invalid`, `decode`).
    #[error("the desk refused: {message}")]
    Rejected { code: String, message: String },
    /// The desk on this socket mixes the other studio: nothing is sent to it (1.3.0). A
    /// rehearsal link never drives a live desk, and the live link never drives a rehearsal desk.
    #[error(
        "the desk on {path} is a {found} desk, not the {expected} desk this link drives; nothing was sent"
    )]
    WrongMode {
        path: String,
        expected: &'static str,
        found: &'static str,
    },
}

#[derive(Deserialize, utoipa::ToSchema)]
struct Reply {
    ok: bool,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    people: Option<Vec<DeskPerson>>,
    #[serde(default)]
    playout: Option<PlayoutLink>,
    #[serde(default)]
    mode: Option<StationMode>,
    #[serde(default)]
    delay: Option<DeskDelay>,
    #[serde(default)]
    carts: Option<DeskCarts>,
    #[serde(default)]
    video: Option<DeskVideo>,
    #[serde(default)]
    kit: Option<DeskKit>,
    phone: Option<DeskPhone>,
    #[serde(default)]
    desk_mode: Option<DeskMode>,
    #[serde(default)]
    started_ms: Option<u64>,
    #[serde(default)]
    pool: Option<Pool>,
    #[serde(default)]
    player: Option<u8>,
    #[serde(default)]
    play: Option<u64>,
    #[serde(default)]
    stopped: Option<usize>,
    #[serde(default)]
    plays: Option<Vec<PlayEvent>>,
    #[serde(default)]
    thumbs: Option<std::collections::BTreeMap<String, String>>,
}

impl Reply {
    fn refused(self) -> DeskError {
        let message = self.error.unwrap_or_default();
        match self.code {
            Some(code) => DeskError::Rejected { code, message },
            None => DeskError::Refused(message),
        }
    }
}

struct Conn {
    read: BufReader<OwnedReadHalf>,
    write: OwnedWriteHalf,
    /// This connection's desk has said which studio it mixes, and it is the one expected.
    checked: bool,
}

impl Conn {
    async fn round_trip(&mut self, line: &str) -> Result<Reply, String> {
        self.write
            .write_all(format!("{line}\n").as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        let mut answer = String::new();
        let n = self
            .read
            .read_line(&mut answer)
            .await
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("the desk closed the connection".to_owned());
        }
        serde_json::from_str::<Reply>(&answer).map_err(|e| format!("not a reply: {e}"))
    }
}

/// The status request, as sent.
const STATUS: &str = r#"{"op":"status"}"#;

/// Why an exchange failed.
enum Fail {
    Io(String),
    /// The desk mixes the other studio.
    Wrong(DeskMode),
}

/// One connection to the desk's control socket, made again after any failure. Each connection
/// is checked before anything but `status` is sent on it: the desk must say it mixes the studio
/// this link drives (`desk_mode`), so a rehearsal link never drives a live desk, and the live
/// link never drives a rehearsal desk (1.3.0). A desk that says nothing is a live desk from
/// before rehearsal: the live link takes it, the rehearsal link refuses it.
pub struct DeskClient {
    path: Option<PathBuf>,
    expect: DeskMode,
    conn: tokio::sync::Mutex<Option<Conn>>,
}

impl DeskClient {
    /// The link to the live desk.
    pub fn new(path: Option<&Path>) -> Self {
        DeskClient {
            path: path.map(Path::to_path_buf),
            expect: DeskMode::Live,
            conn: tokio::sync::Mutex::new(None),
        }
    }

    /// The link to the rehearsal desk (1.3.0): it sends nothing to a desk that does not say it
    /// is one.
    pub fn rehearsal(path: Option<&Path>) -> Self {
        DeskClient {
            expect: DeskMode::Rehearsal,
            ..DeskClient::new(path)
        }
    }

    /// The studio this link drives.
    pub fn expects(&self) -> DeskMode {
        self.expect
    }

    pub fn configured(&self) -> bool {
        self.path.is_some()
    }

    /// `Ok` when a status reply's desk mixes the studio this link drives.
    fn check(&self, r: &Reply) -> Result<(), Fail> {
        let found = r.desk_mode.unwrap_or_default();
        if found == self.expect {
            Ok(())
        } else {
            Err(Fail::Wrong(found))
        }
    }

    async fn ask(&self, line: &str) -> Result<Reply, DeskError> {
        let Some(path) = &self.path else {
            return Err(DeskError::NotConfigured);
        };
        let unreachable = |reason: String| DeskError::Unreachable {
            path: path.display().to_string(),
            reason,
        };
        let mut guard = self.conn.lock().await;
        let exchange = async {
            if guard.is_none() {
                let stream = UnixStream::connect(path)
                    .await
                    .map_err(|e| Fail::Io(e.to_string()))?;
                let (r, w) = stream.into_split();
                *guard = Some(Conn {
                    read: BufReader::new(r),
                    write: w,
                    checked: false,
                });
            }
            let conn = guard.as_mut().expect("connected above");
            let is_status = line == STATUS;
            if !conn.checked && !is_status {
                let r = conn.round_trip(STATUS).await.map_err(Fail::Io)?;
                if !r.ok {
                    return Err(Fail::Io(format!(
                        "the desk did not say which studio it mixes: {}",
                        r.error.unwrap_or_default()
                    )));
                }
                self.check(&r)?;
                conn.checked = true;
            }
            let r = conn.round_trip(line).await.map_err(Fail::Io)?;
            if is_status && r.ok {
                self.check(&r)?;
                conn.checked = true;
            }
            Ok(r)
        };
        match tokio::time::timeout(TIMEOUT, exchange).await {
            Ok(Ok(reply)) => Ok(reply),
            Ok(Err(Fail::Io(reason))) => {
                *guard = None;
                Err(unreachable(reason))
            }
            Ok(Err(Fail::Wrong(found))) => {
                *guard = None;
                tracing::warn!(
                    socket = %path.display(), expected = self.expect.word(), found = found.word(),
                    "the desk on this socket mixes the other studio; nothing is sent to it"
                );
                Err(DeskError::WrongMode {
                    path: path.display().to_string(),
                    expected: self.expect.word(),
                    found: found.word(),
                })
            }
            Err(_) => {
                *guard = None;
                Err(unreachable(format!("no answer in {} s", TIMEOUT.as_secs())))
            }
        }
    }

    /// Everyone at the desk, and the playout link.
    pub async fn status(&self) -> Result<DeskStatus, DeskError> {
        let r = self.ask(STATUS).await?;
        if !r.ok {
            return Err(DeskError::Refused(r.error.unwrap_or_default()));
        }
        Ok(DeskStatus {
            people: r.people.unwrap_or_default(),
            playout: r.playout.unwrap_or_default(),
            mode: r.mode,
            delay: r.delay,
            carts: r.carts,
            video: r.video,
            kit: r.kit,
            phone: r.phone,
            desk_mode: r.desk_mode,
            started_ms: r.started_ms,
        })
    }

    pub async fn send(&self, cmd: &DeskCommand) -> Result<(), DeskError> {
        let line = serde_json::to_string(cmd).expect("commands serialise");
        let r = self.ask(&line).await?;
        if r.ok { Ok(()) } else { Err(r.refused()) }
    }

    async fn ask_ok(&self, req: serde_json::Value) -> Result<Reply, DeskError> {
        let r = self.ask(&req.to_string()).await?;
        if r.ok { Ok(r) } else { Err(r.refused()) }
    }

    /// RTMP out's destinations, with their keys (`rtmp-out`): a request of its own, never a
    /// [`DeskCommand`], so no key is ever in the API's description or a command's echo.
    pub async fn rtmp_set(&self, request: serde_json::Value) -> Result<(), DeskError> {
        self.ask_ok(request).await.map(|_| ())
    }

    /// Fire a cart at the desk: its file (a name the media worker gave it) at its stored gain,
    /// on air or cued into the presenters' ears.
    pub async fn cart_fire(
        &self,
        cart: Uuid,
        file: &str,
        gain_db: f32,
        mode: CartMode,
        cue: bool,
        duration_ms: u32,
    ) -> Result<DeskFired, DeskError> {
        let r = self
            .ask_ok(serde_json::json!({
                "op": "cart_fire", "cart": cart.hyphenated().to_string(), "file": file,
                "gain_db": gain_db, "mode": mode, "cue": cue,
                "duration_ms": (mode != CartMode::Bed).then_some(duration_ms),
            }))
            .await?;
        match (r.pool, r.player, r.play) {
            (Some(pool), Some(player), Some(play)) => Ok(DeskFired { pool, player, play }),
            _ => Err(DeskError::Refused(
                "a fire answer without its player".into(),
            )),
        }
    }

    /// Fade out every player sounding a cart; how many.
    pub async fn cart_stop(&self, cart: Uuid) -> Result<usize, DeskError> {
        let r = self
            .ask_ok(serde_json::json!({"op": "cart_stop", "cart": cart.hyphenated().to_string()}))
            .await?;
        Ok(r.stopped.unwrap_or(0))
    }

    /// Fade out every cart (`cue`: only the cued, or only those on air); how many.
    pub async fn cart_stop_all(&self, cue: Option<bool>) -> Result<usize, DeskError> {
        let r = self
            .ask_ok(serde_json::json!({"op": "cart_stop_all", "cue": cue}))
            .await?;
        Ok(r.stopped.unwrap_or(0))
    }

    /// A small JPEG of each camera the desk sees, by identity, in base64 (video on).
    pub async fn thumbs(&self) -> Result<std::collections::BTreeMap<String, String>, DeskError> {
        let r = self.ask_ok(serde_json::json!({"op": "thumbs"})).await?;
        Ok(r.thumbs.unwrap_or_default())
    }

    /// Play the phone words into a phone caller's return (17f): `file` in the phone-words
    /// directory at `gain_db` (the media worker's play gain for a station's own recording, 0 for
    /// the shipped one), `version` the words' version, which the desk reports back with each key. A
    /// request of its own, never a [`DeskCommand`], so the API's desk commands cannot pass the
    /// gate.
    pub async fn phone_words(
        &self,
        person: &str,
        file: &str,
        version: &str,
        gain_db: f32,
    ) -> Result<(), DeskError> {
        self.ask_ok(serde_json::json!({
            "op": "phone_words", "person": person, "file": file, "version": version,
            "gain_db": gain_db,
        }))
        .await
        .map(|_| ())
    }

    /// Let a phone caller's sound in (17f): the gate is passed; they join the queue as a caller.
    pub async fn phone_admit(&self, person: &str) -> Result<(), DeskError> {
        self.ask_ok(serde_json::json!({"op": "phone_admit", "person": person}))
            .await
            .map(|_| ())
    }

    /// End a phone call that never reached the queue (17f): no key, timed out, refused.
    pub async fn phone_hang_up(&self, person: &str) -> Result<(), DeskError> {
        self.ask_ok(serde_json::json!({"op": "phone_hang_up", "person": person}))
            .await
            .map(|_| ())
    }

    /// The desk's play events after `after`, oldest first.
    pub async fn cart_plays(&self, after: u64) -> Result<Vec<PlayEvent>, DeskError> {
        let r = self
            .ask_ok(serde_json::json!({"op": "cart_plays", "after": after}))
            .await?;
        Ok(r.plays.unwrap_or_default())
    }
}

#[cfg(test)]
pub(crate) mod fake {
    //! A desk that speaks the socket's cart words, for tests: it keeps what is sounding and the
    //! play events, and never plays a sound.

    use std::sync::{Arc, Mutex};

    use serde_json::{Value, json};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixListener;

    #[derive(Default)]
    pub struct FakeDesk {
        /// Every request, as sent.
        pub lines: Vec<Value>,
        /// (cart, pool, player, mode, cue, play, stopping)
        pub sounding: Vec<(String, String, u8, String, bool, u64, bool)>,
        pub mic_open: bool,
        /// File names it says are not in its cart directory.
        pub missing: Vec<String>,
        pub plays: Vec<Value>,
        play: u64,
        /// The station's mode as it was last told (`None`: a desk too old to report one).
        pub mode: Option<String>,
        /// The people it reports (`identity`, `role`, `on_air`): empty unless a test adds some.
        pub people: Vec<Value>,
        /// What the profanity delay holds, when a test sets one.
        pub delay_ms: Option<u32>,
        /// The picture's mode as the desk reports it (`{"mode": "auto"}`); `None`: video off.
        pub video: Option<Value>,
        /// The phone line as the desk reports it (17f); `None`: no phone line.
        pub phone: Option<Value>,
        /// Which studio it says it mixes (`live`, `rehearsal`); `None`: a desk before rehearsal.
        pub desk_mode: Option<String>,
        /// When it says it was built; a test sets a new value to play a desk that started again.
        pub started_ms: Option<u64>,
    }

    impl FakeDesk {
        /// Ops sent, in order.
        pub fn ops(&self) -> Vec<String> {
            self.lines
                .iter()
                .filter(|l| l["op"] != "status" && l["op"] != "cart_plays")
                .map(|l| l["op"].as_str().unwrap_or_default().to_owned())
                .collect()
        }

        /// The fading carts end, as the desk's pass would end them.
        pub fn finish_fades(&mut self) {
            let gone: Vec<_> = self.sounding.iter().filter(|s| s.6).cloned().collect();
            self.sounding.retain(|s| !s.6);
            for s in gone {
                self.event("ended", &s.0, &s.3, s.4, s.5, Some("stopped"));
            }
        }

        /// One play ends as the desk's pass would end it: `ran_out`, `stopped` or `failed`.
        pub fn end_play(&mut self, play: u64, end: &str) {
            let Some(at) = self.sounding.iter().position(|s| s.5 == play) else {
                return;
            };
            let s = self.sounding.remove(at);
            self.event("ended", &s.0, &s.3, s.4, s.5, Some(end));
        }

        /// The desk starts again: nothing sounds, and it numbers its plays and events from 1.
        pub fn restart(&mut self, started_ms: u64) {
            self.sounding.clear();
            self.plays.clear();
            self.play = 0;
            self.started_ms = Some(started_ms);
        }

        /// The play number the desk gave the last fire.
        pub fn last_play(&self) -> u64 {
            self.play
        }

        fn event(
            &mut self,
            kind: &str,
            cart: &str,
            mode: &str,
            cue: bool,
            play: u64,
            end: Option<&str>,
        ) {
            let seq = self.plays.len() as u64 + 1;
            let pool = if mode == "bed" { "bed" } else { "shot" };
            self.plays.push(
                json!({"seq": seq, "play": play, "event": kind, "cart": cart,
                "mode": mode, "pool": pool, "player": 1, "cue": cue, "at_ms": 1_000 + seq,
                "played_ms": if kind == "ended" { Some(500) } else { None },
                "end": end,
                "error": (end == Some("failed")).then_some("the file could not be decoded")}),
            );
        }

        fn answer(&mut self, v: &Value) -> Value {
            self.lines.push(v.clone());
            match v["op"].as_str().unwrap_or_default() {
                "status" => {
                    let sweeping = self
                        .sounding
                        .iter()
                        .any(|s| s.3 == "sweeper" && !s.4 && !s.6);
                    let sounding: Vec<Value> = self
                        .sounding
                        .iter()
                        .map(|s| {
                            json!({"cart": s.0, "pool": s.1, "player": s.2, "mode": s.3,
                                "cue": s.4, "play": s.5, "elapsed_ms": 500,
                                "remaining_ms": if s.3 == "bed" { None } else { Some(2_500) },
                                "loop": s.3 == "bed", "stopping": s.6})
                        })
                        .collect();
                    let delay = self
                        .delay_ms
                        .map(|d| json!({"delay_ms": d, "target_ms": 8_000, "rebuilding": false}));
                    let video = self.video.as_ref().map(|mode| {
                        json!({"mode": mode, "shot": "slate", "cameras": [], "hls": true,
                            "room": true, "still": false})
                    });
                    json!({"ok": true, "people": self.people, "playout": {"connected": true, "for_ms": 10},
                        "mode": self.mode, "delay": delay, "video": video, "phone": self.phone,
                        "desk_mode": self.desk_mode, "started_ms": self.started_ms,
                        "carts": {"ducked": self.mic_open || sweeping, "mic_open": self.mic_open,
                            "sounding": sounding, "play_seq": self.plays.len(),
                            "started_ms": self.started_ms.unwrap_or(0)}})
                }
                "cart_fire" => {
                    let file = v["file"].as_str().unwrap_or_default();
                    if self.missing.iter().any(|m| m == file) {
                        return json!({"ok": false, "code": "missing", "error": "no file"});
                    }
                    let mode = v["mode"].as_str().unwrap_or_default().to_owned();
                    let (pool, max) = if mode == "bed" {
                        ("bed", 2)
                    } else {
                        ("shot", 8)
                    };
                    let used: Vec<u8> = self
                        .sounding
                        .iter()
                        .filter(|s| s.1 == pool)
                        .map(|s| s.2)
                        .collect();
                    let Some(n) = (1..=max).find(|n| !used.contains(n)) else {
                        return json!({"ok": false, "code": "busy", "error": "every player"});
                    };
                    self.play += 1;
                    let cart = v["cart"].as_str().unwrap_or_default().to_owned();
                    let cue = v["cue"].as_bool().unwrap_or(false);
                    self.sounding.push((
                        cart.clone(),
                        pool.into(),
                        n,
                        mode.clone(),
                        cue,
                        self.play,
                        false,
                    ));
                    self.event("fired", &cart, &mode, cue, self.play, None);
                    json!({"ok": true, "pool": pool, "player": n, "play": self.play})
                }
                "cart_stop" => {
                    let mut n = 0;
                    for s in self.sounding.iter_mut().filter(|s| s.0 == v["cart"]) {
                        s.6 = true;
                        n += 1;
                    }
                    json!({"ok": true, "stopped": n})
                }
                "cart_stop_all" => {
                    let only = v["cue"].as_bool();
                    let mut n = 0;
                    for s in self
                        .sounding
                        .iter_mut()
                        .filter(|s| only.is_none_or(|c| s.4 == c) && !s.6)
                    {
                        s.6 = true;
                        n += 1;
                    }
                    json!({"ok": true, "stopped": n})
                }
                "on_air" | "mute" => {
                    let on = v["on"].as_bool().unwrap_or(false);
                    let field = v["op"].as_str().unwrap_or_default().to_owned();
                    for p in self
                        .people
                        .iter_mut()
                        .filter(|p| p["identity"] == v["identity"])
                    {
                        p[field.as_str()] = json!(on);
                    }
                    json!({"ok": true})
                }
                "picture" if self.video.is_some() => {
                    let mut mode = json!({"mode": v["mode"]});
                    if !v["identity"].is_null() {
                        mode["identity"] = v["identity"].clone();
                    }
                    self.video = Some(mode);
                    json!({"ok": true})
                }
                "mode" if self.mode.is_some() => {
                    self.mode = v["mode"].as_str().map(str::to_owned);
                    json!({"ok": true})
                }
                "mode" => json!({"ok": false, "error": "not a request: unknown variant `mode`"}),
                "cart_plays" => {
                    let after = v["after"].as_u64().unwrap_or(0);
                    let plays: Vec<&Value> = self
                        .plays
                        .iter()
                        .filter(|p| p["seq"].as_u64().unwrap_or(0) > after)
                        .collect();
                    json!({"ok": true, "plays": plays})
                }
                _ => json!({"ok": true}),
            }
        }
    }

    pub fn spawn(path: &std::path::Path) -> Arc<Mutex<FakeDesk>> {
        let state = Arc::new(Mutex::new(FakeDesk::default()));
        let listener = UnixListener::bind(path).unwrap();
        let st = state.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let st = st.clone();
                tokio::spawn(async move {
                    let (r, mut w) = stream.into_split();
                    let mut lines = BufReader::new(r).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        let v: Value = serde_json::from_str(&line).unwrap();
                        let answer = st.lock().unwrap().answer(&v);
                        w.write_all(format!("{answer}\n").as_bytes()).await.unwrap();
                    }
                });
            }
        });
        state
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokio::net::UnixListener;

    /// A desk that answers `status` with one person and takes any command for a known one.
    async fn fake_desk(path: &Path) {
        let listener = UnixListener::bind(path).unwrap();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let (r, mut w) = stream.into_split();
                    let mut lines = BufReader::new(r).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
                        let answer = match v["op"].as_str().unwrap() {
                            "status" => serde_json::json!({"ok": true, "people": [{
                                "identity": "eilidh", "name": "Eilidh Fraser-MacLeod",
                                "role": "presenter", "on_air": true, "mute": false, "cue": false,
                                "talk": false, "talk_to": null, "present": true, "away_ms": null,
                                "linked": true, "lufs": -22.6, "lufs_peak": -19.8}],
                                "playout": {"connected": true, "for_ms": 1200}}),
                            _ if v["identity"] == "eilidh" => serde_json::json!({"ok": true}),
                            _ => {
                                serde_json::json!({"ok": false, "error": "`x` is not at the desk"})
                            }
                        };
                        w.write_all(format!("{answer}\n").as_bytes()).await.unwrap();
                    }
                });
            }
        });
    }

    #[tokio::test]
    async fn status_and_commands_go_over_json_lines() {
        let dir = tempdir();
        let path = dir.join("desk.sock");
        fake_desk(&path).await;
        let desk = DeskClient::new(Some(&path));
        let st = desk.status().await.unwrap();
        assert_eq!(st.people[0].name, "Eilidh Fraser-MacLeod");
        assert_eq!(st.people[0].lufs, Some(-22.6));
        assert!(st.playout.connected);
        desk.send(&DeskCommand::Mute {
            identity: "eilidh".into(),
            on: true,
        })
        .await
        .unwrap();
        let refused = desk
            .send(&DeskCommand::OnAir {
                identity: "x".into(),
                on: true,
                fade_ms: None,
            })
            .await;
        assert!(matches!(refused, Err(DeskError::Refused(e)) if e.contains("not at the desk")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn the_phone_requests_and_status_go_over_json_lines() {
        let dir = tempdir();
        let path = dir.join("desk.sock");
        let fake = super::fake::spawn(&path);
        fake.lock().unwrap().phone = Some(serde_json::json!({
            "booths": [{"person": "phone-Xk3pQ9mZr2Ta", "tail": "0123",
                "sip_identity": "sip_a8acc3a90a7b4e4d", "answered": true, "admitted": false,
                "words_playing": "0123456789abcdef", "words_done": 1}],
            "keys": [{"seq": 7, "person": "phone-Xk3pQ9mZr2Ta", "code": 1,
                "words_version": "0123456789abcdef"}]
        }));
        let desk = DeskClient::new(Some(&path));
        let st = desk.status().await.unwrap();
        let phone = st.phone.as_ref().unwrap();
        assert_eq!(phone.booths[0].sip_identity, "sip_a8acc3a90a7b4e4d");
        assert_eq!(phone.booths[0].words_done, 1);
        assert_eq!(phone.keys[0].seq, 7);
        // LiveKit's identity is read, never passed on.
        let out = serde_json::to_string(&st).unwrap();
        assert!(!out.contains("sip_"), "{out}");
        desk.phone_words(
            "phone-Xk3pQ9mZr2Ta",
            "phone-words-default.flac",
            "0123456789abcdef",
            0.0,
        )
        .await
        .unwrap();
        desk.phone_admit("phone-Xk3pQ9mZr2Ta").await.unwrap();
        desk.phone_hang_up("phone-Xk3pQ9mZr2Ta").await.unwrap();
        {
            let f = fake.lock().unwrap();
            assert_eq!(f.ops(), ["phone_words", "phone_admit", "phone_hang_up"]);
            assert_eq!(f.lines[1]["file"], "phone-words-default.flac");
            assert_eq!(f.lines[1]["version"], "0123456789abcdef");
        }
        // A desk without the phone line reports none.
        fake.lock().unwrap().phone = None;
        assert!(desk.status().await.unwrap().phone.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_api_cannot_send_the_phone_requests() {
        // `POST /api/v1/desk/commands` takes a `DeskCommand`: the gate's requests are not one.
        for op in ["phone_words", "phone_admit", "phone_hang_up"] {
            let line = format!(r#"{{"op":"{op}","person":"phone-Xk3pQ9mZr2Ta"}}"#);
            assert!(serde_json::from_str::<DeskCommand>(&line).is_err(), "{op}");
        }
    }

    #[tokio::test]
    async fn a_missing_desk_is_unreachable_and_unconfigured_is_said() {
        let dir = tempdir();
        let desk = DeskClient::new(Some(&dir.join("none.sock")));
        assert!(matches!(
            desk.status().await,
            Err(DeskError::Unreachable { .. })
        ));
        assert!(matches!(
            DeskClient::new(None).status().await,
            Err(DeskError::NotConfigured)
        ));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn commands_use_the_sockets_words() {
        let c = DeskCommand::TalkTo {
            identity: "elspeth".into(),
            to: "jessie".into(),
            on: true,
        };
        assert_eq!(
            serde_json::to_string(&c).unwrap(),
            r#"{"op":"talk_to","identity":"elspeth","to":"jessie","on":true}"#
        );
        assert_eq!(c.identity(), Some("elspeth"));
        assert_eq!(
            serde_json::to_string(&DeskCommand::Dump).unwrap(),
            r#"{"op":"dump"}"#
        );
        assert_eq!(DeskCommand::Dump.identity(), None);
        let m = DeskCommand::Mode {
            mode: StationMode::Auto,
        };
        assert_eq!(
            serde_json::to_string(&m).unwrap(),
            r#"{"op":"mode","mode":"auto"}"#
        );
        assert_eq!(m.identity(), None);
        assert_eq!(StationMode::parse("auto"), Some(StationMode::Auto));
        assert_eq!(StationMode::parse("automation"), None);
    }

    pub(crate) fn tempdir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("weavesignal-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}
