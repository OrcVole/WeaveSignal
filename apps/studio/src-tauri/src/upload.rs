// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! Large files to the station (1.5): a library track, or an episode's published file, of up to
//! 700 MB. `station_fetch` takes its body from the page as bytes, which holds the whole file in
//! the page and again on its way here; a file this size goes another way. The person chooses it
//! in the system's open dialog, called from Rust (`upload_pick`); the page is told its name and
//! size and a ticket for it, never its path; and `station_upload` sends the file straight from
//! the disk, 256 KB at a time, with the station's key, telling the page how far it has got.
//!
//! The page can only send a file a person chose in the dialog during this run of the app: a
//! ticket names one chosen file. The page cannot name a path. A ticket lasts until the page
//! gives it up (`upload_forget`) or the app closes, so that a file whose upload was stopped, or
//! whose link dropped, or that the station asked a title for, can be sent again without the
//! person choosing it a second time (the Library tab's Send again and Try again).
//!
//! An upload can be stopped (`upload_stop`): the request is dropped where it stands, while the
//! file is going or while the station checks it, and the station then keeps nothing of it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};

use bytes::Bytes;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tokio::io::{AsyncRead, ReadBuf};

use crate::station::{Stations, clean_path};

/// What the person may choose, by kind.
pub fn filter(kind: &str) -> Result<(&'static str, &'static [&'static str]), String> {
    match kind {
        // What the media worker reads (crates/media).
        "audio" => Ok((
            "Sound files",
            &[
                "wav", "flac", "mp3", "ogg", "oga", "opus", "m4a", "mp4", "aac",
            ],
        )),
        // A podcast episode's file (ADR-0018): MP3 or AAC in MP4.
        "podcast" => Ok(("MP3 or M4A", &["mp3", "m4a"])),
        // Its optional Opus copy.
        "opus" => Ok(("Ogg Opus", &["opus"])),
        other => Err(format!("no such kind of file: {other}")),
    }
}

/// The files chosen in the dialog during this run, by ticket.
#[derive(Default)]
pub struct Picked(Mutex<HashMap<String, PathBuf>>);

/// The uploads going now, by ticket: what `upload_stop` wakes to drop the request.
#[derive(Default)]
pub struct Going(Mutex<HashMap<String, Arc<tokio::sync::Notify>>>);

/// What `station_upload` answers when the page stopped it: the page tells this from a link that
/// dropped by these words alone, so they are one constant.
pub const STOPPED: &str = "stopped";

/// What the page is told of a chosen file.
#[derive(Serialize, Debug, PartialEq)]
pub struct Chosen {
    /// The ticket `station_upload` takes, once.
    pub ticket: String,
    /// The file's name, without its folder.
    pub name: String,
    pub size: u64,
}

fn ticket() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the system's random numbers");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Open the system's dialog for one file of `kind` (`audio`, `podcast` or `opus`): its name,
/// size and a ticket, or nothing when the person closed the dialog.
#[tauri::command]
pub async fn upload_pick(
    app: AppHandle,
    window: WebviewWindow,
    picked: State<'_, Picked>,
    kind: String,
) -> Result<Option<Chosen>, String> {
    let (label, endings) = filter(&kind)?;
    let dialog = app
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose a file to send to the station")
        .add_filter(label, endings);
    let (tx, rx) = tokio::sync::oneshot::channel();
    dialog.pick_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(f) = rx
        .await
        .map_err(|_| "the dialog closed without an answer".to_owned())?
    else {
        return Ok(None);
    };
    let path = f
        .into_path()
        .map_err(|_| "the dialog gave a file this app cannot read".to_owned())?;
    chosen(&picked, path).map(Some)
}

/// A chosen path as the page is told of it: a ticket, its name and its size. A file that cannot
/// be read is left out by the caller.
fn chosen(picked: &Picked, path: PathBuf) -> Result<Chosen, String> {
    let size = std::fs::metadata(&path)
        .map_err(|e| format!("cannot read the file: {e}"))?
        .len();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let t = ticket();
    picked
        .0
        .lock()
        .expect("picked files")
        .insert(t.clone(), path);
    Ok(Chosen {
        ticket: t,
        name,
        size,
    })
}

/// Open the system's dialog for several files of `kind` (the Library tab's Add tracks…): each
/// with its name, size and a ticket, in the order the dialog gave them; none when the person
/// closed the dialog. A file that cannot be read is left out.
#[tauri::command]
pub async fn upload_pick_many(
    app: AppHandle,
    window: WebviewWindow,
    picked: State<'_, Picked>,
    kind: String,
) -> Result<Vec<Chosen>, String> {
    let (label, endings) = filter(&kind)?;
    let dialog = app
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose the files to send to the station")
        .add_filter(label, endings);
    let (tx, rx) = tokio::sync::oneshot::channel();
    dialog.pick_files(move |f| {
        let _ = tx.send(f);
    });
    let Some(files) = rx
        .await
        .map_err(|_| "the dialog closed without an answer".to_owned())?
    else {
        return Ok(Vec::new());
    };
    Ok(files
        .into_iter()
        .filter_map(|f| f.into_path().ok())
        .filter_map(|p| chosen(&picked, p).ok())
        .collect())
}

/// Stop the upload of this ticket's file, if one is going: the request is dropped, and the
/// station keeps nothing. The ticket stays, so the file can be sent again.
#[tauri::command]
pub fn upload_stop(going: State<'_, Going>, ticket: String) {
    if let Some(stop) = going.0.lock().expect("uploads going").get(&ticket) {
        stop.notify_one();
    }
}

/// Give tickets up: the page no longer shows their files (a row removed, a batch done).
#[tauri::command]
pub fn upload_forget(picked: State<'_, Picked>, tickets: Vec<String>) {
    let mut held = picked.0.lock().expect("picked files");
    for t in tickets {
        held.remove(&t);
    }
}

/// A file as a request body, read as it is sent; `sent` counts what has gone.
struct FileBody {
    file: tokio::fs::File,
    buf: Vec<u8>,
    len: u64,
    sent: Arc<AtomicU64>,
}

impl http_body::Body for FileBody {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Bytes>, std::io::Error>>> {
        let this = self.get_mut();
        let mut rb = ReadBuf::new(&mut this.buf);
        match Pin::new(&mut this.file).poll_read(cx, &mut rb) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Err(e)) => Poll::Ready(Some(Err(e))),
            Poll::Ready(Ok(())) => {
                let n = rb.filled().len();
                if n == 0 {
                    return Poll::Ready(None);
                }
                this.sent.fetch_add(n as u64, Ordering::Relaxed);
                Poll::Ready(Some(Ok(http_body::Frame::data(Bytes::copy_from_slice(
                    rb.filled(),
                )))))
            }
        }
    }

    fn size_hint(&self) -> http_body::SizeHint {
        http_body::SizeHint::with_exact(self.len)
    }
}

