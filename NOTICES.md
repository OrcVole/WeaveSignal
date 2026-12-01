<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Notices

WeaveSignal's own code is AGPL-3.0-only (ADR-0073); the documentation's text is CC BY-SA 4.0
(ADR-0081). This file records where anything else comes from: code ported into this
repository, software WeaveSignal runs beside its own, and data in its tests. It is updated in the
same change that brings something new in.

## Code ported into this repository

Code may be ported from AzuraCast, LibreTime, Liquidsoap and Castopod with its notices kept and
its origin recorded here (ADR-0001, ADR-0014). Nothing is ever copied from Icecast, which is
GPL-2.0 only.

| Into | From | Licence | What |
|---|---|---|---|
| `crates/feeds/src/rss.rs` | Castopod, `app/Helpers/rss_helper.php` (`get_rss_feed`, `add_category_tag`), `https://code.castopod.org/adaures/castopod`, branch `develop` at commit `e439b31ac2471f39de11fb9db0c82a23c88c1bb5` (2026-06-05), Copyright 2020 Ad Aures | AGPL-3.0-or-later, taken as AGPL-3.0-only | the order of a feed's channel and item elements; `podcast:guid` seeded from the feed address with the namespace UUID (corrected: without the scheme or trailing slash, as the namespace says); `podcast:locked` with its owner; one `podcast:person` per role; the Apple category with its plain RSS twin; the `image` block. Not ported: premium feeds, plugins, the fediverse and comment tags. The file keeps Castopod's copyright line. |

## Data from other projects

- **The Podcast Taxonomy** (`crates/feeds/data/taxonomy.json`) and **the Podcasting 2.0
  namespace's XML schema** (`crates/feeds/tests/podcast-namespace/`, used by the feed tests)
  are from `https://github.com/Podcastindex-org/podcast-namespace` at commit `d4036dc`
  (2026-10-10), unmodified, CC0-1.0.

## Artwork

- **The WeaveSignal icon** (ADR-0094) is Boxicons' "broadcast" glyph from boxicons-core
  (`https://github.com/box-icons/boxicons-core`), MIT, Copyright (c) 2026 Boxicons; the licence
  text is in `LICENSES/MIT.txt`. `packages/ui/icon/weavesignal-icon-broadcast.svg` is the glyph
  as published; `weavesignal-app-icon.svg` sets it in the dark theme's ink on its surface, and the
  studio app's window icons (`apps/studio/src-tauri/icons/`) and the documentation site's
  favicon (`docs/public/favicon.svg`) are made from that.
- **Two state glyphs** in the studio app (`apps/studio/src/lib/Glyphs.svelte`) and the
  documentation's state pictures (`docs/src/assets/states/`) are third-party icons, taken
  unmodified from Iconify on 2026-11-02 and drawn at 14 px: DESK BUSY is Reicon's "hand"
  (`https://github.com/dqev/reicon`), MIT, Copyright (c) 2025 REICON; LINK DEGRADED is with
  icons' "signal-blueprint" (`https://github.com/withevergrow/withicons`), MIT, Copyright (c)
  2026 with icons contributors. The licence text is in `LICENSES/MIT.txt`.
- **Two demo slate pictures** (`assets/stills-demo/`, ADR-0200) are third-party icons, each
  centred on the design system's dark surface with no words: Kettle FM's is Material Design
  Icons' "kettle-outline" (`https://github.com/Templarian/MaterialDesign`), Apache-2.0,
  Copyright Pictogrammers, unmodified; the demo night show's is Material Line Icons' "moon"
  (`https://github.com/cyberalien/line-md`), MIT, Copyright Vjacheslav Trushkin, at the
  animation's final frame. Both were taken from Iconify on 2026-11-03; the licence texts are in
  `LICENSES/Apache-2.0.txt` and `LICENSES/MIT.txt`, and the table is
  `assets/stills-demo/README.md`.
