// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// The Library tab and publishing a podcast episode (1.5), as pure rules and words
// (docs/reference/design/1-5-library-publishing.md): who may do what, how a size, a length and
// a date are written, what each state of a file being added says, what the footer says of the
// space, and what the Podcast panel says of an episode. No store and no request is in here, so
// every sentence is tested on its own (library.test.ts).
//
// Every limit printed is the station's: the longest track, the largest file, the reserve, a
// published file's limits. Nothing here holds a figure of its own; a station may say less than
// the first build's 3 hours and 700 MB, and the words follow it.
//
// The words (the design's section 2): Library, Track, Category, Play between shows, Switched
// off, Add tracks, Stop (never Cancel: that closes a dialog), Listen (never Play: Play is the
// air's word), Publish, Unpublish, Held back, Taken down.

import { FieldError, type Me } from './api.ts';
import { MONTHS, parts } from '../schedule/model.ts';
import type { BetweenShows, Category, PodcastLimits, PodcastView, Space, Track, TrackSort } from './libraryApi.ts';

// ---- who may do what (the design's section 7; the station is the authority) ----

/** What this window may do in the library: `change` (an admin, a producer, the station key),
 *  `read` (a presenter: look and listen), or `none` (a screener, or nobody signed in). */
export type LibraryRole = 'change' | 'read' | 'none';

export function libraryRole(me: Me | null | undefined): LibraryRole {
  if (!me) return 'none';
  if (me.kind === 'station' || me.role === 'admin' || me.role === 'producer') return 'change';
  return me.role === 'presenter' ? 'read' : 'none';
}

/** Whether this window draws the Library tab: everyone but a screener, on a real station. */
export function hasLibraryTab(me: Me | null | undefined, sandbox: boolean): boolean {
  return !sandbox && libraryRole(me) !== 'none';
}

/** Play between shows is an admin's (and the station key's) to change; everyone else reads it. */
export function mayPlayBetween(me: Me | null | undefined): boolean {
  return !!me && (me.kind === 'station' || me.role === 'admin');
}

/** `⌃7` where the tab is not drawn: what the key says. */
export const NO_TAB = { title: 'The Library is for presenters, producers and admins', message: 'This account has no Library tab.' } as const;
/** `N` in a presenter's window. */
export const READ_ONLY_ADD = { title: 'You can look and listen', message: 'A producer or an admin adds tracks.' } as const;
export const READ_ONLY = 'You can look and listen. A producer or an admin adds and changes tracks.';
export const PREPARING_WHY = 'This window is preparing. Switch to Live to change what plays.';
export const OFFLINE_WHY = 'Not connected. This waits for the link.';

/** Whether a key of the Library tab acts where the focus is (the design's section 8): `N` and
 *  `/` anywhere on the tab; `↑`, `↓` and `⏎` only while the list itself has the focus; `Space`
 *  there, and on the track's page away from its controls. A focused button, field, select or
 *  slider keeps its own Space, ⏎ and arrows. */
export function libraryKeyHere(what: 'add' | 'search' | 'up' | 'down' | 'open' | 'listen', active: Pick<Element, 'matches' | 'closest'> | null | undefined): boolean {
  if (what === 'add' || what === 'search') return true;
  if (!active) return false;
  if (active.matches('[data-library-keys]')) return true;
  if (what !== 'listen') return false;
  return !!active.closest('[data-panel="library.track"]') && !active.matches('button, input, select, textarea, a[href], [role="slider"], [contenteditable]');
}

// ---- how things are written (the design's section 2) ----

const MB = 1024 * 1024;
const en = (n: number): string => n.toLocaleString('en-GB');
const MINUS = '−';

/** A size: MB below 1,000 MB (one decimal under 10 MB), GB above, with one decimal. The
 *  station counts a megabyte as 1,024 kilobytes, and so do these, so its limits read as it set
 *  them (700 MB, not 734). */
export function sizeWords(bytes: number): string {
  const mb = Math.max(0, bytes) / MB;
  if (mb >= 1000) return `${(mb / 1024).toFixed(1).replace(/\.0$/, '')} GB`;
  if (mb < 10) return `${mb.toFixed(1)} MB`;
  return `${Math.round(mb)} MB`;
}

/** `212 of 648 MB`: both in the total's unit. */
export function ofWords(sent: number, total: number): string {
  const [a, b] = [sizeWords(Math.min(sent, total)), sizeWords(total)];
  const unit = b.slice(-2);
  if (a.endsWith(unit)) return `${a.slice(0, -3)} of ${b}`;
  // The part is still in MB while the whole is in GB: say the part in GB too.
  return `${(sent / MB / 1024).toFixed(1)} of ${b}`;
}

const pad = (n: number): string => String(n).padStart(2, '0');

/** A length: `4:12` under an hour, `1 h 58 min` from an hour. */
export function lengthWords(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  if (s < 3600) return `${Math.floor(s / 60)}:${pad(s % 60)}`;
  const m = Math.round(s / 60);
  return `${Math.floor(m / 60)} h ${m % 60} min`;
}

