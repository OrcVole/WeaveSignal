// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! Run the media worker on an upload (ADR-0048 rule 2): a separate, restricted process that
//! reads the untrusted bytes and hands back clean FLAC and a report. The control plane never
//! parses the upload itself; it only writes the FLAC the worker made into the cart directory.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;
use weavesignal_media::Report;

use crate::config::CartsConfig;

#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    /// What the worker said is wrong with the file: the uploader's to fix.
    #[error("{0}")]
    Refused(String),
    /// The worker could not run, or broke: the station's to fix.
    #[error("the media worker failed: {0}")]
    Failed(String),
    /// What the worker made would leave too little free disk space.
    #[error("{}", crate::upload::NO_ROOM)]
    NoRoom,
    /// The sound is longer than the route takes (1.5: told apart, so the studio can say so).
    #[error("{0}")]
    TooLong(String),
}

impl WorkerError {
    /// The answer for a refusal or a failure, with its kind (1.5): `not-audio` and `too-long`
    /// are 422, `no-room` 507, and a failure 500.
    pub(crate) fn response(&self) -> axum::response::Response {
        use crate::app::problem_kind;
        use axum::http::StatusCode;
        match self {
            WorkerError::Refused(m) => {
                problem_kind(StatusCode::UNPROCESSABLE_ENTITY, "not-audio", m.clone())
            }
            WorkerError::TooLong(m) => {
                problem_kind(StatusCode::UNPROCESSABLE_ENTITY, "too-long", m.clone())
            }
            WorkerError::NoRoom => problem_kind(
                StatusCode::INSUFFICIENT_STORAGE,
                "no-room",
                self.to_string(),
            ),
            WorkerError::Failed(m) => crate::app::problem(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("the media worker failed: {m}"),
            ),
        }
    }
}

/// The worker's program, run as `<program> media-worker normalise ...`: the configured one (a
/// `weavesignal-control`), or this program.
fn program(cfg: &CartsConfig) -> Result<(PathBuf, Vec<String>), WorkerError> {
    let exe = match &cfg.worker {
        Some(p) => p.clone(),
        None => std::env::current_exe()
            .map_err(|e| WorkerError::Failed(format!("cannot find this program: {e}")))?,
    };
    Ok((exe, vec!["media-worker".to_owned()]))
}

/// Run the media worker with `args` (after `media-worker`) on one upload: what it wrote to
/// standard output and its one JSON line.
async fn run_worker(
    cfg: &CartsConfig,
    args: Vec<String>,
    bytes: Vec<u8>,
) -> Result<(Vec<u8>, serde_json::Value), WorkerError> {
    let (exe, mut full) = program(cfg)?;
    full.extend(args);
    let args = full;
    let mut child = tokio::process::Command::new(&exe)
        .args(&args)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| WorkerError::Failed(format!("cannot start {}: {e}", exe.display())))?;
    let mut stdin = child.stdin.take().expect("piped");
    let mut stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    let feed = async move {
        // The worker may refuse early and close its input; that is its answer, not ours.
        let _ = stdin.write_all(&bytes).await;
        drop(stdin);
    };
    let read_out = async move {
        let mut v = Vec::new();
        stdout.read_to_end(&mut v).await.map(|_| v)
    };
    let read_err = async move {
        let mut v = Vec::new();
        stderr.read_to_end(&mut v).await.map(|_| v)
    };
    let work = async {
        let ((), out, err, status) = tokio::join!(feed, read_out, read_err, child.wait());
        (out, err, status)
    };
    let (out, err, status) = tokio::time::timeout(Duration::from_secs(cfg.worker_timeout_s), work)
        .await
        .map_err(|_| {
            WorkerError::Failed(format!(
                "no result in {} s (`carts.worker_timeout_s`)",
                cfg.worker_timeout_s
            ))
        })?;
    let out = out.map_err(|e| WorkerError::Failed(e.to_string()))?;
    let err = err.map_err(|e| WorkerError::Failed(e.to_string()))?;
    let status = status.map_err(|e| WorkerError::Failed(e.to_string()))?;
    let text = String::from_utf8_lossy(&err);
    let json = last_json(&err);
    if let Some(e) = json.get("error").and_then(|e| e.as_str()) {
        return Err(if status.code() == Some(3) {
            WorkerError::Refused(e.to_owned())
        } else {
            WorkerError::Failed(e.to_owned())
        });
    }
    if !status.success() {
        return Err(WorkerError::Failed(format!(
            "it stopped ({status}): {}",
            text.trim().chars().take(300).collect::<String>()
        )));
    }
    warn_sandbox(&json);
    Ok((out, json))
}

