// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The media worker as a process (ADR-0048 rule 2): `weavesignal-control media-worker normalise`
//! for audio, `media-worker still` for a picture (the video slate's, ADR-0010) and
//! `media-worker brand` for the station's brand icon and banner (ADR-0237).
//!
//! It takes an untrusted file on standard input and writes clean FLAC (or a clean PNG) to
//! standard output, and one JSON line to standard error: the report, or `{"error": ...}` with
//! exit status 3.
//! Before it reads a byte it restricts itself: no file system, no network, no signals to
//! other processes (Landlock, as far as the kernel offers it), no new processes or threads,
//! and bounded CPU time and memory (resource limits). The caller kills it after a timeout too.

use std::io::{Read, Write};
use std::process::ExitCode;

use crate::{DEFAULT_MAX_SECONDS, Target};

/// The largest upload read, in bytes: ten minutes of 24-bit stereo WAV at 96 kHz is 346 MB, but
/// a cart that size is a mistake; compressed files are far smaller.
const MAX_INPUT: u64 = 256 * 1024 * 1024;

/// The largest picture read: a photograph is a few megabytes.
const MAX_STILL_INPUT: u64 = 24 * 1024 * 1024;

fn fail(message: &str) -> ExitCode {
    eprintln!("{}", serde_json::json!({ "error": message }));
    ExitCode::from(3)
}

/// A refusal of the file with its kind (`no-room`, `too-long`, `not-audio`), so the caller can
/// tell the person which (1.5).
fn fail_media(e: &crate::MediaError) -> ExitCode {
    eprintln!(
        "{}",
        serde_json::json!({ "error": e.to_string(), "kind": e.kind() })
    );
    ExitCode::from(3)
}

/// The sandbox's outcome, reported with the result so a weaker one is visible.
fn sandbox() -> Result<&'static str, String> {
    restrict(120)
}

/// Restrict this process as the worker does, with `cpu_seconds` of CPU time: no file system, no
/// network, no signals to other processes (Landlock, as far as the kernel offers it), no new
/// processes or threads, 2 GiB of address space. For the ingest's decoder too, which runs for a
/// whole show and so needs far more CPU time than a cart's import.
pub fn restrict(cpu_seconds: u64) -> Result<&'static str, String> {
    restrict_with(cpu_seconds, 1024 * 1024 * 1024)
}

/// As [`restrict`], with the largest file the process may write (`RLIMIT_FSIZE`) given: the
/// audio worker's FLAC may be larger than 1 GiB for a long file.
pub fn restrict_with(cpu_seconds: u64, max_file_bytes: u64) -> Result<&'static str, String> {
    use rustix::process::{Resource, Rlimit, setrlimit};
    let limit = |r, n: u64| {
        setrlimit(
            r,
            Rlimit {
                current: Some(n),
                maximum: Some(n),
            },
        )
        .map_err(|e| format!("cannot set a resource limit: {e}"))
    };
    limit(Resource::Cpu, cpu_seconds)?;
    limit(Resource::As, 2 * 1024 * 1024 * 1024)?;
    // Standard output may be a file the caller opened; Landlock keeps the worker from opening any.
    limit(Resource::Fsize, max_file_bytes)?;
    limit(Resource::Nproc, 0)?;
    limit(Resource::Core, 0)?;

    use landlock::{ABI, Access, AccessFs, AccessNet, Ruleset, RulesetAttr, RulesetStatus, Scope};
    let abi = ABI::V6;
    let status = Ruleset::default()
        .handle_access(AccessFs::from_all(abi))
        .and_then(|r| r.handle_access(AccessNet::from_all(abi)))
        .and_then(|r| r.scope(Scope::from_all(abi)))
        .and_then(|r| r.create())
        .and_then(|r| r.restrict_self())
        .map_err(|e| format!("cannot restrict the worker: {e}"))?;
    Ok(match status.ruleset {
        RulesetStatus::FullyEnforced => "landlock",
        RulesetStatus::PartiallyEnforced => "landlock-partial",
        RulesetStatus::NotEnforced => "rlimits-only",
    })
}

