// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! A measurement, not a check (1.5): how much memory writing an episode's tags and card into a
//! large published file takes, since the control plane does it in its own process. Run with
//! `WEAVESIGNAL_TAGS_FILE=<a scratch copy of a large .mp3 or .m4a> cargo test -p
//! weavesignal-feeds --test tags_memory -- --ignored --nocapture`; the file is changed.

use weavesignal_feeds::tags::{self, EpisodeTags};

fn peak_rss() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
    line.split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u64>()
        .unwrap()
        * 1024
}

#[test]
#[ignore = "a measurement: set WEAVESIGNAL_TAGS_FILE"]
fn writing_the_tags_of_a_large_file_holds_this_much() {
    let path = std::path::PathBuf::from(std::env::var("WEAVESIGNAL_TAGS_FILE").unwrap());
    let art = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/stills-demo/kettle-fm.png"),
    )
    .unwrap();
    let size = std::fs::metadata(&path).unwrap().len();
    std::fs::write("/proc/self/clear_refs", "5").unwrap();
    let before = peak_rss();
    let t = EpisodeTags {
        title: "The Forth's lost ferries".into(),
        show: "Saturday Night Kettle".into(),
        hosts: vec!["Eilidh Fraser-MacLeod".into()],
        station: "Kettle FM".into(),
        series: Some(3),
        episode: Some(14),
        date: None,
        description: String::new(),
        copyright: None,
        url: None,
    };
    let start = std::time::Instant::now();
    tags::write(&path, &t, &art).unwrap();
    let back = tags::read(&path).unwrap();
    println!(
        "file {} MB: tags written in {:.1} s, the process grew by {} MB (peak {} MB); read back {:?}",
        size / 1024 / 1024,
        start.elapsed().as_secs_f64(),
        peak_rss().saturating_sub(before) / 1024 / 1024,
        peak_rss() / 1024 / 1024,
        back.title
    );
}
