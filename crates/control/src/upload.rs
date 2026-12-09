// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! Large uploads (1.5): the request's body goes to a temporary file beside where its result is
//! kept, as it arrives, and is never held whole in memory. The temporary file is removed when
//! the request ends, however it ends (a broken connection drops the handler, and the guard with
//! it); a crash leaves one, which [`sweep`] removes at the next start.
//!
//! An upload that would leave less than the reserve free on the disk is refused (507), before a
//! byte is written when the request says its length, and while it arrives when it does not.

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use tokio::io::AsyncWriteExt;
use tokio_stream::StreamExt;

use crate::app::{problem, problem_kind};

/// What an upload must leave free on the disk, in megabytes (`playout.library_min_free_mb`, set
/// at start): the library's and the episodes' uploads alike.
pub(crate) static MIN_FREE_MB: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1024);

/// What a temporary upload's name starts with; a published or stored name never starts with a
/// dot.
const PREFIX: &str = ".upload-";

/// A file removed when dropped, unless kept.
#[derive(Debug)]
pub(crate) struct Temp {
    path: PathBuf,
    keep: bool,
}

impl Temp {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path, keep: false }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Keep the file: it has been renamed to its place, or another owner removes it.
    pub(crate) fn keep(mut self) -> PathBuf {
        self.keep = true;
        std::mem::take(&mut self.path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Why an upload was refused.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// Larger than the route takes, in megabytes.
    TooLarge(u64),
    /// It would leave less than the reserve free.
    NoRoom,
    /// The connection broke or the body was not whole.
    Broken(String),
    /// The station could not write it.
    Io(String),
}

impl Refused {
    pub(crate) fn response(&self) -> Response {
        match self {
            Refused::TooLarge(mb) => problem_kind(
                StatusCode::PAYLOAD_TOO_LARGE,
                "too-big",
                format!("the file is larger than {mb} MB"),
            ),
            Refused::NoRoom => problem_kind(StatusCode::INSUFFICIENT_STORAGE, "no-room", NO_ROOM),
            Refused::Broken(e) => problem_kind(
                StatusCode::BAD_REQUEST,
                "broken",
                format!("the upload did not arrive whole: {e}"),
            ),
            Refused::Io(e) => problem(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("the station could not keep the upload: {e}"),
            ),
        }
    }
}

/// The words of a refusal for want of room.
pub(crate) const NO_ROOM: &str = "There is not enough free disk space on the station for this file. Delete files the station no longer needs, or give it more space.";

/// The bytes free on the disk that holds `dir`.
pub(crate) fn free_bytes(dir: &Path) -> Result<u64, Refused> {
    weavesignal_media::disk::space(dir)
        .map(|(free, _)| free)
        .map_err(|e| Refused::Io(format!("cannot read the free space: {e}")))
}

/// How often, in bytes written, the free space is read again while an upload of unknown length
/// arrives.
const RECHECK_EVERY: u64 = 32 * 1024 * 1024;

/// Receive a request's body into a temporary file in `dir`: the file, and its length. At most
/// `max_bytes`; and never so much that less than `min_free` bytes would stay free.
pub(crate) async fn receive(
    headers: &HeaderMap,
    body: Body,
    dir: &Path,
    max_bytes: u64,
    min_free: u64,
) -> Result<(Temp, u64), Refused> {
    let max_mb = max_bytes / 1024 / 1024;
    let declared = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|n| n > max_bytes) {
        return Err(Refused::TooLarge(max_mb));
    }
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|e| Refused::Io(e.to_string()))?;
    let mut free = free_bytes(dir)?;
    if free < min_free.saturating_add(declared.unwrap_or(0)) {
        return Err(Refused::NoRoom);
    }
    let temp = Temp::new(dir.join(format!("{PREFIX}{}.part", uuid::Uuid::new_v4().simple())));
    let mut file = tokio::fs::File::create(temp.path())
        .await
        .map_err(|e| Refused::Io(e.to_string()))?;
    let mut stream = body.into_data_stream();
    let (mut written, mut since_check) = (0u64, 0u64);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| Refused::Broken(e.to_string()))?;
        written += chunk.len() as u64;
        since_check += chunk.len() as u64;
        if written > max_bytes {
            return Err(Refused::TooLarge(max_mb));
        }
        if since_check >= RECHECK_EVERY {
            since_check = 0;
            free = free_bytes(dir)?;
        }
        // Counted against what was free at the last reading, less what came since.
        if free.saturating_sub(since_check) < min_free {
            return Err(Refused::NoRoom);
        }
        file.write_all(&chunk).await.map_err(|e| {
            if e.raw_os_error() == Some(28) {
                Refused::NoRoom
            } else {
                Refused::Io(e.to_string())
            }
        })?;
    }
    file.flush().await.map_err(|e| Refused::Io(e.to_string()))?;
    if declared.is_some_and(|n| n != written) {
        return Err(Refused::Broken(format!(
            "{written} bytes arrived of the {} announced",
            declared.unwrap_or(0)
        )));
    }
    Ok((temp, written))
}