- **The chat's shipped avatars** (`packages/ui/avatars/`, ADR-0235) are 72 animals and
  monsters from Fluent Emoji's Flat style (`https://github.com/microsoft/fluentui-emoji`, commit
  `1ffb34c`), MIT, Copyright (c) Microsoft Corporation, fetched on 2026-11-10. Each drawing is
  unchanged, set on a soft square of colour and written as a 128-pixel WebP; the licence text
  is in `LICENSES/MIT.txt`, and the list with each source file is
  `packages/ui/avatars/manifest.json` (provenance: `packages/ui/avatars/README.md`).

## Fonts

- **The show cards' faces** (`crates/cards/fonts/`, ADR-0053) are Noto Sans 2.015 (Regular,
  SemiBold, Bold), Noto Sans Arabic 2.013 (Regular, SemiBold, Bold) and Noto Sans Mono 2.014
  (Regular), the unhinted TTFs from the Noto Project's releases
  (`https://github.com/notofonts/latin-greek-cyrillic/releases` and
  `https://github.com/notofonts/arabic/releases`), taken unmodified on 2026-10-26. Copyright
  2022 The Noto Project Authors; SIL Open Font License 1.1, whose text is in
  `LICENSES/OFL-1.1.txt`. They are compiled into the control plane so every server draws the
  same card; they are not sold on their own, and "Noto" is not used as the name of anything
  derived from them. A binary distribution must carry `LICENSES/OFL-1.1.txt` with this notice.
  The Cloudron image also carries the Regular, SemiBold and Bold files unmodified, in
  `/usr/local/share/fonts/noto-sans/` beside `OFL-1.1.txt`, for the video slate's text (ADR-0227).
- **The station's mark on a card** is the WeaveSignal icon's Boxicons "broadcast" glyph (MIT,
  above), drawn in the show's colour until a station uploads its own logo.

## Software WeaveSignal runs beside its own

Each keeps its own licence and runs as its own process or library; none is modified.