/** Lengths added up: `73 h 40 min`, `52 min`, `under a minute`. */
export function sumWords(ms: number): string {
  const m = Math.round(Math.max(0, ms) / 60_000);
  if (m < 1) return ms > 0 ? 'under a minute' : '0 min';
  return m >= 60 ? `${en(Math.floor(m / 60))} h ${m % 60} min` : `${m} min`;
}

/** A length said aloud: `1 minute 12 seconds`, `1 hour 58 minutes`. */
export function spokenLength(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  const many = (n: number, word: string) => `${en(n)} ${word}${n === 1 ? '' : 's'}`;
  const [h, m, sec] = [Math.floor(s / 3600), Math.floor((s % 3600) / 60), s % 60];
  if (h) return m ? `${many(h, 'hour')} ${many(m, 'minute')}` : many(h, 'hour');
  if (m) return sec ? `${many(m, 'minute')} ${many(sec, 'second')}` : many(m, 'minute');
  return many(sec, 'second');
}

/** A limit on length as the station states it, in seconds: `3 hours`, `90 minutes`,
 *  `2 hours 30 minutes`. */
export function limitWords(seconds: number): string {
  const m = Math.round(seconds / 60);
  const many = (n: number, word: string) => `${en(n)} ${word}${n === 1 ? '' : 's'}`;
  if (m < 120 && m % 60 !== 0) return many(m, 'minute');
  return m % 60 ? `${many(Math.floor(m / 60), 'hour')} ${many(m % 60, 'minute')}` : many(m / 60, 'hour');
}

/** `5 Dec 2026`, in the station's time zone; `long` gives `5 December 2028`. */
export function dateWords(ms: number, zone: string, long = false): string {
  const p = parts(ms, zone);
  if (!long) return `${p.d} ${MONTHS[p.m - 1]} ${p.y}`;
  const month = new Intl.DateTimeFormat('en-GB', { month: 'long', timeZone: 'UTC' }).format(new Date(Date.UTC(p.y, p.m - 1, 1)));
  return `${p.d} ${month} ${p.y}`;
}

/** `−9.8 LUFS`, with a true minus; `not measured` when the station has no figure. */
export function lufsWords(lufs: number | null | undefined): string {
  if (lufs === null || lufs === undefined || !Number.isFinite(lufs)) return 'not measured';
  const v = Math.abs(lufs).toFixed(1);
  return `${lufs < 0 && v !== '0.0' ? MINUS : ''}${v} LUFS`;
}

/** What the station does to meet its level: `played 6.2 dB quieter`. */
export function gainWords(gainDb: number): string {
  const v = Math.abs(gainDb).toFixed(1);
  if (v === '0.0') return 'at the station’s level';
  return `played ${v} dB ${gainDb < 0 ? 'quieter' : 'louder'}`;
}

/** The same for the track's page: `the station plays it 6.2 dB quieter to meet its −16 LUFS`. */
export function gainSentence(gainDb: number, libraryLufs: number | null): string {
  const g = gainWords(gainDb);
  const to = libraryLufs === null ? 'its level' : `its ${lufsWords(libraryLufs)}`;
  return g === 'at the station’s level' ? `already at ${to.replace(/^its /, 'the station’s ')}` : `the station plays it ${g.replace(/^played /, '')} to meet ${to}`;
}

/** `3 times in the next 24 hours`, or `not planned`. */
export function plannedWords(uses: number | undefined): string {
  if (!uses) return 'not planned';
  return `${uses === 1 ? 'once' : uses === 2 ? 'twice' : `${en(uses)} times`} in the next 24 hours`;
}

const tracksWord = (n: number): string => `${en(n)} ${n === 1 ? 'track' : 'tracks'}`;
export { tracksWord };

// ---- the list ----

/** The rows the list reads at a time; then Show more. */
export const PAGE = 200;

export interface ListCounts {
  matching: number;
  all: number;
  all_ms: number;
  switched_off: number;
  shown: number;
  filtered: boolean;
}

/** The line beside the list's title: `1,204 tracks · 73 h 40 min · 6 switched off`; filtered,
 *  `38 of 1,204 tracks`; more than a page, `1,204 tracks, the first 200 shown`. */
export function countLine(c: ListCounts): string {
  if (c.all === 0) return 'None yet';
  if (c.filtered) return `${en(c.matching)} of ${tracksWord(c.all)}${c.shown < c.matching ? `, the first ${en(c.shown)} shown` : ''}`;
  const head = c.shown < c.all ? `${tracksWord(c.all)}, the first ${en(c.shown)} shown` : tracksWord(c.all);
  return [head, sumWords(c.all_ms), c.switched_off ? `${en(c.switched_off)} switched off` : null].filter(Boolean).join(' · ');
}

/** The station's sorts, each one way only: the header's `aria-sort`. */
export const SORT_DIRECTION: Record<TrackSort, 'ascending' | 'descending'> = { title: 'ascending', artist: 'ascending', category: 'ascending', length: 'ascending', loudness: 'ascending', added: 'descending' };
/** What each sort does, for the header's tooltip. */
export const SORT_WORD: Record<TrackSort, string> = { title: 'A to Z', artist: 'A to Z', category: 'A to Z', length: 'short to long', loudness: 'quiet to loud', added: 'newest first' };

/** A row's listen button, by name: the name changes with the state, and there is no pressed
 *  state beside it (both together would say it twice). */