fn arg(args: &[String], name: &str, default: f64) -> Result<f64, String> {
    match args.iter().position(|a| a == name) {
        None => Ok(default),
        Some(i) => args
            .get(i + 1)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("{name} takes a number")),
    }
}

/// The worker's whole life, given its arguments (after the program name and any subcommand
/// that led here): `normalise [--target-lufs N] [--ceiling-dbtp N] [--max-seconds N]`.
pub fn run(args: &[String]) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("normalise") => normalise(args),
        Some("still") => still(args),
        Some("avatar") => avatar(args),
        Some("picture") => picture(args),
        Some("brand") => brand(args),
        Some("probe") => probe(args),
        _ => {
            eprintln!(
                "usage: media-worker normalise [--target-lufs -23] [--ceiling-dbtp -1] [--max-seconds 600] [--max-input-mb 256] [--max-output-mb 1024] [--cpu-seconds 120] < in > out.flac\n       media-worker still [--max-width 854] [--max-height 480] < in > out.png\n       media-worker avatar [--side 128] < in > out.png\n       media-worker picture [--long-side 1600] [--thumb-side 480] < in > picture-then-thumbnail\n       media-worker brand icon|banner < in > out.png\n       media-worker probe [--max-seconds 10800] [--max-input-mb 700] < in"
            );
            ExitCode::from(2)
        }
    }
}