| Component | Version tested | Licence | Used for |
|---|---|---|---|
| LiveKit server | 1.13.10 | Apache-2.0 | the live room, its TURN |
| Liquidsoap | 2.5.0-rc2, built from source with one upstream fix after the release and one change of our own applied (`deploy/images/liquidsoap`, `patches/`; see "Liquidsoap and FFmpeg" below) | GPL-2.0-or-later | playout and `icecast.server`, running the fixed scripts in `playout/` |
| FFmpeg (`libavcodec`, `libavformat`, `libavfilter`, `libavdevice`, `libavutil`, `libswresample`, `libswscale`) | 8.0.1, Ubuntu 26.04's packages | GPL-2.0-or-later as Ubuntu builds it (`--enable-gpl`, never `--enable-nonfree`) | linked by Liquidsoap: decoding files and the desk's Matroska over SRT; never by our code |
| GStreamer core, base, good, bad | 1.28.9 (Fedora 44's packages, the Compose images) and 1.28.2 (Ubuntu 26.04's, the Cloudron image); the SRT and `voaacenc` plugins in the Compose images are built from the 1.28.8 source | LGPL-2.1-or-later | the desk's media pipeline |
| gst-plugins-rs (`webrtc`, with LiveKit) | 0.15.4 | MPL-2.0 | `livekitwebrtcsrc` and `livekitwebrtcsink` |
| gst-plugins-rs (`isobmff`, `hlssink3`, `dav1d`) | 0.15.4 | MPL-2.0 | the video path (M5): `cmafmux`, `hlscmafsink`, `dav1ddec` |
| SVT-AV1 | 3.1.2 (Fedora's, the Compose images); 2.3.0 (Ubuntu 26.04's `libsvtav1enc2`, the Cloudron image, ADR-0227) | BSD-3-Clause-Clear (with the AOM patent licence) | AV1 encoding without a GPU, through `svtav1enc` |
| dav1d | as packaged | BSD-2-Clause | decoding guests' AV1 cameras |
| libvpx | as packaged | BSD-3-Clause | VP8 and VP9 cameras, and the programme picture in the room |
| NVIDIA driver (NVENC, CUDA) | the host's | proprietary, not shipped | AV1 encoding where the station has an NVIDIA GPU (`nvav1enc`); never in our images |
| libsrt | 1.5.7 | MPL-2.0 | SRT between the desk and playout |
| libopus | as packaged | BSD-3-Clause | Opus, through GStreamer and Liquidsoap |
| LAME (`libmp3lame`) | Ubuntu 26.04's `libmp3lame0` (the Liquidsoap image and the Cloudron image) | LGPL-2.0-or-later | the MP3 compatibility stream (ADR-0002), off unless the station turns it on; linked by Liquidsoap, not by our code. MP3's patents have expired (2017) |
| PostgreSQL | 18 | PostgreSQL | the control plane's data (ADR-0082) |
| nginx | 1.30 (Alpine 3.24's package) | BSD-2-Clause | the HLS edge image (`deploy/images/edge`), a pull-through cache configured at start |
| Icecast | 2.5.0 (Alpine 3.24's package) | GPL-2.0-only | the audio relay image (`deploy/images/edge`), configured at start; none of its code is in this repository |
| Astro, Starlight | 7.4.2, 0.42.7 | MIT | the documentation site |
| Tauri | 2.12.5 | MIT OR Apache-2.0 | the studio app's shell |
| WebKitGTK | 2.54.1 (the system's) | LGPL-2.1-or-later and BSD | the studio app's webview on Linux |
| Svelte, Vite | 5.57.2, 8.3.5 | MIT | the studio app's interface and the public pages, and their builds |
| Event Calendar (`@event-calendar/core`) | 5.18.1 | MIT | the Schedule tab's week grid, behind the adapter in `apps/studio/src/schedule/calendar/` (ADR-0185) |
| hls.js | 1.7.3 | Apache-2.0 | the player's HLS (AV1 and Opus in fMP4, the audio-only toggle), bundled unmodified, loaded only when play is pressed |
| livekit-client | 2.23.0 | Apache-2.0 | the join pages' room client (`apps/web`), bundled unmodified; it brings `@livekit/protocol`, `@livekit/mutex` and `rxjs` (Apache-2.0), `@bufbuild/protobuf` (Apache-2.0 and BSD-3-Clause), `webrtc-adapter` (BSD-3-Clause), `events`, `jose`, `loglevel`, `sdp`, `sdp-transform` (MIT), `tslib` (0BSD) and `machina` (MIT or GPL, taken as MIT); `apps/web/pnpm-lock.yaml` pins each |
| OpenH264 (`libopenh264`) | 2.6.0: Cisco's binary, from Fedora's `fedora-cisco-openh264` repository (the Compose images); Ubuntu 26.04's `libopenh264-8` 2.6.0+dfsg, built from source by Ubuntu (the Cloudron image) | BSD-2-Clause | rtmp-out: RTMP out's `compatible` H.264 (ADR-0230's exception, RTMP out only), through `openh264enc`, only while such a destination is on; also a dependency of libheif (Fedora) and of Ubuntu's gstreamer1.0-plugins-bad. Cisco's binary carries Cisco's AVC patent licence only "for the personal use of a consumer or other uses in which it does not receive remuneration", and only as Cisco distributes it; inside our image it is redistributed, so that licence does not follow it. Ubuntu's build from source never carried it. Either way, a station that streams for remuneration may need its own (research `2026-11-06-rtmp-out.md`) |
| vo-aacenc | 0.1.3 (built from source in the desk image; Ubuntu 26.04's `libvo-aacenc0` in the Cloudron image) | Apache-2.0 | rtmp-out: RTMP out's `compatible` AAC-LC, through `voaacenc`. FFmpeg's encoder is not used: Fedora's libavcodec-free links fdk-aac. fdk-aac (not free software) is not used anywhere; the server image removes Fedora's `fdk-aac-free` and its GStreamer plugin |

### What the desktop packages carry (M10)

The `.deb` and `.rpm` hold only the studio app and its icons; WebKitGTK and GTK come from the
system. Two packages carry other people's code, unmodified, each under its own licence:

| Package | Carries | Licence |
|---|---|---|
| AppImage | WebKitGTK 4.1, GTK 3, GLib, libsoup, GStreamer and the other libraries `ldd` finds, as packaged by Ubuntu 22.04 when built; linuxdeploy's GTK plugin's start-up hook; AppImageKit's `AppRun` | LGPL-2.1-or-later and LGPL-2.0-or-later for the libraries, with others as each library says; MIT for linuxdeploy's hook and `AppRun`. The source of each library is the one Ubuntu 22.04 publishes for that package version |
| Windows installer | Microsoft's `WebView2Loader.dll`, from the `webview2-com-sys` crate 0.39.1; `nsis_tauri_utils.dll` 0.5.3 (Tauri's NSIS plugin); the NSIS installer stub 3.11 | Microsoft's WebView2 SDK licence (redistributable; to be confirmed before the first release); MIT or Apache-2.0; zlib/libpng for NSIS |

The build downloads linuxdeploy, its AppImage plugin, `AppRun` and `nsis_tauri_utils.dll` from
the Tauri and linuxdeploy projects' release pages when it first runs (`deploy/desktop/build.sh`).

### GStreamer elements the desk uses

The desk uses only these elements (ADR-0003 asks for the list); none is GPL.

| Element | Plugin set | Licence |
|---|---|---|
| `audiomixer`, `audiotestsrc`, `audioconvert`, `audioresample`, `volume`, `opusenc`, `opusdec`, `oggdemux` | base | LGPL-2.1-or-later |
| `tee`, `queue`, `capsfilter`, `fakesink` | core | LGPL-2.1-or-later |
| `matroskamux`, `matroskademux`, `souphttpsrc` | good | LGPL-2.1-or-later |
| `srtsink`, `srtsrc` | bad (with libsrt, MPL-2.0) | LGPL-2.1-or-later |
| `livekitwebrtcsrc`, `livekitwebrtcsink`, `webrtcbin` and the elements inside them | gst-plugins-rs `webrtc`; bad | MPL-2.0; LGPL-2.1-or-later |
| `videotestsrc`, `videoconvert`, `videoscale`, `videorate`, `textoverlay`, `appsrc`, `appsink` | base | LGPL-2.1-or-later |
| `vp8dec`, `vp9dec`, `qtdemux` | good | LGPL-2.1-or-later |
| `av1parse`, `av1dec`, `svtav1enc`, `nvav1enc`, `cudaupload` | bad | LGPL-2.1-or-later |
| `cmafmux`, `hlscmafsink`, `dav1ddec` | gst-plugins-rs `isobmff`, `hlssink3`, `dav1d` | MPL-2.0 |
| rtmp-out: `openh264enc`, `h264parse`, `aacparse`, `rtmp2sink`, `nvh264enc` | bad (`openh264enc` from Fedora's `gstreamer1-plugin-openh264`, over Cisco's BSD-2-Clause binary; in the Cloudron image, Ubuntu's gstreamer1.0-plugins-bad over Ubuntu's own build) | LGPL-2.1-or-later |
| rtmp-out: `voaacenc` | bad, built in the desk image against vo-aacenc (Apache-2.0); in the Cloudron image, Ubuntu's gstreamer1.0-plugins-bad | LGPL-2.1-or-later |

`souphttpsrc`, `oggdemux`, `opusdec`, `srtsrc`, `matroskademux` and `qtdemux` appear in tests only (and, for RTMP out, `flvdemux` and `openh264dec`). The FLV tags RTMP out sends, classic and Enhanced RTMP, are written by the desk's own code (`crates/desk/src/flv.rs`). The desk image also carries FFmpeg (Fedora's `ffmpeg-free`, GPL-3.0-or-later as Fedora builds it) for the VMAF measurement; the server image does not.

## Liquidsoap and FFmpeg

**What 1.4 ships.** Every route runs one Liquidsoap build: the Cloudron image carries it, and the
`weavesignal-liquidsoap` image (published beside the server image; the Compose bundle and the Quadlets
run it for playout and the listener process) is it. Both carry Liquidsoap
2.5.0-rc2 built by this project from the release's source (`deploy/images/liquidsoap/Containerfile`),
linked to Ubuntu 26.04's own FFmpeg and codec libraries. The build removes Liquidsoap's fdk-aac module
(and its NDI and StereoTool bindings, and its sound card and plugin modules) from the source tree
before compiling, and fails unless the binary and every library it loads are free of fdk-aac and of any
FFmpeg configured `--enable-nonfree` (`deploy/images/liquidsoap/check-free.sh`, run in both images).
fdk-aac is not used anywhere in what 1.4 ships. Each image lists what it was built from:
`/usr/share/weavesignal/liquidsoap-opam.txt` (Liquidsoap's source checksum, the OCaml compiler, the
opam-repository commit, and every OCaml package with its version) and
`/usr/share/weavesignal/packages.txt` (every Ubuntu package with its version).

**What earlier releases carried.** From 1.0.0 to 1.3.4 the Cloudron image installed Savonet's
Liquidsoap package `liquidsoap_2.5.0-ubuntu-resolute-ocaml5.5.1-1_amd64.deb` (2.5.0-rc1). That package's
binary contains a static FFmpeg configured with `--enable-nonfree --enable-libfdk-aac`, and FFmpeg's
own build then describes its libraries as "nonfree and unredistributable"; Liquidsoap's own fdk-aac
encoder is linked too. This file said until 1.4 that fdk-aac was not used anywhere, which was not true
of that image. WeaveSignal's scripts never encoded AAC with it. Upstream's `savonet/liquidsoap` images
(2.5.0-rc1, used by the Compose bundle and the Quadlets from 1.0.0 to 1.3.4, and 2.5.0-rc2) are built
the same way. WeaveSignal did not redistribute those images: a station's own Podman or Docker pulled
them from Docker Hub. From 1.4 the bundle runs the project's image instead (`LIQUIDSOAP_IMAGE` in
`.env` names another).

**Source.** Liquidsoap, the OCaml libraries linked into it and libsrt are free software under the GPL,
LGPL and other licences named in each package. The source of everything this build compiles is kept
with each release on the project's forge (`https://forgejo.weavesignal.top/WeaveSignal/weavesignal/releases`):
the Liquidsoap release tarball, the OCaml compiler's source, the opam-repository snapshot, the archive
of every OCaml package at the version the image lists, libsrt's source, and the recipe in this
repository. The `weavesignal-liquidsoap` image is amd64 only. The Ubuntu packages in the images are Ubuntu's, unmodified; their source is in Ubuntu's
archive under the same package name and version (`apt-get source <package>=<version>`). Anyone who
received an image can also ask for any of this source by email to info@weavesignal.top, for at least
three years after that release.

**One upstream fix is applied to the release's source** (`deploy/images/liquidsoap/patches/`), unchanged and
under Liquidsoap's own licence (GPL-2.0-or-later): savonet/liquidsoap commit 485d1f919 (pull request #5687,
2026-11-21, after 2.5.0-rc2), "icecast.server: put mount outputs on the server clock before they exist". Without
it the listener server sometimes failed to build a stream mount ("Clocks icecast.server and … cannot be
unified") and then stopped serving streams properly until restarted. The patch file is the corresponding source
of that change, kept with this repository and with the sources published beside each release.

**One change of our own is applied as well** (`patches/0002-harbor-dynamic-source-clients-keep-their-prebuffer.patch`,
written by the WeaveSignal contributors on 2026-11-30; not from upstream, offered to it), under Liquidsoap's
licence (GPL-2.0-or-later) as part of Liquidsoap: in `src/core/optionals/ffmpeg/lib/io/harbor_dynamic.ml`,
`icecast.server`'s source clients keep their pre-buffer (the `buffer` of `input.harbor.dynamic.regexp`, 12 s)
again, as Liquidsoap's own specification of it says (`spec/io.md` §10.6). In 2.5.0-rc2 a source client counted
itself ready as soon as it held any data, so the listener mounts no longer held about 12 s of the programme as
they did in 2.5.0-rc1, and a moment's stall of the listener process reached every listener as a gap. The patch
file is the corresponding source of that change, kept with this repository and with the sources published
beside each release.

## Rust dependencies

Every crate the workspace depends on is under a licence in `deny.toml`'s list (MIT,
Apache-2.0, BSD-3-Clause, BSL-1.0, ISC, MPL-2.0, Unicode-3.0, Unlicense, Zlib, or a choice among
them; the studio app's updater, tauri-plugin-updater 2.14.0, is MIT OR Apache-2.0 and uses the
platform's TLS rather than rustls. The control plane's webhook deliveries (ADR-0195) do use rustls, through ureq's `rustls` feature (and so does the chat's ureq when the two are built together, though the chat calls only the control plane over http): rustls (Apache-2.0 OR ISC OR MIT), ring (Apache-2.0 AND ISC), rustls-webpki and untrusted (ISC), and webpki-roots, Mozilla's root certificates as data (CDLA-Permissive-2.0), all unmodified, so `deny.toml` allows ISC and CDLA-Permissive-2.0 and nothing else came in with them (`cargo deny list` names only these five). Both are permissive and compatible with distributing the whole under AGPL-3.0-only; a binary distribution carries their notices as these crates ship them (`LICENSE` in each, and for webpki-roots the CDLA-Permissive-2.0 text, its section 3.1), as it does every crate's; MPL-2.0 arrives with the studio app's Tauri and WebKitGTK crates, and with Symphonia in
the media worker, all unmodified); `just licences` checks it with `cargo deny check licenses`, and `Cargo.lock` names each crate
and version.