export const listenName = (t: Pick<Track, 'title' | 'artist'>, sounding: boolean): string => (sounding ? `Pause ${t.title}` : `Listen to ${t.title} by ${t.artist}`);

/** The slider's spoken value: `1 minute 12 seconds of 4 minutes 12 seconds`. */
export const positionWords = (atMs: number, ofMs: number): string => `${atMs < 500 ? 'The start' : spokenLength(atMs)} of ${spokenLength(ofMs)}`;

/** Time gone and time left: `1:12 · −3:00`; at rest, `0:00 · 4:12`. */
export function timeWords(atMs: number, ofMs: number, sounding: boolean): string {
  const short = (ms: number) => {
    const s = Math.max(0, Math.round(ms / 1000));
    return s >= 3600 ? `${Math.floor(s / 3600)}:${pad(Math.floor((s % 3600) / 60))}:${pad(s % 60)}` : `${Math.floor(s / 60)}:${pad(s % 60)}`;
  };
  return sounding || atMs > 0 ? `${short(atMs)} · ${MINUS}${short(ofMs - atMs)}` : `0:00 · ${short(ofMs)}`;
}

// ---- a track's words ----

export const WORDS_MAX = 300;
export const CATEGORY_MAX = 32;
export const CATEGORY_HINT = `Small letters, digits, - and _. At most ${CATEGORY_MAX}.`;
export const ISRC_HINT = 'Twelve letters and digits, such as ZZ-KET-26-00014. Used in the music reports.';

/** A category's name as the station takes it; null when it cannot be one. */
export function categoryName(typed: string): string | null {
  const t = typed.trim();
  return /^[a-z0-9_-]{1,32}$/.test(t) ? t : null;
}

export interface TrackWords {
  title: string;
  artist: string;
  album: string;
  label: string;
  isrc: string;
  category: string;
}

export const wordsOf = (t: Track): TrackWords => ({ title: t.title, artist: t.artist, album: t.album, label: t.label, isrc: t.isrc ?? '', category: t.category });

/** What differs from the track as the station holds it: the patch a Save sends. */
export function wordsPatch(t: Track, w: TrackWords): Partial<{ title: string; artist: string; album: string; label: string; isrc: string | null; category: string }> {
  const p: ReturnType<typeof wordsPatch> = {};
  if (w.title.trim() !== t.title) p.title = w.title.trim();
  if (w.artist.trim() !== t.artist) p.artist = w.artist.trim();
  if (w.album.trim() !== t.album) p.album = w.album.trim();
  if (w.label.trim() !== t.label) p.label = w.label.trim();
  if (w.isrc.trim() !== (t.isrc ?? '')) p.isrc = w.isrc.trim() || null;
  if (w.category.trim() !== t.category) p.category = w.category.trim();
  return p;
}

/** Why the words cannot be saved yet, by field; empty when they can. */
export function wordsProblems(w: TrackWords): Partial<Record<keyof TrackWords, string>> {
  const out: Partial<Record<keyof TrackWords, string>> = {};
  if (!w.title.trim()) out.title = 'A track needs a title.';
  else if (w.title.trim().length > WORDS_MAX) out.title = `At most ${WORDS_MAX} characters.`;
  if (!w.artist.trim()) out.artist = 'A track needs an artist.';
  else if (w.artist.trim().length > WORDS_MAX) out.artist = `At most ${WORDS_MAX} characters.`;
  if (categoryName(w.category) === null) out.category = CATEGORY_HINT;
  return out;
}

/** The delete dialog's sentences (the design's section 3.3). */
export function deleteWords(t: Track): { title: string; lines: string[]; offer: boolean } {
  const n = t.planned_uses ?? 0;
  const planned = n ? `It is planned ${plannedWords(n).replace(' in the next', ' in the next')}; the station picks other tracks for those places.` : 'It is not in the planned log.';
  return {
    title: `Delete ${t.title} by ${t.artist}?`,
    lines: [`The station deletes the track and its sound. ${planned}`, 'What has already been played stays in the per-play log.', ...(t.enabled ? ['To keep it and stop it playing, switch it off instead.'] : [])],
    offer: t.enabled,
  };
}

// ---- the whole tab refused, in words (the design's section 4) ----

export interface UnreadyWords {
  kind: 'signed-out' | 'not-allowed' | 'older' | 'not-set-up' | 'problem';
  title: string;
  body: string;
  /** The station's own sentence, shown as given. */
  said: string;
  retry: boolean;
}

/** `this station runs 1.4.0`, or what is known when it has not said. */
export const runsWords = (version: string | null | undefined): string => (version ? `this station runs ${version}` : 'this station runs an older version');