/// Normalise one upload: the FLAC and the worker's report.
pub async fn normalise(
    cfg: &CartsConfig,
    bytes: Vec<u8>,
) -> Result<(Vec<u8>, Report), WorkerError> {
    let (out, json) = run_worker(
        cfg,
        vec![
            "normalise".to_owned(),
            "--target-lufs".to_owned(),
            cfg.target().to_string(),
            "--ceiling-dbtp".to_owned(),
            cfg.ceiling_dbtp.to_string(),
            "--max-seconds".to_owned(),
            cfg.max_seconds.to_string(),
        ],
        bytes,
    )
    .await?;
    let report: Report = serde_json::from_value(json)
        .map_err(|e| WorkerError::Failed(format!("not a report: {e}")))?;
    if out.len() < 4 || &out[..4] != b"fLaC" {
        return Err(WorkerError::Failed("its output is not FLAC".into()));
    }
    Ok((out, report))
}

/// The limits of one long file's normalising (1.5): the longest sound, the most the FLAC may
/// take on disk, and the worker's CPU time and wall-clock time.
#[derive(Clone, Copy, Debug)]
pub struct FileLimits {
    pub max_seconds: f64,
    pub max_output: u64,
    pub cpu_seconds: u64,
    pub timeout_s: u64,
}

impl FileLimits {
    /// The limits for a sound of at most `max_seconds`, whose FLAC may take `spare` bytes: CPU
    /// time for two decodes and one encode of the longest file with room to spare, measured at
    /// about 1.3 s of CPU per minute of MP3 (1.5, release build), and the wall clock at twice that.
    pub fn for_seconds(max_seconds: f64, spare: u64) -> Self {
        let max_seconds = max_seconds.clamp(1.0, weavesignal_media::worker::MAX_SECONDS_LIMIT);
        let cpu = 120 + (max_seconds / 60.0 * CPU_PER_MINUTE).ceil() as u64;
        Self {
            max_seconds,
            // The worker takes at most 16384 MB (`--max-output-mb`); a FLAC of 4 h at 96 kHz,
            // 24-bit stereo is under 5 GB. Passing the whole free disk failed every upload on a
            // station with more than 16 GB free (found by `library_db`, 2026-12-06).
            max_output: spare.min(OUTPUT_CEILING),
            cpu_seconds: cpu,
            timeout_s: cpu * 2,
        }
    }
}

/// A limit as the worker is given it: one second more, so a file exported at exactly the
/// limit passes; an encoder's padding (AAC's priming and last frame) adds a few milliseconds
/// (measured 2026-12-06: a 3:00:00 M4A from FFmpeg was refused as longer than 10800 s).
fn with_grace(max_seconds: f64) -> f64 {
    (max_seconds + 1.0).min(weavesignal_media::worker::MAX_SECONDS_LIMIT)
}

/// The most the worker's `--max-output-mb` takes.
const OUTPUT_CEILING: u64 = 16_384 * 1024 * 1024;

/// CPU seconds the worker may spend per minute of the longest file allowed.
const CPU_PER_MINUTE: f64 = 6.0;