rtmp-out: the control plane also calls ring (Apache-2.0 AND ISC, the same crate rustls brings, unmodified) itself, to seal RTMP stream keys with ChaCha20-Poly1305 in the database (ADR-0230).

The media worker (`crates/media`) is linked into the control plane and, since chat avatars
(ADR-0235), into the chat service too, which runs it on a chatter's uploaded picture (`png`, MIT OR
Apache-2.0, and `zune-jpeg`, MIT OR Apache-2.0 OR Zlib). It parses untrusted audio with these, all pure Rust and
unmodified: Symphonia 0.6.1 (MPL-2.0; WAV, FLAC, MP3, Vorbis, AAC), opus-decoder 0.1.1 (MIT OR
Apache-2.0), ogg 0.9.2 (BSD-3-Clause), ebur128 0.1.10 (MIT), flacenc 0.5.1 (Apache-2.0), and
landlock 0.4.7 and rustix 1.1.5 (MIT OR Apache-2.0) for its sandbox. Two faults found in them
are worked around in our code, not patched: opus-decoder's multistream packet split
(`crates/media/src/multistream.rs`) and flacenc's STREAMINFO minimum block size.

WHIP for remote DJs (17d) brings a WebRTC stack into the ingest (`crates/ingest`), which runs
it on what a host's OBS sends: str0m 0.25.0 (MIT OR Apache-2.0; ICE-lite, DTLS, SRTP and RTP, sans
I/O) with its sub-crates str0m-proto, str0m-aws-lc-rs, dimpl and sctp-proto (MIT OR Apache-2.0),
all unmodified, and for its cryptography aws-lc-rs (ISC AND Apache-2.0) over aws-lc-sys (ISC,
Apache-2.0, MIT, BSD-3-Clause and MIT-0 for the parts of AWS-LC and BoringSSL it builds), each
inside `deny.toml`'s list. Only the Opus payloads leave the supervisor; the decoding worker reads
them as before.