export function unreadyOf(e: unknown, stationVersion: string | null = null): UnreadyWords {
  const status = e instanceof FieldError ? e.status : 0;
  const said = e instanceof FieldError && !/^\d{3}\b/.test(e.message) ? e.message : '';
  if (status === 401) return { kind: 'signed-out', title: 'Sign in to see the library', body: 'Your sign-in has ended, or this window has none. Sign in again and the library comes back.', said: '', retry: true };
  if (status === 403) return { kind: 'not-allowed', title: NO_TAB.title, body: 'A screener’s account has no Library tab. Ask the station’s admin.', said, retry: false };
  if (status === 404 || status === 405) return { kind: 'older', title: 'This station has no Library tab yet', body: `The Library came with WeaveSignal 1.5, and ${runsWords(stationVersion)}. Update the station and this screen fills in.`, said: '', retry: true };
  if (status === 503) return { kind: 'not-set-up', title: 'The library is not set up at this station', body: 'The line below is the station’s own; whoever runs the server can put it right.', said, retry: true };
  return { kind: 'problem', title: 'The library could not be read', body: e instanceof TypeError || status === 0 ? 'The station did not answer. Check the connection and try again.' : 'The station refused. Its own words are below.', said, retry: true };
}

/** A refusal of one act, as a sentence for its place. The station's sentence is shown as given. */
export function actProblem(e: unknown): string {
  if (e instanceof FieldError) {
    if (e.status === 404) return 'That track is no longer there. It may have been deleted from another window.';
    if (e.status === 401) return 'Your sign-in has ended. Sign in again.';
    return /^\d{3}\b/.test(e.message) ? 'The station refused, and did not say why.' : e.message;
  }
  return e instanceof TypeError || !(e instanceof Error) || !e.message ? 'The station did not answer. Try again.' : e.message;
}

// ---- library.space, the footer ----

export type SpaceState = 'room' | 'low' | 'none' | 'unknown';

export function spaceState(s: Space | null): SpaceState {
  if (!s || !(s.disk_bytes > 0)) return 'unknown';
  if (s.free_bytes < s.min_free_bytes) return 'none';
  return s.free_bytes < s.warn_free_bytes ? 'low' : 'room';
}

export interface SpaceWords {
  state: SpaceState;
  /** `1,204 tracks, 31.4 GB`, after the bold `Library:`. */
  library: string;
  /** The bold figure: `46.2 GB free`. Empty when the station did not say. */
  free: string;
  /** The rest of the sentence. */
  rest: string;
  chip: 'SPACE LOW' | 'NO ROOM' | null;
  /** The bar's parts, in hundredths of the whole: the library, everything else. */
  bar: { library: number; other: number } | null;
}

export function spaceWords(s: Space | null, tracks: number | null): SpaceWords {
  const state = spaceState(s);
  const n = s?.tracks ?? tracks;
  const library = n === null ? '' : n === 0 ? 'no tracks yet' : s && state !== 'unknown' ? `${tracksWord(n)}, ${sizeWords(s.used_bytes)}` : tracksWord(n);
  if (!s || state === 'unknown') return { state, library, free: '', rest: 'The station did not say how much space is free.', chip: null, bar: null };
  const free = `${sizeWords(s.free_bytes)} free`;
  const of = `of ${sizeWords(s.disk_bytes)}`;
  const reserve = sizeWords(s.min_free_bytes);
  const pct = (b: number) => Math.max(0, Math.min(100, (b / s.disk_bytes) * 100));
  const bar = { library: pct(s.used_bytes), other: pct(s.other_bytes) };
  if (state === 'none') return { state, library, free, rest: `${of}. The station takes no more sound until more than ${reserve} is free.`, chip: 'NO ROOM', bar };
  if (state === 'low') return { state, library, free, rest: `${of}. The station refuses uploads below ${reserve}.`, chip: 'SPACE LOW', bar };
  return { state, library, free, rest: `${of} where the station keeps its sound`, chip: null, bar };
}

/** Add tracks… while the station has too little space: the note in `library.upload`. */
export function noRoomNote(s: Space): { lead: string; body: string; then: string } {
  return {
    lead: 'The station has too little space to take more sound.',
    body: `${sizeWords(s.free_bytes)} is free, and the station keeps ${sizeWords(s.min_free_bytes)} spare so that recordings and its database never run out.`,
    then: 'Delete tracks you no longer play, or ask whoever runs the server for more room.',
  };
}

/** What a file for the library may be, in the station's figures. */
export function takesWords(s: Space | null): string {
  const kinds = 'WAV, FLAC, MP3, Ogg Vorbis, Ogg Opus or M4A';
  return s ? `${kinds}; up to ${limitWords(s.max_seconds)} and ${sizeWords(s.max_upload_bytes)} each.` : `${kinds}.`;
}

// ---- library.upload: a file's row (the design's section 5.1) ----

export type RowState = 'waiting' | 'sending' | 'checking' | 'added' | 'details' | 'refused' | 'stopped' | 'lost';

/** Each state's chip: a borrowed shape, a glyph and a word; never a colour alone. */
export const ROW_CHIP: Record<RowState, { cls: string; glyph: string; word: string }> = {
  waiting: { cls: 'hollow hollow-standby', glyph: 'g-standby', word: 'WAITING' },
  sending: { cls: 'hollow hollow-accent', glyph: 'g-up', word: 'SENDING' },
  checking: { cls: 'hollow hollow-accent', glyph: 'g-loop', word: 'CHECKING' },
  added: { cls: 'hollow hollow-good', glyph: 'g-good', word: 'ADDED' },
  details: { cls: 'hollow hollow-accent', glyph: 'g-edit', word: 'NEEDS DETAILS' },
  refused: { cls: 'hollow hollow-warning', glyph: 'g-fault', word: 'REFUSED' },
  stopped: { cls: 'hollow hollow-standby', glyph: 'g-standby', word: 'STOPPED' },
  lost: { cls: 'hollow hollow-warning', glyph: 'g-fault', word: 'LINK LOST' },
};