/// Normalise one upload already on disk (`input`, an upload's temporary file) into `dir`: the
/// stored FLAC's name and the worker's report. The worker reads the file as its standard input
/// and writes the FLAC straight into a temporary file in `dir` as its standard output, a frame
/// at a time, so neither process holds the sound; the file is renamed into place only when the
/// worker says it is whole, and removed otherwise.
pub async fn normalise_file(
    cfg: &CartsConfig,
    input: &Path,
    dir: &Path,
    limits: FileLimits,
) -> Result<(String, Report), WorkerError> {
    let failed = |e: std::io::Error| WorkerError::Failed(e.to_string());
    tokio::fs::create_dir_all(dir).await.map_err(failed)?;
    let name = format!("{}.flac", Uuid::new_v4().hyphenated());
    let part = crate::upload::Temp::new(dir.join(format!(".{name}.part")));
    let stdin = std::fs::File::open(input).map_err(failed)?;
    let stdout = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(part.path())
        .map_err(failed)?;
    let (exe, mut args) = program(cfg)?;
    let mb = |b: u64| (b / 1024 / 1024).max(1);
    args.extend([
        "normalise".to_owned(),
        "--target-lufs".to_owned(),
        cfg.target().to_string(),
        "--ceiling-dbtp".to_owned(),
        cfg.ceiling_dbtp.to_string(),
        "--max-seconds".to_owned(),
        with_grace(limits.max_seconds).to_string(),
        "--max-input-mb".to_owned(),
        "16384".to_owned(),
        "--max-output-mb".to_owned(),
        mb(limits.max_output).to_string(),
        "--cpu-seconds".to_owned(),
        limits.cpu_seconds.to_string(),
    ]);
    let mut child = tokio::process::Command::new(&exe)
        .args(&args)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::from(stdin))
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| WorkerError::Failed(format!("cannot start {}: {e}", exe.display())))?;
    let mut stderr = child.stderr.take().expect("piped");
    let work = async {
        let mut v = Vec::new();
        let read = stderr.read_to_end(&mut v).await.map(|_| v);
        (read, child.wait().await)
    };
    let (err, status) = tokio::time::timeout(Duration::from_secs(limits.timeout_s), work)
        .await
        .map_err(|_| WorkerError::Failed(format!("no result in {} s", limits.timeout_s)))?;
    let err = err.map_err(failed)?;
    let status = status.map_err(failed)?;
    let json = last_json(&err);
    if let Some(e) = json.get("error").and_then(|e| e.as_str()) {
        return Err(
            match (status.code(), json.get("kind").and_then(|k| k.as_str())) {
                (Some(3), Some("no-room")) => WorkerError::NoRoom,
                (Some(3), Some("too-long")) => WorkerError::TooLong(e.to_owned()),
                (Some(3), _) => WorkerError::Refused(e.to_owned()),
                _ => WorkerError::Failed(e.to_owned()),
            },
        );
    }
    if !status.success() {
        return Err(WorkerError::Failed(format!(
            "it stopped ({status}): {}",
            String::from_utf8_lossy(&err)
                .trim()
                .chars()
                .take(300)
                .collect::<String>()
        )));
    }
    warn_sandbox(&json);
    let report: Report = serde_json::from_value(json)
        .map_err(|e| WorkerError::Failed(format!("not a report: {e}")))?;
    let mut head = [0u8; 4];
    let mut f = tokio::fs::File::open(part.path()).await.map_err(failed)?;
    f.read_exact(&mut head).await.map_err(failed)?;
    if &head != b"fLaC" {
        return Err(WorkerError::Failed("its output is not FLAC".into()));
    }
    tokio::fs::rename(part.path(), dir.join(&name))
        .await
        .map_err(failed)?;
    part.keep();
    Ok((name, report))
}

/// What a file to publish is, from the worker's `probe` (1.5): its format as the worker names
/// it (`mp3`, `isomp4/aac`, `ogg/opus`) and its length.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Probed {
    pub format: String,
    pub duration_ms: u64,
}

/// Probe a file on disk with the worker, reading its packets without decoding them: refused
/// (`not-audio`, `too-long`) like a sound to normalise.
pub async fn probe_file(
    cfg: &CartsConfig,
    input: &Path,
    max_seconds: f64,
) -> Result<Probed, WorkerError> {
    let failed = |e: std::io::Error| WorkerError::Failed(e.to_string());
    let stdin = std::fs::File::open(input).map_err(failed)?;
    let (exe, mut args) = program(cfg)?;
    args.extend([
        "probe".to_owned(),
        "--max-seconds".to_owned(),
        with_grace(max_seconds.max(1.0)).to_string(),
        "--max-input-mb".to_owned(),
        "16384".to_owned(),
    ]);
    let child = tokio::process::Command::new(&exe)
        .args(&args)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::from(stdin))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| WorkerError::Failed(format!("cannot start {}: {e}", exe.display())))?;
    let out = tokio::time::timeout(Duration::from_secs(300), child.wait_with_output())
        .await
        .map_err(|_| WorkerError::Failed("no result in 300 s".into()))?
        .map_err(failed)?;
    let json = last_json(&out.stderr);
    if let Some(e) = json.get("error").and_then(|e| e.as_str()) {
        return Err(
            match (out.status.code(), json.get("kind").and_then(|k| k.as_str())) {
                (Some(3), Some("too-long")) => WorkerError::TooLong(e.to_owned()),
                (Some(3), _) => WorkerError::Refused(e.to_owned()),
                _ => WorkerError::Failed(e.to_owned()),
            },
        );
    }
    if !out.status.success() {
        return Err(WorkerError::Failed(format!("it stopped ({})", out.status)));
    }
    warn_sandbox(&json);
    serde_json::from_value(json).map_err(|e| WorkerError::Failed(format!("not a probe: {e}")))
}