Pictures posted in the chat (ADR-0262) bring two more crates into the media worker, both pure
Rust, single-threaded and unmodified: image-webp 0.2.4 (MIT OR Apache-2.0), which reads a WebP,
and jpeg-encoder 0.7.1 ((MIT OR Apache-2.0) AND IJG), which writes a photograph as a JPEG.
**This software is based in part on the work of the Independent JPEG Group**: jpeg-encoder's
forward DCT (`src/fdct.rs`) is ported from mozjpeg's IJG code, whose licence asks that the
documentation say so; `deny.toml` allows `IJG` for this crate.

## The default loop in `assets/default-loop/`

`default-loop.flac` is the loop a new station plays until it adds its own fallback files (ADR-0130).
It is WeaveSignal's own work: 32 seconds of sine tones, synthesised by `make.sh` beside it, with no
sample or recording of anyone else's in it. The recording is released under CC0-1.0
(`LICENSES/CC0-1.0.txt`), so a station may keep it, change it or replace it freely; `make.sh` is
code and AGPL-3.0-only.

## The phone line's consent words in `assets/phone/`

`phone-words-alba.opus` and `phone-words-edinburgh.opus` are the words a phone caller hears until
a station records its own (17f; the operator chose them on 2026-11-20). Each says "You're through
to the studio, and your call may go on air and be recorded. Press any key to carry on." in about
7 seconds, Ogg Opus at 64 kbit/s, mono 48 kHz, set to −18 LUFS. Both were synthesised with Piper
(piper-tts 1.8.0, GPL-3.0-or-later; the program is not shipped, only the audio it made) and the
voices of rhasspy/piper-voices (MIT), at commit `42301ec547bc2939386cf0ae9f9050ca05b1d3af`:

- `phone-words-alba.opus`: the voice `en_GB-alba-medium`, trained on the Alba speech corpus,
  C. Valentini-Botinhao and J. Yamagishi, University of Edinburgh, 2019,
  <https://doi.org/10.7488/ds/2506>, CC BY 4.0. **The corpus adds: "The Creative Commons licence
  does not affect the moral rights of the voice talent with respect to the recordings. Any use
  derogatory to the voice talent is prohibited."**
- `phone-words-edinburgh.opus`: the voice `en_GB-vctk-medium`, speaker p285, trained on the CSTR
  VCTK Corpus 0.92, J. Yamagishi, C. Veaux and K. MacDonald, University of Edinburgh, 2019,
  <https://doi.org/10.7488/ds/2645>, CC BY 4.0.
- Both voices were finetuned from a base trained on the Hi-Fi Multi-Speaker English TTS Dataset
  (NVIDIA, reader 92, Cori Samuel, from LibriVox), <https://www.openslr.org/109/>, CC BY 4.0.

The recordings are released under CC BY 4.0 (`LICENSES/CC-BY-4.0.txt`; each file's `.license`
beside it). Whether CC BY reaches a model's output is a legal question: the attribution above is
given as if it does. That the GPL of the program that made them does not reach them is the
maintainers' inference (the usual reading of the GPL FAQ), not yet confirmed.