/// `brand icon|banner`: a PNG or JPEG in, the station's brand picture out as a clean PNG
/// (ADR-0237).
fn brand(args: &[String]) -> ExitCode {
    let Some(kind) = args.get(1).and_then(|k| crate::brand::Kind::parse(k)) else {
        return fail("brand takes icon or banner");
    };
    let sandboxed = match sandbox() {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let max = kind.max_bytes() as u64;
    let mut input = Vec::new();
    if let Err(e) = std::io::stdin().take(max + 1).read_to_end(&mut input) {
        return fail(&format!("cannot read the file: {e}"));
    }
    match crate::brand::process_brand(&input, kind) {
        Ok((png, report)) => {
            let mut out = std::io::stdout().lock();
            if let Err(e) = out.write_all(&png).and_then(|()| out.flush()) {
                return fail(&format!("cannot write the picture: {e}"));
            }
            let mut v = serde_json::to_value(&report).expect("the report serialises");
            v["sandbox"] = sandboxed.into();
            eprintln!("{v}");
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e.to_string()),
    }
}

/// `still [--max-width N] [--max-height N]`: a PNG or JPEG in, a PNG that fits out.
fn still(args: &[String]) -> ExitCode {
    let size = |name: &str, default: f64| -> Result<usize, String> {
        let v = arg(args, name, default)?;
        if (16.0..=8192.0).contains(&v) && v.fract() == 0.0 {
            Ok(v as usize)
        } else {
            Err(format!("{name} is a whole number of pixels, 16 to 8192"))
        }
    };
    let (max_w, max_h) = match (size("--max-width", 854.0), size("--max-height", 480.0)) {
        (Ok(w), Ok(h)) => (w, h),
        (Err(e), _) | (_, Err(e)) => return fail(&e),
    };
    let sandboxed = match sandbox() {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let mut input = Vec::new();
    if let Err(e) = std::io::stdin()
        .take(MAX_STILL_INPUT + 1)
        .read_to_end(&mut input)
    {
        return fail(&format!("cannot read the file: {e}"));
    }
    if input.len() as u64 > MAX_STILL_INPUT {
        return fail(&format!(
            "the picture is larger than {} MB",
            MAX_STILL_INPUT / 1024 / 1024
        ));
    }
    match crate::still::process_still(&input, max_w, max_h) {
        Ok((png, report)) => {
            let mut out = std::io::stdout().lock();
            if let Err(e) = out.write_all(&png).and_then(|()| out.flush()) {
                return fail(&format!("cannot write the picture: {e}"));
            }
            let mut v = serde_json::to_value(&report).expect("the report serialises");
            v["sandbox"] = sandboxed.into();
            eprintln!("{v}");
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e.to_string()),
    }
}

/// The largest avatar upload read: the browser sends a cropped square of a few hundred
/// kilobytes; the caller's own limit is lower still.
const MAX_AVATAR_INPUT: u64 = 8 * 1024 * 1024;

/// `avatar [--side N]`: a PNG or JPEG in, its middle square as a small clean PNG out (the chat's
/// `weavesignal-chat media-worker avatar`, ADR-0235).
fn avatar(args: &[String]) -> ExitCode {
    let side = match arg(args, "--side", crate::avatar::DEFAULT_SIDE as f64) {
        Ok(v) if (32.0..=512.0).contains(&v) && v.fract() == 0.0 => v as usize,
        Ok(_) => return fail("--side is a whole number of pixels, 32 to 512"),
        Err(e) => return fail(&e),
    };
    let sandboxed = match sandbox() {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let mut input = Vec::new();
    if let Err(e) = std::io::stdin()
        .take(MAX_AVATAR_INPUT + 1)
        .read_to_end(&mut input)
    {
        return fail(&format!("cannot read the file: {e}"));
    }
    if input.len() as u64 > MAX_AVATAR_INPUT {
        return fail(&format!(
            "the picture is larger than {} MB",
            MAX_AVATAR_INPUT / 1024 / 1024
        ));
    }
    match crate::avatar::process_avatar(&input, side) {
        Ok((png, report)) => {
            let mut out = std::io::stdout().lock();
            if let Err(e) = out.write_all(&png).and_then(|()| out.flush()) {
                return fail(&format!("cannot write the picture: {e}"));
            }
            let mut v = serde_json::to_value(&report).expect("the report serialises");
            v["sandbox"] = sandboxed.into();
            eprintln!("{v}");
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e.to_string()),
    }
}

/// The largest chat picture read: the caller's own limit (`attachments.max_picture_kb`) is lower.
const MAX_PICTURE_INPUT: u64 = 32 * 1024 * 1024;

/// `picture [--long-side N] [--thumb-side N]`: a PNG, JPEG or WebP in; out, the picture as the
/// chat shows it (a PNG, or a JPEG for a photograph) followed by its thumbnail, with the report
/// saying where the first ends (ADR-0262).
fn picture(args: &[String]) -> ExitCode {
    let size = |name: &str, default: usize, lo: f64, hi: f64| -> Result<usize, String> {
        let v = arg(args, name, default as f64)?;
        if (lo..=hi).contains(&v) && v.fract() == 0.0 {
            Ok(v as usize)
        } else {
            Err(format!("{name} is a whole number of pixels, {lo} to {hi}"))
        }
    };
    let (long, thumb) = match (
        size(
            "--long-side",
            crate::picture::DEFAULT_LONG_SIDE,
            640.0,
            4096.0,
        ),
        size(
            "--thumb-side",
            crate::picture::DEFAULT_THUMB_SIDE,
            64.0,
            1024.0,
        ),
    ) {
        (Ok(l), Ok(t)) => (l, t),
        (Err(e), _) | (_, Err(e)) => return fail(&e),
    };
    let sandboxed = match sandbox() {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let mut input = Vec::new();
    if let Err(e) = std::io::stdin()
        .take(MAX_PICTURE_INPUT + 1)
        .read_to_end(&mut input)
    {
        return fail(&format!("cannot read the file: {e}"));
    }
    if input.len() as u64 > MAX_PICTURE_INPUT {
        return fail(&format!(
            "the picture is larger than {} MB",
            MAX_PICTURE_INPUT / 1024 / 1024
        ));
    }
    match crate::picture::process_picture(&input, long, thumb) {
        Ok((full, small, report)) => {
            let mut out = std::io::stdout().lock();
            if let Err(e) = out
                .write_all(&full)
                .and_then(|()| out.write_all(&small))
                .and_then(|()| out.flush())
            {
                return fail(&format!("cannot write the picture: {e}"));
            }
            let mut v = serde_json::to_value(&report).expect("the report serialises");
            v["sandbox"] = sandboxed.into();
            eprintln!("{v}");
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e.to_string()),
    }
}

/// `probe [--max-seconds N] [--max-input-mb N]`: what a file to publish is and how long (1.5),
/// read packet by packet without decoding; one JSON line, no output.
fn probe(args: &[String]) -> ExitCode {
    use std::os::fd::AsFd;
    let parsed = (|| -> Result<(f64, u64), String> {
        let max = arg(args, "--max-seconds", 3.0 * 3600.0)?;
        if !(1.0..=MAX_SECONDS_LIMIT).contains(&max) {
            return Err(format!("--max-seconds is 1 to {MAX_SECONDS_LIMIT}"));
        }
        let mb = arg(args, "--max-input-mb", 700.0)?;
        if !(1.0..=16_384.0).contains(&mb) || mb.fract() != 0.0 {
            return Err("--max-input-mb is a whole number, 1 to 16384".into());
        }
        Ok((max, mb as u64))
    })();
    let (max_seconds, input_mb) = match parsed {
        Ok(p) => p,
        Err(e) => return fail(&e),
    };
    let stdin_file = as_file(std::io::stdin().as_fd());
    let sandboxed = match restrict(120) {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let input = match stdin_file {
        Some(f) => {
            if f.metadata().map(|m| m.len()).unwrap_or(0) > input_mb * 1024 * 1024 {
                return fail(&format!("the file is larger than {input_mb} MB"));
            }
            crate::Input::File(f)
        }
        None => {
            let cap = MAX_INPUT.min(input_mb * 1024 * 1024);
            let mut bytes = Vec::new();
            if let Err(e) = std::io::stdin().take(cap + 1).read_to_end(&mut bytes) {
                return fail(&format!("cannot read the file: {e}"));
            }
            if bytes.len() as u64 > cap {
                return fail(&format!("the file is larger than {} MB", cap / 1024 / 1024));
            }
            crate::Input::Bytes(bytes.into())
        }
    };
    match crate::probe(&input, max_seconds) {
        Ok(p) => {
            let mut v = serde_json::to_value(&p).expect("the report serialises");
            v["sandbox"] = sandboxed.into();
            eprintln!("{v}");
            ExitCode::SUCCESS
        }
        Err(e) => fail_media(&e),
    }
}

/// The longest sound `normalise` takes, in seconds (`--max-seconds`): four hours.
pub const MAX_SECONDS_LIMIT: f64 = 4.0 * 3600.0;

/// Standard input or output as a file, when the caller handed one over (a duplicate of the
/// descriptor: no file is opened, which Landlock forbids anyway); `None` for a pipe.
fn as_file(fd: std::os::fd::BorrowedFd<'_>) -> Option<std::fs::File> {
    let owned = fd.try_clone_to_owned().ok()?;
    let file = std::fs::File::from(owned);
    file.metadata().ok()?.is_file().then_some(file)
}

/// `normalise [--target-lufs N] [--ceiling-dbtp N] [--max-seconds N] [--max-input-mb N]
/// [--max-output-mb N] [--cpu-seconds N]`: audio in, FLAC out.
///
/// Given files as standard input and output (the control plane's way since 1.5), it reads the
/// upload twice, a block at a time, and writes the FLAC a frame at a time: an hour of sound
/// takes no more memory than a minute. Given pipes, it reads the upload into memory as before
/// (at most 256 MB).
fn normalise(args: &[String]) -> ExitCode {
    use std::os::fd::AsFd;
    let parsed = (|| -> Result<(Target, f64, u64, u64, u64), String> {
        let target = Target {
            lufs: arg(args, "--target-lufs", Target::default().lufs)?,
            ceiling_dbtp: arg(args, "--ceiling-dbtp", Target::default().ceiling_dbtp)?,
        };
        if !(-40.0..=-5.0).contains(&target.lufs) || !(-10.0..=0.0).contains(&target.ceiling_dbtp) {
            return Err("the target is -40 to -5 LUFS and the ceiling -10 to 0 dBTP".into());
        }
        let max = arg(args, "--max-seconds", DEFAULT_MAX_SECONDS)?;
        if !(1.0..=MAX_SECONDS_LIMIT).contains(&max) {
            return Err(format!("--max-seconds is 1 to {MAX_SECONDS_LIMIT}"));
        }
        let whole = |name: &str, default: f64, hi: f64| -> Result<u64, String> {
            let v = arg(args, name, default)?;
            if (1.0..=hi).contains(&v) && v.fract() == 0.0 {
                Ok(v as u64)
            } else {
                Err(format!("{name} is a whole number, 1 to {hi}"))
            }
        };
        let input_mb = whole("--max-input-mb", (MAX_INPUT / 1024 / 1024) as f64, 16_384.0)?;
        let output_mb = whole("--max-output-mb", 1024.0, 16_384.0)?;
        let cpu = whole("--cpu-seconds", 120.0, 4.0 * 3600.0)?;
        Ok((target, max, input_mb, output_mb, cpu))
    })();
    let (target, max_seconds, input_mb, output_mb, cpu) = match parsed {
        Ok(p) => p,
        Err(e) => return fail(&e),
    };
    let max_output = output_mb * 1024 * 1024;
    // Taken before the sandbox: duplicating a descriptor opens nothing, but do it first anyway.
    let stdin_file = as_file(std::io::stdin().as_fd());
    let stdout_file = as_file(std::io::stdout().as_fd());
    // The file-size limit backs the worker's own count of what it writes.
    let sandboxed = match restrict_with(cpu, max_output + 1024 * 1024) {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let input = match stdin_file {
        Some(f) => {
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            if len > input_mb * 1024 * 1024 {
                return fail(&format!("the file is larger than {input_mb} MB"));
            }
            crate::Input::File(f)
        }
        None => {
            let cap = MAX_INPUT.min(input_mb * 1024 * 1024);
            let mut bytes = Vec::new();
            if let Err(e) = std::io::stdin().take(cap + 1).read_to_end(&mut bytes) {
                return fail(&format!("cannot read the file: {e}"));
            }
            if bytes.len() as u64 > cap {
                return fail(&format!("the file is larger than {} MB", cap / 1024 / 1024));
            }
            crate::Input::Bytes(bytes.into())
        }
    };
    let done = match stdout_file {
        Some(f) => crate::process_input(&input, f, target, max_seconds, max_output).map(|(_, r)| r),
        None => crate::process_input(
            &input,
            std::io::Cursor::new(Vec::new()),
            target,
            max_seconds,
            max_output,
        )
        .and_then(|(out, report)| {
            let mut stdout = std::io::stdout().lock();
            stdout
                .write_all(out.get_ref())
                .and_then(|()| stdout.flush())
                .map_err(|e| crate::MediaError::Encode(format!("cannot write the FLAC: {e}")))?;
            Ok(report)
        }),
    };
    match done {
        Ok(report) => {
            let mut v = serde_json::to_value(&report).expect("the report serialises");
            v["sandbox"] = sandboxed.into();
            eprintln!("{v}");
            ExitCode::SUCCESS
        }
        // Named, so the caller can answer that the disk is full, or the file too long, rather
        // than that the file is bad.
        Err(e) => fail_media(&e),
    }
}