export const ROW_LINE = {
  waiting: 'Waits its turn. Title and artist come from the file’s tags.',
  naming: 'Left empty, the station uses the file’s tags.',
  checking: 'The station is reading it, measuring its loudness and making its own copy. A long file takes minutes.',
  stopped: 'Stopped. Nothing of it was kept.',
  again: 'Sending again, with its title and artist.',
  restart: 'The link dropped. It starts again from its beginning when the link is back.',
  restarted: 'Sending again from its beginning, after the link dropped.',
} as const;

/** Still to go: waiting, or on its way. */
export const going = (s: RowState): boolean => s === 'waiting' || s === 'sending' || s === 'checking';

/** `about 4 minutes left`, `about 20 seconds left`; empty when it cannot be said yet. */
export function leftWords(seconds: number | null): string {
  if (seconds === null || !Number.isFinite(seconds) || seconds < 0) return '';
  if (seconds < 55) return `about ${Math.max(10, Math.round(seconds / 10) * 10)} seconds left`;
  const m = Math.round(seconds / 60);
  if (m < 60) return `about ${m === 1 ? 'a minute' : `${m} minutes`} left`;
  return `about ${Math.floor(m / 60)} h ${m % 60} min left`;
}

/** A sending row's line: `212 of 648 MB · about 4 minutes left`. */
export function sendingLine(sent: number, total: number, secondsLeft: number | null): string {
  return [ofWords(sent, total), leftWords(secondsLeft)].filter(Boolean).join(' · ');
}

/** How long the rest takes at the rate so far; null in the first two seconds, or before
 *  anything has gone. */
export function secondsLeft(sent: number, total: number, elapsedMs: number): number | null {
  if (sent <= 0 || elapsedMs < 2000 || total <= sent) return null;
  return ((total - sent) / sent) * (elapsedMs / 1000);
}

export type RefusalKind = 'too-big' | 'too-long' | 'not-audio' | 'no-room' | 'needs-details' | 'broken' | 'other';

/** A refusal's kind from the station's answer; `other` for one it did not name. */
export function refusalKind(e: unknown): RefusalKind {
  const k = e instanceof FieldError ? e.data.kind : null;
  return k === 'too-big' || k === 'too-long' || k === 'not-audio' || k === 'no-room' || k === 'needs-details' || k === 'broken' ? k : 'other';
}

/** A refused file's line, with the station's figures. `what` is `tracks` here and `episodes`
 *  for a published file. */
export function refusedLine(kind: RefusalKind, o: { size: number; space: Space | null; said?: string; maxBytes?: number | null; maxSeconds?: number | null; what?: 'tracks' | 'episodes' }): string {
  const what = o.what ?? 'tracks';
  const maxBytes = o.maxBytes ?? o.space?.max_upload_bytes ?? null;
  const maxSeconds = o.maxSeconds ?? o.space?.max_seconds ?? null;
  switch (kind) {
    case 'too-long':
      return maxSeconds === null ? 'Too long for this station.' : `Too long. This station takes ${what} up to ${limitWords(maxSeconds)}.`;
    case 'too-big':
      return maxBytes === null ? `Too big: ${sizeWords(o.size)}.` : `Too big: ${sizeWords(o.size)}. This station takes ${what === 'tracks' ? 'files' : 'episodes'} up to ${sizeWords(maxBytes)}.`;
    case 'not-audio':
      return 'The station could not read this as sound. It reads WAV, FLAC, MP3, Ogg Vorbis, Ogg Opus and AAC in an M4A file.';
    case 'no-room':
      return o.space ? `Too little space: ${sizeWords(o.space.free_bytes)} is free and the station keeps ${sizeWords(o.space.min_free_bytes)} spare.` : 'Too little space at the station.';
    default:
      return o.said ? `The station refused it: “${o.said.replace(/[.\s]+$/, '')}”.` : 'The station refused it, and did not say why.';
  }
}

/** What the studio can tell before anything is sent: a file larger than the station takes, or
 *  larger than the room it has. Null: send it. */
export function refusedBefore(size: number, space: Space | null): RefusalKind | null {
  if (!space) return null;
  if (size > space.max_upload_bytes) return 'too-big';
  if (spaceState(space) !== 'unknown' && size > space.free_bytes - space.min_free_bytes) return 'no-room';
  return null;
}

/** The tags the station read, from a `needs-details` answer. */
export function tagsOf(e: unknown): { title: string; artist: string } {
  const t = e instanceof FieldError && e.data.tags && typeof e.data.tags === 'object' ? (e.data.tags as Record<string, unknown>) : {};
  const s = (v: unknown) => (typeof v === 'string' ? v.trim() : '');
  return { title: s(t.title), artist: s(t.artist) };
}

/** What a file lacks, as the row says it. */
export function lacksLine(tags: { title: string; artist: string }): string {
  if (!tags.title && !tags.artist) return 'No title or artist in the file’s tags.';
  return tags.title ? 'No artist in the file’s tags.' : 'No title in the file’s tags.';
}