/// The worker's last JSON line on standard error.
fn last_json(err: &[u8]) -> serde_json::Value {
    let text = String::from_utf8_lossy(err);
    let last = text
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .unwrap_or("");
    serde_json::from_str(last).unwrap_or_default()
}

fn warn_sandbox(json: &serde_json::Value) {
    let sandbox = json["sandbox"].as_str().unwrap_or("unknown");
    if sandbox != "landlock" {
        tracing::warn!(%sandbox, "the media worker ran without a full Landlock sandbox");
    }
}

/// Make one uploaded picture into a clean PNG that fits `max_width` by `max_height` (the
/// video slate's still, ADR-0010): the PNG and the worker's report.
pub async fn still(
    cfg: &CartsConfig,
    bytes: Vec<u8>,
    max_width: u32,
    max_height: u32,
) -> Result<(Vec<u8>, weavesignal_media::still::StillReport), WorkerError> {
    let (out, json) = run_worker(
        cfg,
        vec![
            "still".to_owned(),
            "--max-width".to_owned(),
            max_width.to_string(),
            "--max-height".to_owned(),
            max_height.to_string(),
        ],
        bytes,
    )
    .await?;
    let report: weavesignal_media::still::StillReport = serde_json::from_value(json)
        .map_err(|e| WorkerError::Failed(format!("not a report: {e}")))?;
    if !out.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(WorkerError::Failed("its output is not a PNG".into()));
    }
    Ok((out, report))
}

/// Make one upload into the station's brand icon or banner (ADR-0237): the clean PNG the
/// worker wrote and its report. The upload itself is never kept.
pub async fn brand(
    cfg: &CartsConfig,
    bytes: Vec<u8>,
    kind: weavesignal_media::brand::Kind,
) -> Result<(Vec<u8>, weavesignal_media::brand::BrandReport), WorkerError> {
    let (out, json) = run_worker(
        cfg,
        vec!["brand".to_owned(), kind.as_str().to_owned()],
        bytes,
    )
    .await?;
    let report: weavesignal_media::brand::BrandReport = serde_json::from_value(json)
        .map_err(|e| WorkerError::Failed(format!("not a report: {e}")))?;
    if !out.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(WorkerError::Failed("its output is not a PNG".into()));
    }
    Ok((out, report))
}

/// Write a worker's FLAC into the cart directory under a fresh name, all or nothing.
pub async fn store(dir: &Path, flac: &[u8]) -> std::io::Result<String> {
    tokio::fs::create_dir_all(dir).await?;
    let name = format!("{}.flac", Uuid::new_v4().hyphenated());
    let tmp = dir.join(format!(".{name}.part"));
    tokio::fs::write(&tmp, flac).await?;
    tokio::fs::rename(&tmp, dir.join(&name)).await?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_free_disk_never_passes_the_workers_ceiling() {
        // 596 GB free, as on the workstation where `library_db` found it.
        let l = FileLimits::for_seconds(10_800.0, 596 * 1024 * 1024 * 1024);
        assert_eq!(l.max_output, 16_384 * 1024 * 1024);
        let small = FileLimits::for_seconds(10_800.0, 2 * 1024 * 1024 * 1024);
        assert_eq!(small.max_output, 2 * 1024 * 1024 * 1024);
    }

    #[test]
    fn a_file_at_exactly_the_limit_passes_its_encoders_padding() {
        assert_eq!(with_grace(10_800.0), 10_801.0);
        assert_eq!(
            with_grace(weavesignal_media::worker::MAX_SECONDS_LIMIT),
            weavesignal_media::worker::MAX_SECONDS_LIMIT
        );
    }
}