## In `spike/`

Spike 01's harness and results are measurements, not product code.

- `spike/harness/web/livekit-client.umd.js` is LiveKit's JavaScript client as published,
  Apache-2.0, unmodified.
- The synthetic talk show (`spike/talkshow/`) builds its voices locally and keeps them out of
  git: two consented personal-use voice clones, and four speakers from the CSTR VCTK Corpus
  (ODC-By 1.0; attribution in the ignored `voices/ATTRIBUTION.txt`). Nothing derived from
  them is committed.

## Sound effects in `assets/carts-demo/`

The default cart pack: 50 sounds, cut, loudness-set and re-encoded to Ogg Opus. Most are CC0 (Freesound) or public domain (Wikimedia Commons), and two tones are made for WeaveSignal; the full table, with each file's source page, is `assets/carts-demo/CREDITS.md`. These need credit (CC BY):

- `laugh-2.opus`: "Laughing Audience mic 1 - Laughtrack 4" by aarrnnoo (Freesound), <https://freesound.org/people/aarrnnoo/sounds/520373/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `aww-1.opus`: "awww 01.wav" by tim.kahn (Freesound), <https://freesound.org/people/tim.kahn/sounds/336998/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `rimshot-1.opus`: "Drum_ComedyRimshot.wav" by xtrgamr (Freesound), <https://freesound.org/people/xtrgamr/sounds/432972/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `crickets-1.opus`: "Crickets.wav" by ItsTheGoodstuff (Freesound), <https://freesound.org/people/ItsTheGoodstuff/sounds/656116/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `tick-1.opus`: "Ticking Clock, A.wav" by InspectorJ (www.jshaw.co.uk) of Freesound.org, <https://freesound.org/people/InspectorJ/sounds/343130/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `tada-1.opus`: "Ta-daa fanfare.wav" by TwinOak (Freesound), <https://freesound.org/people/TwinOak/sounds/564404/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `phone-hangup-1.opus`: "old_bakelite_telephone_hang_up_handset.wav" by magedu (Freesound), <https://freesound.org/people/magedu/sounds/352231/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `cash-register-1.opus`: "Cash Register" by kiddpark (Freesound), <https://freesound.org/people/kiddpark/sounds/201159/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `cuckoo-1.opus`: "Cuckoo Clock, Single, A.wav" by InspectorJ (www.jshaw.co.uk) of Freesound.org, <https://freesound.org/people/InspectorJ/sounds/398194/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `whoosh-1.opus`: "Jet_Whoosh.WAV" by Benboncan (Freesound), <https://freesound.org/people/Benboncan/sounds/167563/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `reverse-cymbal-1.opus`: "Reverse Cymbal Crash Sweep" by Alastair_Pursloe (Freesound), <https://freesound.org/people/Alastair_Pursloe/sounds/134941/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `rewind-1.opus`: "Tape Deck Rewind" by j_soundeffects (Freesound), <https://freesound.org/people/j_soundeffects/sounds/845650/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `gong-1.opus`: "Orchestral_Concert_TamTam_Gong_02.wav" by pjcohen (Freesound), <https://freesound.org/people/pjcohen/sounds/413625/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `thunder-1.opus`: "Huge Thunder Crack [XY + MS]" by -CASK- (Freesound), <https://freesound.org/people/-CASK-/sounds/732992/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `airhorn-1.opus`: "Free Dancehall Air Horn Sound Effect (EFX)" by neilyhype (Freesound), <https://freesound.org/people/neilyhype/sounds/557337/>, CC BY 3.0 (<https://creativecommons.org/licenses/by/3.0/>); cut, loudness-set and re-encoded.
- `news-sting-2.opus`: "News End Signature.wav" by mansardian (Freesound), <https://freesound.org/people/mansardian/sounds/61322/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `fanfare-1.opus`: "Music: Orchestral Victory Fanfare" by Sheyvan (Freesound), <https://freesound.org/people/Sheyvan/sounds/470083/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
- `bed-3.opus`: "NewsJingle-Intro.flac" by copyc4t (Freesound), <https://freesound.org/people/copyc4t/sounds/218372/>, CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>); cut, loudness-set and re-encoded.