/** A title from a file's name, to be checked: `harbour_road-take-2.flac` reads `harbour road take 2`. */
export function titleFromName(name: string): string {
  return name
    .replace(/\.[A-Za-z0-9]{2,5}$/, '')
    .replace(/[_]+|(?<=\S)-(?=\S)/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

/** `The link to the station dropped after 212 MB. Nothing of it was kept.` */
export const lostLine = (sent: number): string => `The link to the station dropped${sent > 0 ? ` after ${sizeWords(sent)}` : ''}. Nothing of it was kept.`;

/** An added track's line: `4:12 · −9.8 LUFS, played 6.2 dB quieter`. */
export const addedLine = (t: Track): string => `${lengthWords(t.duration_ms)} · ${lufsWords(t.loudness_lufs)}, ${gainWords(t.gain_db)}`;

export interface Tally {
  total: number;
  added: number;
  details: number;
  refused: number;
  stopped: number;
  lost: number;
  going: number;
}

export function tally(states: readonly RowState[]): Tally {
  const n = (s: RowState) => states.filter((x) => x === s).length;
  return { total: states.length, added: n('added'), details: n('details'), refused: n('refused'), stopped: n('stopped'), lost: n('lost'), going: states.filter(going).length };
}

/** The head's status line: `3 of 12 added · 1 needs details · 1 refused`, then how long is
 *  left, or that the queue waits for the link. The first part is drawn bold. */
export function tallyWords(t: Tally, o: { waitingForLink: boolean; left: string }): { lead: string; rest: string } {
  const rest = [
    t.details ? `${t.details} ${t.details === 1 ? 'needs' : 'need'} details` : null,
    t.refused ? `${t.refused} refused` : null,
    t.stopped ? `${t.stopped} stopped` : null,
    t.lost ? `${t.lost} lost the link` : null,
    t.going ? (o.waitingForLink ? 'waiting for the link to the station' : o.left || null) : null,
  ].filter((x): x is string => !!x);
  return { lead: `${t.added} of ${t.total} added`, rest: rest.join(' · ') };
}

/** Stop all…: the question. */
export const stopAllWords = (t: Tally): string => `Stop the ${t.going === 1 ? 'file' : `${t.going} files`} still to go?${t.added ? ` The ${t.added} already added ${t.added === 1 ? 'stays' : 'stay'} in the library.` : ''}`;

/** The frame's count on a tab, for a screen reader: `, 9 files still going to the station`. */
export const goingWords = (n: number): string => `${n} ${n === 1 ? 'file' : 'files'} still going to the station`;

/** Leaving while files go: the line the question carries. */
export const leaveWords = (goingNow: number, added: number): string =>
  `${goingNow === 1 ? 'A file is' : `${goingNow} files are`} still going to the station. Leaving stops ${goingNow === 1 ? 'it' : 'them'}${added ? `; the ${added} already added ${added === 1 ? 'stays' : 'stay'}` : ''}.`;

/** After a batch: `12 tracks added to music.`, and whether that category plays. */
export function batchNote(added: readonly string[], between: BetweenShows | null): { text: string; unplayed: string | null } | null {
  if (!added.length) return null;
  const cats = [...new Set(added)];
  if (cats.length > 1) return { text: `${tracksWord(added.length)} added.`, unplayed: null };
  const cat = cats[0];
  const c = between?.categories.find((x) => x.name === cat);
  const unplayed = between && (!c || c.clocks.length === 0) ? cat : null;
  return { text: `${tracksWord(added.length)} added to ${cat}.${unplayed ? ' That category is not played between shows yet.' : ''}`, unplayed };
}

// ---- library.play-between (the design's section 6) ----

/** A category's row: `1,112 tracks · 68 h 40 min`, and its notes. */
export function categoryWords(c: Category): { line: string; notes: string[]; dead: boolean; spoken: string } {
  const off = c.tracks - c.tracks_on;
  const dead = c.tracks_on === 0;
  return {
    line: `${tracksWord(c.tracks)} · ${sumWords(c.duration_ms_on)}`,
    notes: off > 0 ? [dead && c.tracks > 1 ? `all ${en(off)} switched off` : `${en(off)} switched off`] : [],
    dead,
    spoken: `${c.name}, ${tracksWord(c.tracks)}, ${spokenLength(c.duration_ms_on)}`,
  };
}

/** Whether automation plays a category: a clock takes it. */
export const played = (c: Category): boolean => c.clocks.length > 0;

/** The clocks were made another way (through the API): Play between shows asks before it
 *  replaces the default. */
export function apiClockWords(b: BetweenShows): { lead: string; body: string; ask: string } {
  const name = b.default_clock_name || 'The default clock';
  const count = b.clock_count > 1 ? `${name} is the default clock, one of ${en(b.clock_count)}.` : `${name} is the default clock.`;
  return {
    lead: 'This station’s clocks were set up through the API.',
    body: `${count} Play between shows would put one simple clock in its place; ${b.clock_count > 1 ? 'the other clocks, and the hours of the week that name them, stay as they are' : 'the hours of the week that name another clock stay as they are'}.`,
    ask: `Replace ${b.default_clock_name || 'the default clock'} as the default clock?`,
  };
}

export const PLAY_BETWEEN = {
  title: 'Play between shows',
  lead: 'When no show is on air, automation plays tracks from the categories ticked here.',
  nothing: 'Nothing ticked means listeners hear the station’s fallback files, or the loop WeaveSignal ships.',
  nothingSaved: 'Nothing is ticked: between shows, listeners hear the fallback files.',
  saving: 'Saving replans the hours ahead. What is playing now plays out.',
  saved: 'Saved. The station has replanned the hours ahead.',
  noTracks: 'Add tracks first. Each track’s category then appears here.',
  admin: 'An admin chooses what plays between shows.',
  unread: 'What plays between shows could not be read.',
} as const;

// ---- calendar.episode-publish (the design's section 9) ----

/** A published file's kind, as a word: `MP3`, `M4A`. */
export function fileKind(mime: string | null | undefined, file = ''): string {
  if (mime === 'audio/mpeg' || /\.mp3$/i.test(file)) return 'MP3';
  if (/mp4|m4a|aac/.test(mime ?? '') || /\.m4a$/i.test(file)) return 'M4A';
  if (/ogg|opus/.test(mime ?? '') || /\.opus$/i.test(file)) return 'Opus';
  return 'Sound';
}

/** `MP3 · 1 h 58 min · 108 MB · with an Opus copy`. */
export function fileFact(v: PodcastView): string {
  const f = v.enclosure;
  if (!f) return '';
  return [fileKind(f.mime, f.file), lengthWords(f.duration_ms), sizeWords(f.length), v.opus ? 'with an Opus copy' : null].filter(Boolean).join(' · ');
}

/** How long a caller's call is kept: `2 years`, `90 days`. */
export function keptWords(days: number): string {
  if (days >= 365 && days % 365 === 0) return days === 365 ? 'a year' : `${days / 365} years`;
  return `${en(days)} ${days === 1 ? 'day' : 'days'}`;
}

/** Days until it comes down, 30 or fewer: the chip then says the date. */
export const SOON_DAYS = 30;
export function comesDownSoon(v: PodcastView, now: number): boolean {
  return v.state === 'published' && !!v.caller_heard && typeof v.comes_down_ms === 'number' && v.comes_down_ms - now <= SOON_DAYS * 86_400_000;
}

/** `COMES DOWN 5 DEC`. */
export function comesDownChip(ms: number, zone: string): string {
  const p = parts(ms, zone);
  return `COMES DOWN ${p.d} ${MONTHS[p.m - 1].toUpperCase()}`;
}

/** What the dialog says of callers, by what the station says of the episode. */
export type CallerRule =
  /** The station saw callers and keeps nothing after the show: this cannot be published. */
  | { kind: 'refused'; seen: number }
  /** The station saw callers: not asked; it counts as having a caller. */
  | { kind: 'seen'; seen: number }
  /** Asked. `nothingKept`: answering Yes cannot be published. */
  | { kind: 'ask'; nothingKept: boolean };

export function callerRule(v: PodcastView): CallerRule {
  if (v.callers_seen > 0) return v.caller_days === 0 ? { kind: 'refused', seen: v.callers_seen } : { kind: 'seen', seen: v.callers_seen };
  return { kind: 'ask', nothingKept: v.caller_days === 0 };
}

/** `2 callers were on air in this episode`. */
export const seenWords = (n: number): string => `${n === 1 ? 'A caller was' : `${en(n)} callers were`} on air in this episode`;

/** What is kept and when it comes down, for a file with a caller. Null where nothing is kept. */
export function keptSentence(v: PodcastView, zone: string): string | null {
  if (v.caller_days === 0) return null;
  if (v.caller_days === null || v.caller_days === undefined || typeof v.comes_down_ms !== 'number') return 'Callers at this station agreed to their call being kept with no end date, so the station does not take this episode down.';
  return `Callers agreed to their call being kept for ${keptWords(v.caller_days)}. The station will take this episode down and delete its file on ${dateWords(v.comes_down_ms, zone, true)}.`;
}

export const NOT_KEPT = { lead: 'This cannot be published.', body: 'Callers at this station are told their call is kept only until the show ends, so an episode with a caller may not become a podcast.' } as const;

/** The file hint, in the station's figures: one size when an MP3 and an M4A may be as large as
 *  each other, two when they differ. */
export function publishHint(l: PodcastLimits): string {
  const len = limitWords(l.max_seconds);
  const sizes = l.max_mp3_bytes === l.max_m4a_bytes ? `up to ${len} and ${sizeWords(l.max_mp3_bytes)}` : `up to ${len}; an MP3 up to ${sizeWords(l.max_mp3_bytes)}, an M4A up to ${sizeWords(l.max_m4a_bytes)}`;
  return `An MP3 or an M4A, ${sizes}. The station publishes it as it is: it does not cut it, convert it or change its loudness. It writes in the title, the card and the tags.`;
}

export const opusHint = (l: PodcastLimits): string => `Apps that play Opus get this smaller file. It must be the same episode. An Ogg Opus file (.opus), up to ${sizeWords(l.max_opus_bytes)}.`;

const ending = (name: string): string => (/\.([A-Za-z0-9]{1,5})$/.exec(name)?.[1] ?? '').toLowerCase();

/** Why a chosen file cannot be the episode, said in the dialog before anything is sent; null
 *  when it can be sent. */
export function episodeFileProblem(name: string, size: number, l: PodcastLimits): string | null {
  const e = ending(name);
  if (e !== 'mp3' && e !== 'm4a') return `This is ${e ? `${/^[aeio]/.test(e) ? 'an' : 'a'} ${e.toUpperCase()} file` : 'not an MP3 or an M4A'}. A podcast episode is an MP3 or an M4A, and the station does not convert. Export one from your editor and choose it.`;
  const max = e === 'mp3' ? l.max_mp3_bytes : l.max_m4a_bytes;
  if (size > max) return `Too big: ${sizeWords(size)}. This station takes ${l.max_mp3_bytes === l.max_m4a_bytes ? '' : `${e.toUpperCase()} `}episodes up to ${sizeWords(max)}.`;
  return null;
}

/** The same for the Opus copy. */
export function opusFileProblem(name: string, size: number, l: PodcastLimits): string | null {
  if (ending(name) !== 'opus') return 'The Opus copy is an Ogg Opus file, with a name that ends in .opus.';
  if (size > l.max_opus_bytes) return `Too big: ${sizeWords(size)}. This station takes an Opus copy up to ${sizeWords(l.max_opus_bytes)}.`;
  return null;
}

/** A refused episode file's reason, for `The file did not arrive:`. */
export function episodeRefusal(e: unknown, size: number, name: string, l: PodcastLimits | null): string {
  const kind = refusalKind(e);
  const said = e instanceof FieldError && !/^\d{3}$/.test(e.message) ? e.message : '';
  if (kind === 'too-long' && l) return `too long; this station takes episodes up to ${limitWords(l.max_seconds)}.`;
  if (kind === 'too-big' && l) return `too big, ${sizeWords(size)}; this station takes ${ending(name) === 'm4a' ? 'M4A ' : ''}episodes up to ${sizeWords(ending(name) === 'm4a' ? l.max_m4a_bytes : l.max_mp3_bytes)}.`;
  if (kind === 'no-room') return 'the station has too little space.';
  if (kind === 'not-audio') return 'the station could not read it as sound.';
  return said ? `the station said “${said.replace(/[.\s]+$/, '')}”.` : 'the station refused it, and did not say why.';
}

export const PUBLISH = {
  title: 'Podcast',
  notAired: 'A podcast episode can be published once this episode has aired.',
  notPublished: 'Upload the finished episode as an MP3 or an M4A, and it joins the show’s podcast feed and its page.',
  publish: 'Publish as a podcast episode…',
  checking: 'The station is checking the file and writing in the title, the card and the tags.',
  notYet: 'Not public yet.',
  heldLead: 'Held back: this show is kept for people with a key.',
  heldNothing: 'Nothing of a keyed show goes in a podcast feed or is served as a file.',
  heldOpen: 'To publish it, open the show to everyone first:',
  whoCan: 'Publishing is for this show’s presenter, a producer or an admin.',
  offline: 'Publishing waits for the link.',
  unpublished: 'Unpublished. The file is deleted from the station.',
  only: 'Plays on this computer only.',
  music: 'A podcast can need its own permission for the music in it. A licence to broadcast does not always cover downloads.',
  commercialLead: 'This show is marked as playing commercial music.',
  commercial: 'Check that the station’s licences cover a podcast before you publish. A licence to broadcast often does not cover downloads. This is a reminder; it blocks nothing.',
  callerHint: 'Callers agree to their call being kept for a set time, so an episode with a caller comes down when that time ends.',
  last: 'Once it is public, copies that people have downloaded cannot be called back.',
  chooseFirst: 'Choose the file first.',
  sayCaller: 'Say whether a caller is heard.',
} as const;

/** `Publishing from here came with WeaveSignal 1.5. This station runs 1.4.0.` */
export const olderPublish = (version: string | null | undefined): string => {
  const runs = runsWords(version);
  return `Publishing from here came with WeaveSignal 1.5. ${runs[0].toUpperCase()}${runs.slice(1)}.`;
};

/** Waiting behind other files: `Waits for 2 files ahead of it.` */
export const aheadWords = (ahead: number): string => (ahead <= 0 ? 'Next to go.' : `Waits for ${ahead === 1 ? 'a file' : `${ahead} files`} ahead of it.`);

/** The taken-down line. */
export function takenDownWords(v: PodcastView, zone: string): string {
  const when = typeof v.taken_down_ms === 'number' ? ` on ${dateWords(v.taken_down_ms, zone)}` : '';
  const why = v.taken_down_reason ? `: ${v.taken_down_reason}` : '';
  return `Taken down${when} and its file deleted${why}. A version with no caller in it can be published.`;
}

/** The dialog's sub-line: `Saturday Night Kettle · series 3, episode 14 · The Forth’s lost ferries · aired Sat 5 Dec 2026`. */
export function episodeLine(o: { show: string; series: number; episode: number; title: string; aired: string }): string {
  return [o.show, `series ${o.series}, episode ${o.episode}`, o.title || null, o.aired ? `aired ${o.aired}` : null].filter(Boolean).join(' · ');
}