/// Remove what an interrupted upload or a worker's unfinished output left in `dir`: names that
/// start with `.upload-`, `.publish-` or `.retag-`, and names that start with a dot and end
/// `.part` (a stored or published file's name never starts with a dot).
pub(crate) fn sweep(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        // `.publish-` and `.retag-`: an episode's file being tagged (1.5, and since M8).
        let leftover = name.starts_with(PREFIX)
            || name.starts_with(".publish-")
            || name.starts_with(".retag-")
            || (name.starts_with('.') && name.ends_with(".part"));
        if leftover
            && e.file_type().is_ok_and(|t| t.is_file())
            && std::fs::remove_file(e.path()).is_ok()
        {
            removed += 1;
        }
    }
    if removed > 0 {
        tracing::info!(dir = %dir.display(), removed, "removed what interrupted uploads left");
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ws-upload-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn files(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[tokio::test]
    async fn a_body_arrives_in_a_file_and_goes_when_dropped() {
        let d = dir("whole");
        let (temp, n) = receive(
            &HeaderMap::new(),
            Body::from(vec![7u8; 100_000]),
            &d,
            1 << 20,
            0,
        )
        .await
        .unwrap();
        assert_eq!(n, 100_000);
        assert_eq!(std::fs::read(temp.path()).unwrap().len(), 100_000);
        drop(temp);
        assert!(files(&d).is_empty());
    }

    #[tokio::test]
    async fn too_large_too_full_or_broken_leaves_nothing() {
        let d = dir("refused");
        // Larger than allowed, by its own word and as it arrives.
        let mut h = HeaderMap::new();
        h.insert(header::CONTENT_LENGTH, HeaderValue::from_static("2000000"));
        let r = receive(&h, Body::from(vec![0u8; 10]), &d, 1 << 20, 0).await;
        assert_eq!(r.unwrap_err(), Refused::TooLarge(1));
        let r = receive(
            &HeaderMap::new(),
            Body::from(vec![0u8; 2 << 20]),
            &d,
            1 << 20,
            0,
        )
        .await;
        assert_eq!(r.unwrap_err(), Refused::TooLarge(1));
        // More than the disk can spare.
        let r = receive(
            &HeaderMap::new(),
            Body::from(vec![0u8; 10]),
            &d,
            1 << 20,
            u64::MAX,
        )
        .await;
        assert_eq!(r.unwrap_err(), Refused::NoRoom);
        // A connection that breaks part-way.
        let chunks: Vec<Result<Vec<u8>, std::io::Error>> = vec![
            Ok(vec![1u8; 1000]),
            Err(std::io::Error::other("reset by peer")),
        ];
        let body = Body::from_stream(tokio_stream::iter(chunks));
        let r = receive(&HeaderMap::new(), body, &d, 1 << 20, 0).await;
        assert!(matches!(r.unwrap_err(), Refused::Broken(_)));
        // A body shorter than it said.
        let mut h = HeaderMap::new();
        h.insert(header::CONTENT_LENGTH, HeaderValue::from_static("500"));
        let r = receive(&h, Body::from(vec![0u8; 10]), &d, 1 << 20, 0).await;
        assert!(matches!(r.unwrap_err(), Refused::Broken(_)));
        assert!(files(&d).is_empty(), "{:?}", files(&d));
    }

    #[test]
    fn a_sweep_takes_leftovers_and_nothing_else() {
        let d = dir("sweep");
        for n in [
            ".upload-abc.part",
            ".0b8e.flac.part",
            ".publish-1f2e.mp3",
            ".retag-kettle-s3-e14.m4a",
            "0b8e.flac",
            ".hidden",
            "kept.part",
        ] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        assert_eq!(sweep(&d), 4);
        assert_eq!(files(&d), vec![".hidden", "0b8e.flac", "kept.part"]);
    }
}
