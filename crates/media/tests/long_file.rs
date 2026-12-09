// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! A long file is read and written a block at a time (1.5): the worker's heap stays small
//! however long the sound is. Before 1.5 it held the whole upload, then every decoded sample,
//! then every sample again as integers: an hour of stereo was about 2.8 GB.

use std::io::{Seek, SeekFrom, Write};

use weavesignal_media::{Input, Target, process_input_keeping};

/// The process's peak resident memory since the last reset, in bytes (Linux: `VmHWM`).
fn peak_rss() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
    let kb: u64 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    kb * 1024
}

/// Start counting the peak again from what the process holds now.
fn reset_peak() {
    std::fs::write("/proc/self/clear_refs", "5").unwrap();
}

/// A WAV of `secs` of a sine, written to a file a second at a time.
fn long_wav(file: &mut std::fs::File, secs: u32) {
    let rate = 48_000u32;
    let data_len = secs * rate * 2 * 2;
    let mut h = Vec::new();
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&(36 + data_len).to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&2u16.to_le_bytes());
    h.extend_from_slice(&rate.to_le_bytes());
    h.extend_from_slice(&(rate * 4).to_le_bytes());
    h.extend_from_slice(&4u16.to_le_bytes());
    h.extend_from_slice(&16u16.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend_from_slice(&data_len.to_le_bytes());
    file.write_all(&h).unwrap();
    let mut second = Vec::with_capacity(rate as usize * 4);
    for i in 0..rate {
        let t = f64::from(i) / f64::from(rate);
        let v = (0.3 * (2.0 * std::f64::consts::PI * 440.0 * t).sin() * 32767.0) as i16;
        second.extend_from_slice(&v.to_le_bytes());
        second.extend_from_slice(&v.to_le_bytes());
    }
    for _ in 0..secs {
        file.write_all(&second).unwrap();
    }
    file.flush().unwrap();
}

#[test]
fn a_long_file_is_normalised_in_little_memory() {
    let dir = std::env::temp_dir().join(format!("ws-media-long-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (inp, outp) = (dir.join("in.wav"), dir.join("out.flac"));
    let secs = 120;
    let mut f = std::fs::File::create(&inp).unwrap();
    long_wav(&mut f, secs);
    drop(f);
    let input = Input::File(std::fs::File::open(&inp).unwrap());
    let out = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&outp)
        .unwrap();
    reset_peak();
    let before = peak_rss();
    // A file longer than what may be kept is decoded twice and never held: here the two minutes
    // against a cap of one (the real cap, ten minutes, would make this file take a minute to write).
    let one_minute = 48_000 * 2 * 60;
    let (mut out, report) =
        process_input_keeping(&input, out, Target::default(), 600.0, u64::MAX, one_minute).unwrap();
    let grew = peak_rss().saturating_sub(before);
    // Two minutes of 48 kHz stereo is 46 MB as floats; the old way held the file (23 MB), the
    // floats and the integers (46 MB each) and the FLAC at once. A block at a time is under 1 MB.
    assert!(
        grew < 16 * 1024 * 1024,
        "the process grew by {} MB",
        grew / 1024 / 1024
    );
    assert_eq!(report.duration_ms, u64::from(secs) * 1000);
    // A 440 Hz sine at 0.3 of full scale in stereo, K-weighted.
    assert!((report.integrated_lufs - -11.14).abs() < 0.1, "{report:?}");
    // The STREAMINFO written again at the end names every sample, and the file reads back.
    out.seek(SeekFrom::Start(0)).unwrap();
    let flac = std::fs::read(&outp).unwrap();
    assert_eq!(&flac[..4], b"fLaC");
    let total = u64::from_be_bytes([
        0,
        0,
        0,
        flac[21] & 0x0f,
        flac[22],
        flac[23],
        flac[24],
        flac[25],
    ]);
    assert_eq!(total, u64::from(secs) * 48_000);
    let back = weavesignal_media::decode(&flac, 600.0).unwrap().0;
    assert_eq!(back.frames(), secs as usize * 48_000);
    std::fs::remove_dir_all(&dir).unwrap();
}