/// The station's answer to an upload: its status and its body (JSON, a few kilobytes).
#[derive(Serialize)]
pub struct Answer {
    pub status: u16,
    pub body: String,
}

/// How far an upload has got, sent on the page's channel about four times a second.
#[derive(Serialize, Clone)]
pub struct Progress {
    pub sent: u64,
    pub total: u64,
}

/// Send the chosen file (`ticket`) to the station the window is on, as the body of `method`
/// `path` (`PUT` or `POST`, a station path with its query), with its key. Stopped by
/// `upload_stop`, it answers the error `stopped`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn station_upload(
    app: AppHandle,
    stations: State<'_, Stations>,
    picked: State<'_, Picked>,
    going: State<'_, Going>,
    ticket: String,
    method: String,
    path: String,
    content_type: Option<String>,
    progress: Channel<Progress>,
) -> Result<Answer, String> {
    let method = match method.to_ascii_uppercase().as_str() {
        "PUT" => reqwest::Method::PUT,
        "POST" => reqwest::Method::POST,
        other => return Err(format!("an upload is a PUT or a POST, not {other}")),
    };
    let path = clean_path(&path)?.to_owned();
    let file_path = picked
        .0
        .lock()
        .expect("picked files")
        .get(&ticket)
        .cloned()
        .ok_or("choose the file again: this app no longer holds it")?;
    let (info, key) = crate::station::here(&app)?;
    let file = tokio::fs::File::open(&file_path)
        .await
        .map_err(|e| format!("cannot read the file: {e}"))?;
    let len = file
        .metadata()
        .await
        .map_err(|e| format!("cannot read the file: {e}"))?
        .len();
    let sent = Arc::new(AtomicU64::new(0));
    let body = FileBody {
        file,
        buf: vec![0u8; 256 * 1024],
        len,
        sent: sent.clone(),
    };
    let ticker = {
        let sent = sent.clone();
        let progress = progress.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                let n = sent.load(Ordering::Relaxed);
                if progress
                    .send(Progress {
                        sent: n,
                        total: len,
                    })
                    .is_err()
                    || n >= len
                {
                    break;
                }
            }
        })
    };
    let mut req = stations
        .client()
        .request(method, format!("{}{path}", info.url))
        .bearer_auth(key)
        .header(reqwest::header::CONTENT_LENGTH, len)
        .body(reqwest::Body::wrap(body));
    if let Some(ct) = content_type {
        req = req.header(reqwest::header::CONTENT_TYPE, ct);
    }
    // One upload a ticket at a time; `upload_stop` wakes this to drop the request, while the
    // file goes or while the station checks it (its answer comes only after the check).
    let stop = Arc::new(tokio::sync::Notify::new());
    going
        .0
        .lock()
        .expect("uploads going")
        .insert(ticket.clone(), stop.clone());
    let res = tokio::select! {
        res = req.send() => Some(res),
        () = stop.notified() => None,
    };
    going.0.lock().expect("uploads going").remove(&ticket);
    ticker.abort();
    let Some(res) = res else {
        return Err(STOPPED.to_owned());
    };
    let res = res.map_err(|e| {
        if e.is_connect() {
            "The station did not answer.".to_owned()
        } else {
            format!("The file did not reach the station: {e}")
        }
    })?;
    let _ = progress.send(Progress {
        sent: sent.load(Ordering::Relaxed),
        total: len,
    });
    let status = res.status().as_u16();
    let location = res
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    if crate::station::login_redirect(status, location.as_deref()) {
        return Ok(Answer {
            status: 401,
            body: r#"{"error":"Your sign-in has ended. Sign in again."}"#.to_owned(),
        });
    }
    let body = res.text().await.unwrap_or_default();
    Ok(Answer { status, body })
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    #[test]
    fn the_dialog_offers_only_the_kinds_the_station_takes() {
        assert!(filter("audio").unwrap().1.contains(&"flac"));
        assert_eq!(filter("podcast").unwrap().1, &["mp3", "m4a"]);
        assert_eq!(filter("opus").unwrap().1, &["opus"]);
        assert!(filter("../etc").is_err());
    }

    #[test]
    fn a_ticket_is_kept_for_sending_again_until_it_is_given_up() {
        let dir = std::env::temp_dir().join(format!("ws-studio-ticket-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("harbour-road.flac");
        std::fs::write(&p, b"fLaC0000").unwrap();
        let picked = Picked::default();
        let c = chosen(&picked, p.clone()).unwrap();
        assert_eq!(c.name, "harbour-road.flac");
        assert_eq!(c.size, 8);
        assert_eq!(c.ticket.len(), 32);
        // Read, not taken: a second send finds it.
        for _ in 0..2 {
            assert_eq!(
                picked.0.lock().unwrap().get(&c.ticket).cloned(),
                Some(p.clone())
            );
        }
        // A file that is not there is not chosen, and holds no ticket.
        assert!(chosen(&picked, dir.join("gone.flac")).is_err());
        assert_eq!(picked.0.lock().unwrap().len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_stop_ends_a_request_that_would_never_answer() {
        // The shape `station_upload` waits in: the request, or the stop, whichever is first.
        let stop = Arc::new(tokio::sync::Notify::new());
        let waker = stop.clone();
        tokio::spawn(async move { waker.notify_one() });
        let out = tokio::select! {
            () = std::future::pending::<()>() => Some(()),
            () = stop.notified() => None,
        };
        assert!(out.is_none());
        // A stop pressed a moment before the request starts waiting is not lost.
        let stop = tokio::sync::Notify::new();
        stop.notify_one();
        tokio::time::timeout(std::time::Duration::from_secs(1), stop.notified())
            .await
            .expect("the stop is kept");
    }

    #[tokio::test]
    async fn a_file_is_sent_in_pieces_and_counted() {
        let dir = std::env::temp_dir().join(format!("ws-studio-upload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.bin");
        let data: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&p, &data).unwrap();
        let sent = Arc::new(AtomicU64::new(0));
        let body = FileBody {
            file: tokio::fs::File::open(&p).await.unwrap(),
            buf: vec![0u8; 256 * 1024],
            len: data.len() as u64,
            sent: sent.clone(),
        };
        assert_eq!(
            http_body::Body::size_hint(&body).exact(),
            Some(data.len() as u64)
        );
        let mut body = std::pin::pin!(body);
        let mut back = Vec::new();
        let mut frames = 0;
        while let Some(f) = body.frame().await {
            let f = f.unwrap().into_data().unwrap();
            assert!(f.len() <= 256 * 1024);
            back.extend_from_slice(&f);
            frames += 1;
        }
        assert_eq!(back, data);
        assert!(frames >= 3, "{frames}");
        assert_eq!(sent.load(Ordering::Relaxed), data.len() as u64);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
