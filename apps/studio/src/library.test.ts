// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// The Library tab and publishing a podcast episode in the studio app (1.5): the routes and
// field names against the station's own description, the stand-in station against the same,
// who may do what, the keymap's keys and where they act, how sizes, lengths and dates are
// written, that every limit printed is the station's and none is the studio's own, the words of
// each state of a file being added, the footer, Play between shows, the Podcast panel and its
// dialog, and the screens as they are drawn.
import { render } from 'svelte/server';
import { afterEach, describe, expect, it } from 'vitest';
import openapi from '../../../docs/openapi/weavesignal-v1.json';
import { KeyEngine, TABS } from '../../../packages/ui/keymap.ts';
import { LIBRARY, PANELS } from '../../../packages/ui/panels.ts';
import { account } from './lib/account.svelte.ts';
import { FieldError, type Me } from './lib/api.ts';
import * as lib from './lib/library.ts';
import { audioSrc } from './lib/hear.svelte.ts';
import { ls } from './lib/library.svelte.ts';
import { ROUTES, publishPath, trackQuery, uploadPath, type BetweenShows, type PodcastView, type Space, type Track } from './lib/libraryApi.ts';
import { changesAir } from './lib/prepare.ts';
import { resetStores } from './lib/reset.ts';
import type { WeekEpisode } from './lib/schedule.ts';
import { studio } from './lib/studio.svelte.ts';
import { uploads } from './lib/uploads.svelte.ts';
import Library from './library/Library.svelte';
import PublishDialog from './schedule/PublishDialog.svelte';
import PublishPanel from './schedule/PublishPanel.svelte';

const fsModule = 'node:fs';
const { readFileSync } = (await import(/* @vite-ignore */ fsModule)) as { readFileSync(path: URL, encoding: 'utf8'): string };
const read = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');

const ZONE = 'Europe/London';
const MB = 1024 * 1024;
const GB = 1024 * MB;
const DAY = 86_400_000;
const staff = (role: 'admin' | 'producer' | 'presenter' | 'screener'): Me => ({ kind: 'staff', role, account: { id: 'a', username: 'u', name: 'N', role, disabled_ms: null, created_ms: 1 } }) as Me;
const KEY: Me = { kind: 'station' } as Me;

const path = new URL('../../../tests/library/station.mjs', import.meta.url).href;
const { LibraryStation, fake } = (await import(/* @vite-ignore */ path)) as { LibraryStation: new (o?: object) => any; fake: (o: object) => { subarray(a: number, b: number): unknown; length: number } };
const head = (o: object) => {
  const f = fake(o);
  return { head: f.subarray(0, 512), length: f.length };
};

const SPACE: Space = { used_bytes: Math.round(31.4 * GB), tracks: 1204, free_bytes: Math.round(46.2 * GB), disk_bytes: 80 * GB, min_free_bytes: 2 * GB, warn_free_bytes: 8 * GB, other_bytes: Math.round(2.4 * GB), max_upload_bytes: 700 * MB, max_seconds: 10_800 };
/** A station that states limits nobody would guess. */
const ODD: Space = { ...SPACE, max_upload_bytes: 450 * MB, max_seconds: 90 * 60, min_free_bytes: 3 * GB, warn_free_bytes: 12 * GB };
const HARBOUR: Track = { id: 't1', title: 'Harbour Road', artist: 'Firth Lights', album: 'Low Water', label: 'Firth Records', isrc: 'ZZ-KET-26-00014', category: 'music', file: 't1.flac', duration_ms: 252_000, gain_db: -6.2, loudness_lufs: -9.8, true_peak_dbtp: -1, enabled: true, added_ms: Date.UTC(2026, 11, 2, 10), added_by: 'Shona Campbell', planned_uses: 3 };
const LIMITS = { max_seconds: 10_800, max_mp3_bytes: 700 * MB, max_m4a_bytes: 200 * MB, max_opus_bytes: 200 * MB };
const VIEW: PodcastView = { state: 'not-published', enclosure: null, opus: null, published_by: null, published_ms: null, caller_heard: null, callers_seen: 0, caller_days: 730, comes_down_ms: Date.UTC(2028, 11, 5, 20), taken_down_ms: null, taken_down_reason: null, keyed: false, commercial_music: false, may_change: true, refusal: null, limits: LIMITS };
const PUBLISHED: PodcastView = { ...VIEW, state: 'published', enclosure: { file: 'snk-s3-e14-0a1b.mp3', mime: 'audio/mpeg', length: 108 * MB, duration_ms: 7_080_000 }, opus: { file: 'snk-s3-e14-0a1b.opus', mime: 'audio/ogg', length: 61 * MB, duration_ms: 7_080_000 }, published_by: 'Shona Campbell', published_ms: Date.UTC(2026, 11, 6, 13), caller_heard: false, comes_down_ms: null };

afterEach(() => resetStores());

describe('the station’s own description', () => {
  interface Schema {
    properties?: Record<string, unknown>;
    required?: string[];
    allOf?: ({ $ref?: string } & Schema)[];
  }
  const spec = openapi as unknown as { components: { schemas: Record<string, Schema> }; paths: Record<string, Record<string, unknown>> };
  /** A schema's fields, through `allOf`. */
  function fields(name: string): { all: string[]; required: string[] } {
    const s = spec.components.schemas[name];
    expect(s, name).toBeTruthy();
    const parts = [s, ...(s.allOf ?? []).map((p) => (p.$ref ? fields(p.$ref.replace('#/components/schemas/', '')) : p))];
    return {
      all: parts.flatMap((p) => ('all' in p ? (p as { all: string[] }).all : Object.keys((p as Schema).properties ?? {}))),
      required: parts.flatMap((p) => p.required ?? []),
    };
  }
  function matches(value: object, name: string) {
    const f = fields(name);
    const got = Object.keys(value);
    expect(f.required.filter((x) => !got.includes(x)), `${name}: missing`).toEqual([]);
    expect(got.filter((x) => !f.all.includes(x)), `${name}: not the station’s`).toEqual([]);
  }
  const has = (p: string, ...methods: string[]) => {
    expect(spec.paths[p], p).toBeTruthy();
    for (const m of methods) expect(spec.paths[p][m], `${m} ${p}`).toBeTruthy();
  };

  it('has every route the Library tab and the Podcast panel call, with its method', () => {
    has(ROUTES.tracks, 'get', 'put');
    has(ROUTES.track('{id}').replace('%7Bid%7D', '{id}'), 'patch', 'delete');
    has(ROUTES.listen('{id}').replace('%7Bid%7D', '{id}'), 'post');
    has(ROUTES.space, 'get');
    has(ROUTES.between, 'get', 'put');
    const ep = '/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast';
    expect(ROUTES.podcast('{show}', '{series}' as never, '{episode}' as never).replaceAll('%7B', '{').replaceAll('%7D', '}')).toBe(ep);
    has(ep, 'get', 'put', 'delete');
    has(`${ep}/opus`, 'put');
    has(`${ep}/listen`, 'post');
    expect(ROUTES.podcastOpus('a', 3, 14)).toBe('/api/v1/shows/a/series/3/episodes/14/podcast/opus');
    expect(ROUTES.podcastListen('a', 3, 14)).toBe('/api/v1/shows/a/series/3/episodes/14/podcast/listen');
  });

  it('names the fields as the station does', () => {
    matches(HARBOUR, 'TrackView');
    matches(SPACE, 'SpaceBody');
    matches(VIEW, 'PodcastView');
    matches(LIMITS, 'Limits');
    matches(PUBLISHED.enclosure!, 'FileView');
  });

  it('is what the stand-in station answers with', () => {
    const st = new LibraryStation({ role: 'admin' });
    const list = st.handle('GET', '/api/v1/library/tracks?limit=3')[1];
    matches(list, 'TracksBody');
    matches(list.tracks[0], 'TrackView');
    expect(list.all).toBe(1204);
    expect(list.switched_off).toBe(6);
    matches(st.handle('GET', ROUTES.space)[1], 'SpaceBody');
    const between = st.handle('GET', ROUTES.between)[1];
    matches(between, 'BetweenBody');
    matches(between.categories[0], 'CategoryView');
    matches(st.handle('PUT', ROUTES.between, { categories: ['music'] })[1], 'BetweenSaved');
    matches(st.handle('POST', ROUTES.listen(st.harbour.id))[1], 'ListenTicket');
    const changed = st.handle('PATCH', ROUTES.track(st.harbour.id), { label: 'Firth Records' })[1];
    matches(changed.track, 'Track');
    const made = st.upload('PUT', uploadPath({ category: 'music' }), head({ tags: { title: 'Haul Away', artist: 'Leith Shanty Collective' }, seconds: 220 }));
    expect(made[0]).toBe(201);
    matches(made[1], 'Track');
    const pod = st.handle('GET', ROUTES.podcast('saturday-night', 3, 14))[1];
    matches(pod, 'PodcastView');
    const published = st.upload('PUT', publishPath('saturday-night', 3, 14, 'no'), head({ as: 'mp3', seconds: 7080 }));
    expect(published[0]).toBe(200);
    matches(published[1], 'PodcastView');
    matches(published[1].enclosure, 'FileView');
    matches(published[1].limits, 'Limits');
    matches(st.handle('POST', `${ROUTES.podcastListen('saturday-night', 3, 14)}?file=enclosure`)[1], 'ListenTicket');
    // Who may: a screener has no library; a presenter reads; only an admin sets what plays.
    expect(new LibraryStation({ role: 'screener' }).handle('GET', ROUTES.tracks)[0]).toBe(403);
    const presenter = new LibraryStation({ role: 'presenter' });
    expect(presenter.handle('GET', ROUTES.tracks)[0]).toBe(200);
    expect(presenter.handle('PATCH', ROUTES.track(presenter.harbour.id), { title: 'x' })[0]).toBe(403);
    expect(new LibraryStation({ role: 'producer' }).handle('PUT', ROUTES.between, { categories: [] })[0]).toBe(403);
    // A station older than 1.5 has none of it.
    expect(new LibraryStation({ library: 'older' }).handle('GET', ROUTES.space)[0]).toBe(404);
  });

  it('refuses a file by kind, as the studio reads it', () => {
    const st = new LibraryStation({ role: 'producer', limits: { seconds: 5400, uploadMb: 450 } });
    const up = (o: object, q = uploadPath({ category: 'music' })) => st.upload('PUT', q, head(o));
    const kind = (r: [number, { kind?: string }]) => lib.refusalKind(new FieldError(r[0], '', null, r[1]));
    expect(kind(up({ tags: { title: 'A', artist: 'B' }, seconds: 5401 }))).toBe('too-long');
    expect(kind(st.upload('PUT', uploadPath({ category: 'music' }), { head: new TextEncoder().encode('%PDF-1.7'), length: 9 }))).toBe('not-audio');
    const lacks = up({ tags: { title: '', artist: '' } });
    expect(kind(lacks)).toBe('needs-details');
    expect(lib.tagsOf(new FieldError(422, '', null, lacks[1]))).toEqual({ title: '', artist: '' });
    // The same file with the words typed goes in.
    expect(up({ tags: {} }, uploadPath({ category: 'music', title: 'Untitled take 3', artist: 'Firth Lights' }))[0]).toBe(201);
    expect(kind(st.early(uploadPath({ category: 'music' }), 451 * MB))).toBe('too-big');
    expect(kind(new LibraryStation({ space: 'full' }).early(uploadPath({ category: 'music' }), 5 * MB))).toBe('no-room');
  });
});

describe('listening', () => {
  it('takes a ticket’s whole address as it is, and a path on the station’s own address', () => {
    const path = '/api/v1/library/tracks/0b7e1c9a-4f43-4c1e-9d55-6a3c2f1e8b10/audio?ticket=ab12';
    expect(audioSrc('https://studio.kettle.example', path)).toBe(`https://studio.kettle.example${path}`);
    // `publishing.listen_public` (Cloudron, 1.5): the station's public address, past its login.
    expect(audioSrc('https://studio.kettle.example', `https://kettle.example${path}`)).toBe(`https://kettle.example${path}`);
    expect(audioSrc('http://127.0.0.1:7310', `http://192.0.2.7${path}`)).toBe(`http://192.0.2.7${path}`);
  });
});

describe('who may', () => {
  it('have the tab: everyone but a screener, on a real station', () => {
    for (const r of ['admin', 'producer', 'presenter'] as const) expect(lib.hasLibraryTab(staff(r), false), r).toBe(true);
    expect(lib.hasLibraryTab(KEY, false)).toBe(true);
    expect(lib.hasLibraryTab(staff('screener'), false)).toBe(false);
    expect(lib.hasLibraryTab(null, false)).toBe(false);
    expect(lib.hasLibraryTab(staff('admin'), true)).toBe(false);
  });

  it('change the library: an admin, a producer and the station key; a presenter reads', () => {
    expect(lib.libraryRole(staff('admin'))).toBe('change');
    expect(lib.libraryRole(staff('producer'))).toBe('change');
    expect(lib.libraryRole(KEY)).toBe('change');
    expect(lib.libraryRole(staff('presenter'))).toBe('read');
    expect(lib.libraryRole(staff('screener'))).toBe('none');
  });

  it('choose what plays between shows: an admin and the station key only', () => {
    expect(lib.mayPlayBetween(staff('admin'))).toBe(true);
    expect(lib.mayPlayBetween(KEY)).toBe(true);
    expect(lib.mayPlayBetween(staff('producer'))).toBe(false);
    expect(lib.mayPlayBetween(staff('presenter'))).toBe(false);
  });
});

describe('the keymap', () => {
  const ctx = (tab: (typeof TABS)[number], inTextField = false) => ({ tab, inTextField, dialog: null });
  const down = (code: string, o: Partial<{ ctrl: boolean; shift: boolean }> = {}, c = ctx('library')) => new KeyEngine().down({ code, ctrl: false, shift: false, alt: false, meta: false, repeat: false, ...o }, c, 0);

  it('gives the Library tab ⌃7, from every tab', () => {
    expect(TABS[6]).toBe('library');
    for (const t of TABS) expect(down('Digit7', { ctrl: true }, ctx(t)).action, t).toEqual({ type: 'tab', tab: 'library' });
    // From a text field too: a chord is never typed.
    expect(down('Digit7', { ctrl: true }, ctx('keys', true)).action).toEqual({ type: 'tab', tab: 'library' });
  });

  it('gives the tab N, /, the arrows, ⏎ and Space, and nothing that deletes or stops', () => {
    expect(down('KeyN').action).toEqual({ type: 'library', what: 'add' });
    expect(down('Slash').action).toEqual({ type: 'library', what: 'search' });
    expect(down('ArrowUp').action).toEqual({ type: 'library', what: 'up' });
    expect(down('ArrowDown').action).toEqual({ type: 'library', what: 'down' });
    expect(down('Enter').action).toEqual({ type: 'library', what: 'open' });
    expect(down('Space').action).toEqual({ type: 'library', what: 'listen' });
    for (const code of ['KeyD', 'KeyS', 'KeyX', 'KeyU', 'KeyR', 'Backspace']) expect(down(code).handled, code).toBe(false);
    // Del is the first half of the global dump and never a track's.
    expect(down('Delete').action?.type).not.toBe('library');
    // A text field owns the unmodified keys (rule 3); on another tab the letters are that tab's.
    for (const code of ['KeyN', 'Slash', 'Space', 'Enter', 'ArrowDown']) expect(down(code, {}, ctx('library', true)).action?.type, code).not.toBe('library');
    expect(down('KeyN', {}, ctx('keys')).action).toEqual({ type: 'keys', what: 'make' });
    expect(down('KeyN', { shift: true }).handled).toBe(false);
  });

  it('changes nothing on air, so a preparing window keeps its keys', () => {
    for (const what of ['add', 'search', 'up', 'down', 'open', 'listen'] as const) expect(changesAir({ type: 'library', what }), what).toBe(false);
  });

  it('acts only where the design says: the arrows and ⏎ on the list, Space there and on the page', () => {
    const el = (is: string[], within: string[] = []) => ({ matches: (s: string) => s.split(',').some((x) => is.includes(x.trim())), closest: (s: string) => (within.includes(s) ? {} : null) }) as never;
    const list = el(['[data-library-keys]']);
    const page = el([], ['[data-panel="library.track"]']);
    const button = el(['button'], ['[data-panel="library.track"]']);
    const slider = el(['[role="slider"]'], ['[data-panel="library.track"]']);
    const elsewhere = el([]);
    for (const k of ['up', 'down', 'open', 'listen'] as const) expect(lib.libraryKeyHere(k, list), k).toBe(true);
    for (const k of ['up', 'down', 'open'] as const) expect(lib.libraryKeyHere(k, page), k).toBe(false);
    expect(lib.libraryKeyHere('listen', page)).toBe(true);
    // A focused control keeps its own Space: the key never presses two things.
    expect(lib.libraryKeyHere('listen', button)).toBe(false);
    expect(lib.libraryKeyHere('listen', slider)).toBe(false);
    for (const k of ['up', 'down', 'open', 'listen'] as const) {
      expect(lib.libraryKeyHere(k, elsewhere), k).toBe(false);
      expect(lib.libraryKeyHere(k, null), k).toBe(false);
    }
    expect(lib.libraryKeyHere('add', null)).toBe(true);
    expect(lib.libraryKeyHere('search', elsewhere)).toBe(true);
  });
});

describe('how things are written', () => {
  it('a size: MB below 1,000 MB, GB with one decimal above', () => {
    expect(lib.sizeWords(38 * MB)).toBe('38 MB');
    expect(lib.sizeWords(1.1 * MB)).toBe('1.1 MB');
    expect(lib.sizeWords(0.2 * MB)).toBe('0.2 MB');
    expect(lib.sizeWords(912 * MB)).toBe('912 MB');
    expect(lib.sizeWords(1.2 * GB)).toBe('1.2 GB');
    expect(lib.sizeWords(80 * GB)).toBe('80 GB');
    // The station counts a megabyte as 1,024 kilobytes; its 700 MB reads as 700 MB.
    expect(lib.sizeWords(700 * 1024 * 1024)).toBe('700 MB');
    expect(lib.ofWords(212 * MB, 648 * MB)).toBe('212 of 648 MB');
    expect(lib.ofWords(300 * MB, 1.5 * GB)).toBe('0.3 of 1.5 GB');
  });

  it('a length, a sum of lengths and a limit', () => {
    expect(lib.lengthWords(252_000)).toBe('4:12');
    expect(lib.lengthWords(8000)).toBe('0:08');
    expect(lib.lengthWords(7_080_000)).toBe('1 h 58 min');
    expect(lib.sumWords(265_200_000)).toBe('73 h 40 min');
    expect(lib.sumWords(120_000)).toBe('2 min');
    expect(lib.spokenLength(72_000)).toBe('1 minute 12 seconds');
    expect(lib.spokenLength(252_000)).toBe('4 minutes 12 seconds');
    expect(lib.positionWords(72_000, 252_000)).toBe('1 minute 12 seconds of 4 minutes 12 seconds');
    expect(lib.positionWords(0, 252_000)).toBe('The start of 4 minutes 12 seconds');
    expect(lib.timeWords(72_000, 252_000, true)).toBe('1:12 · −3:00');
    expect(lib.timeWords(0, 252_000, false)).toBe('0:00 · 4:12');
    expect(lib.limitWords(10_800)).toBe('3 hours');
    expect(lib.limitWords(5400)).toBe('90 minutes');
    expect(lib.limitWords(3600)).toBe('1 hour');
    expect(lib.limitWords(9000)).toBe('2 hours 30 minutes');
  });

  it('a date in the station’s zone, a loudness with a true minus, what the station does', () => {
    expect(lib.dateWords(Date.UTC(2026, 11, 2, 10), ZONE)).toBe('2 Dec 2026');
    expect(lib.dateWords(Date.UTC(2028, 11, 5, 20), ZONE, true)).toBe('5 December 2028');
    // 23:30 UTC on a summer's day is the next day in London.
    expect(lib.dateWords(Date.UTC(2026, 6, 1, 23, 30), ZONE)).toBe('2 Jul 2026');
    expect(lib.lufsWords(-9.8)).toBe('−9.8 LUFS');
    expect(lib.lufsWords(null)).toBe('not measured');
    expect(lib.gainWords(-6.2)).toBe('played 6.2 dB quieter');
    expect(lib.gainWords(1.1)).toBe('played 1.1 dB louder');
    expect(lib.gainWords(0)).toBe('at the station’s level');
    expect(lib.gainSentence(-6.2, -16)).toBe('the station plays it 6.2 dB quieter to meet its −16.0 LUFS');
    expect(lib.plannedWords(3)).toBe('3 times in the next 24 hours');
    expect(lib.plannedWords(1)).toBe('once in the next 24 hours');
    expect(lib.plannedWords(0)).toBe('not planned');
  });

  it('the list’s count line', () => {
    const c = { matching: 1204, all: 1204, all_ms: 265_200_000, switched_off: 6, shown: 1204, filtered: false };
    expect(lib.countLine(c)).toBe('1,204 tracks · 73 h 40 min · 6 switched off');
    expect(lib.countLine({ ...c, shown: 200 })).toBe('1,204 tracks, the first 200 shown · 73 h 40 min · 6 switched off');
    expect(lib.countLine({ ...c, matching: 38, shown: 38, filtered: true })).toBe('38 of 1,204 tracks');
    expect(lib.countLine({ ...c, matching: 0, shown: 0, filtered: true })).toBe('0 of 1,204 tracks');
    expect(lib.countLine({ ...c, all: 0, matching: 0, shown: 0 })).toBe('None yet');
    expect(lib.listenName(HARBOUR, false)).toBe('Listen to Harbour Road by Firth Lights');
    expect(lib.listenName(HARBOUR, true)).toBe('Pause Harbour Road');
  });
});

describe('every limit printed is the station’s', () => {
  it('a track’s limits, in a refusal and in what the tab takes', () => {
    expect(lib.refusedLine('too-long', { size: 688 * MB, space: SPACE })).toBe('Too long. This station takes tracks up to 3 hours.');
    expect(lib.refusedLine('too-long', { size: 688 * MB, space: ODD })).toBe('Too long. This station takes tracks up to 90 minutes.');
    expect(lib.refusedLine('too-big', { size: 912 * MB, space: SPACE })).toBe('Too big: 912 MB. This station takes files up to 700 MB.');
    expect(lib.refusedLine('too-big', { size: 912 * MB, space: ODD })).toBe('Too big: 912 MB. This station takes files up to 450 MB.');
    expect(lib.refusedLine('no-room', { size: 410 * MB, space: { ...SPACE, free_bytes: Math.round(1.6 * GB) } })).toBe('Too little space: 1.6 GB is free and the station keeps 2 GB spare.');
    expect(lib.refusedLine('no-room', { size: 410 * MB, space: { ...ODD, free_bytes: Math.round(1.6 * GB) } })).toBe('Too little space: 1.6 GB is free and the station keeps 3 GB spare.');
    expect(lib.takesWords(ODD)).toContain('up to 90 minutes and 450 MB each');
    // A station that did not say: no figure is made up.
    expect(lib.refusedLine('too-long', { size: 1, space: null })).toBe('Too long for this station.');
    expect(lib.takesWords(null)).toBe('WAV, FLAC, MP3, Ogg Vorbis, Ogg Opus or M4A.');
  });

  it('what the studio refuses before sending is judged by the station’s figures', () => {
    expect(lib.refusedBefore(699 * MB, SPACE)).toBeNull();
    expect(lib.refusedBefore(701 * MB, SPACE)).toBe('too-big');
    expect(lib.refusedBefore(451 * MB, ODD)).toBe('too-big');
    expect(lib.refusedBefore(449 * MB, ODD)).toBeNull();
    expect(lib.refusedBefore(410 * MB, { ...SPACE, free_bytes: Math.round(1.6 * GB) })).toBe('no-room');
    expect(lib.refusedBefore(410 * MB, null)).toBeNull();
  });

  it('a published file’s limits: an MP3’s and an M4A’s each, by the file’s ending', () => {
    expect(lib.publishHint(LIMITS)).toContain('up to 3 hours; an MP3 up to 700 MB, an M4A up to 200 MB');
    expect(lib.publishHint({ ...LIMITS, max_m4a_bytes: 700 * MB })).toContain('An MP3 or an M4A, up to 3 hours and 700 MB.');
    const odd = { max_seconds: 5400, max_mp3_bytes: 320 * MB, max_m4a_bytes: 150 * MB, max_opus_bytes: 90 * MB };
    expect(lib.publishHint(odd)).toContain('up to 90 minutes; an MP3 up to 320 MB, an M4A up to 150 MB');
    expect(lib.opusHint(odd)).toContain('up to 90 MB');
    expect(lib.episodeFileProblem('snk-s3e14-final.mp3', 108 * MB, LIMITS)).toBeNull();
    expect(lib.episodeFileProblem('snk-s3e14-final.mp3', 912 * MB, LIMITS)).toBe('Too big: 912 MB. This station takes MP3 episodes up to 700 MB.');
    expect(lib.episodeFileProblem('snk-s3e14-final.m4a', 260 * MB, LIMITS)).toBe('Too big: 260 MB. This station takes M4A episodes up to 200 MB.');
    expect(lib.episodeFileProblem('snk-s3e14-final.mp3', 330 * MB, odd)).toBe('Too big: 330 MB. This station takes MP3 episodes up to 320 MB.');
    expect(lib.episodeFileProblem('snk-s3e14-master.wav', 1.2 * GB, LIMITS)).toBe('This is a WAV file. A podcast episode is an MP3 or an M4A, and the station does not convert. Export one from your editor and choose it.');
    expect(lib.opusFileProblem('snk.opus', 95 * MB, odd)).toBe('Too big: 95 MB. This station takes an Opus copy up to 90 MB.');
    expect(lib.opusFileProblem('snk.mp3', 1, LIMITS)).toContain('.opus');
    expect(lib.episodeRefusal(new FieldError(422, 'the file is longer than 5400 s', null, { kind: 'too-long' }), 1, 'a.mp3', odd)).toBe('too long; this station takes episodes up to 90 minutes.');
  });

  it('no figure of the first build is written into the screens or the rules', () => {
    // 3 hours, 700 MB, 200 MB and 2 GB are the first build's figures. They may be said in a
    // comment; no line of code or markup carries one.
    const code = (file: string) =>
      read(file)
        .replace(/<!--[\s\S]*?-->/g, '')
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .split('\n')
        .filter((l) => !/^\s*(\/\/|\*)/.test(l))
        .join('\n');
    for (const f of ['./lib/library.ts', './lib/uploads.svelte.ts', './lib/library.svelte.ts', './library/Library.svelte', './library/Upload.svelte', './library/TrackPage.svelte', './library/PlayBetween.svelte', './schedule/PublishPanel.svelte', './schedule/PublishDialog.svelte']) {
      expect(code(f), f).not.toMatch(/\b(700|200|450)\s*(MB|\* *MB)|\b3 hours\b|\b10[_,]?800\b|\b2 GB\b|\b2 years\b|\b730\b/);
    }
  });
});

describe('the whole tab refused, in words', () => {
  it('says which refusal it is', () => {
    expect(lib.unreadyOf(new FieldError(401, 'no', null)).title).toBe('Sign in to see the library');
    expect(lib.unreadyOf(new FieldError(403, 'no', null)).title).toBe('The Library is for presenters, producers and admins');
    const older = lib.unreadyOf(new FieldError(404, 'not found', null), '1.4.0');
    expect(older.kind).toBe('older');
    expect(older.body).toBe('The Library came with WeaveSignal 1.5, and this station runs 1.4.0. Update the station and this screen fills in.');
    expect(lib.unreadyOf(new FieldError(404, 'not found', null)).body).toContain('this station runs an older version');
    const down = lib.unreadyOf(new FieldError(503, 'playout is not configured: no library directory', null));
    expect(down.title).toBe('The library is not set up at this station');
    expect(down.said).toBe('playout is not configured: no library directory');
    const refused = lib.unreadyOf(new FieldError(500, 'the library folder cannot be read', null));
    expect(refused.body).toBe('The station refused. Its own words are below.');
    expect(refused.said).toBe('the library folder cannot be read');
    expect(lib.unreadyOf(new TypeError('Failed to fetch')).body).toBe('The station did not answer. Check the connection and try again.');
  });
});

describe('the space, in the footer', () => {
  it('says room, low, none, and when the station did not say', () => {
    const room = lib.spaceWords(SPACE, 1204);
    expect(room.library).toBe('1,204 tracks, 31.4 GB');
    expect(`${room.free} ${room.rest}`).toBe('46.2 GB free of 80 GB where the station keeps its sound');
    expect(room.chip).toBeNull();
    const low = lib.spaceWords({ ...SPACE, free_bytes: Math.round(6.1 * GB) }, 1204);
    expect(low.chip).toBe('SPACE LOW');
    expect(`${low.free} ${low.rest}`).toBe('6.1 GB free of 80 GB. The station refuses uploads below 2 GB.');
    const none = lib.spaceWords({ ...SPACE, free_bytes: Math.round(1.6 * GB) }, 1204);
    expect(none.chip).toBe('NO ROOM');
    expect(`${none.free} ${none.rest}`).toBe('1.6 GB free of 80 GB. The station takes no more sound until more than 2 GB is free.');
    // The marks are the station's: the same disk is not low at a station that warns later.
    expect(lib.spaceState({ ...SPACE, free_bytes: Math.round(6.1 * GB), warn_free_bytes: 4 * GB })).toBe('room');
    expect(lib.spaceState({ ...SPACE, free_bytes: Math.round(2.5 * GB), min_free_bytes: 3 * GB })).toBe('none');
    const unknown = lib.spaceWords(null, 1204);
    expect(unknown.rest).toBe('The station did not say how much space is free.');
    expect(unknown.library).toBe('1,204 tracks');
    expect(lib.spaceWords({ ...SPACE, disk_bytes: 0 }, null).state).toBe('unknown');
    const note = lib.noRoomNote({ ...SPACE, free_bytes: Math.round(1.6 * GB) });
    expect(note.body).toBe('1.6 GB is free, and the station keeps 2 GB spare so that recordings and its database never run out.');
  });
});

describe('a file being added', () => {
  it('has a chip for every state, each a word with a shape, none filled and none red', () => {
    for (const [state, c] of Object.entries(lib.ROW_CHIP)) {
      expect(c.word, state).toMatch(/^[A-Z ]+$/);
      expect(c.cls, state).toMatch(/^hollow hollow-(standby|accent|good|warning)$/);
      expect(c.glyph, state).toMatch(/^g-/);
    }
    expect(Object.keys(lib.ROW_CHIP).sort()).toEqual(['added', 'checking', 'details', 'lost', 'refused', 'sending', 'stopped', 'waiting']);
  });

  it('says how far it has got and how long is left', () => {
    expect(lib.sendingLine(212 * MB, 648 * MB, 240)).toBe('212 of 648 MB · about 4 minutes left');
    expect(lib.sendingLine(23 * MB, 38 * MB, 20)).toBe('23 of 38 MB · about 20 seconds left');
    expect(lib.sendingLine(1 * MB, 38 * MB, null)).toBe('1.0 of 38 MB');
    expect(lib.secondsLeft(0, 100, 5000)).toBeNull();
    expect(lib.secondsLeft(50, 100, 1000)).toBeNull();
    expect(lib.secondsLeft(50, 100, 10_000)).toBe(10);
    expect(lib.leftWords(65)).toBe('about a minute left');
    expect(lib.leftWords(4000)).toBe('about 1 h 7 min left');
  });

  it('says what it lacks, and offers a title from its name to be checked', () => {
    expect(lib.lacksLine({ title: '', artist: '' })).toBe('No title or artist in the file’s tags.');
    expect(lib.lacksLine({ title: 'Haul Away', artist: '' })).toBe('No artist in the file’s tags.');
    expect(lib.lacksLine({ title: '', artist: 'Rùnach' })).toBe('No title in the file’s tags.');
    expect(lib.titleFromName('untitled take 3.wav')).toBe('untitled take 3');
    expect(lib.titleFromName('harbour_road-take-2.flac')).toBe('harbour road take 2');
  });

  it('says why it was refused or lost, in the station’s words where it gave some', () => {
    expect(lib.refusedLine('not-audio', { size: 1, space: SPACE })).toBe('The station could not read this as sound. It reads WAV, FLAC, MP3, Ogg Vorbis, Ogg Opus and AAC in an M4A file.');
    expect(lib.refusedLine('other', { size: 1, space: SPACE, said: 'the library folder cannot be written' })).toBe('The station refused it: “the library folder cannot be written”.');
    expect(lib.refusedLine('other', { size: 1, space: SPACE })).toBe('The station refused it, and did not say why.');
    expect(lib.lostLine(212 * MB)).toBe('The link to the station dropped after 212 MB. Nothing of it was kept.');
    expect(lib.addedLine(HARBOUR)).toBe('4:12 · −9.8 LUFS, played 6.2 dB quieter');
  });

  it('is counted in the head, and in the frame for a screen reader', () => {
    const t = lib.tally(['added', 'added', 'added', 'details', 'refused', 'sending', 'waiting', 'waiting', 'waiting', 'waiting', 'waiting', 'waiting']);
    expect(t.going).toBe(7);
    expect(lib.tallyWords(t, { waitingForLink: false, left: 'about 6 minutes left' })).toEqual({ lead: '3 of 12 added', rest: '1 needs details · 1 refused · about 6 minutes left' });
    expect(lib.tallyWords(t, { waitingForLink: true, left: 'about 6 minutes left' }).rest).toBe('1 needs details · 1 refused · waiting for the link to the station');
    expect(lib.stopAllWords(t)).toBe('Stop the 7 files still to go? The 3 already added stay in the library.');
    expect(lib.goingWords(9)).toBe('9 files still going to the station');
    expect(lib.goingWords(1)).toBe('1 file still going to the station');
    expect(lib.leaveWords(9, 3)).toBe('9 files are still going to the station. Leaving stops them; the 3 already added stay.');
  });

  it('says what a batch did, and whether its category plays', () => {
    const between = { categories: [{ name: 'music', clocks: ['Between shows'] }, { name: 'soul', clocks: [] }] } as unknown as BetweenShows;
    expect(lib.batchNote(Array(12).fill('music'), between)).toEqual({ text: '12 tracks added to music.', unplayed: null });
    expect(lib.batchNote(Array(12).fill('soul'), between)).toEqual({ text: '12 tracks added to soul. That category is not played between shows yet.', unplayed: 'soul' });
    expect(lib.batchNote(['music', 'soul'], between)?.text).toBe('2 tracks added.');
    expect(lib.batchNote([], between)).toBeNull();
  });
});

describe('a track’s words', () => {
  it('sends only what differs, and clears an ISRC with null', () => {
    const w = lib.wordsOf(HARBOUR);
    expect(lib.wordsPatch(HARBOUR, w)).toEqual({});
    expect(lib.wordsPatch(HARBOUR, { ...w, title: ' Harbour Road (single edit) ', isrc: '' })).toEqual({ title: 'Harbour Road (single edit)', isrc: null });
    expect(lib.wordsPatch(HARBOUR, { ...w, category: 'late' })).toEqual({ category: 'late' });
  });

  it('needs a title, an artist and a category the station takes', () => {
    const w = lib.wordsOf(HARBOUR);
    expect(lib.wordsProblems(w)).toEqual({});
    expect(lib.wordsProblems({ ...w, title: ' ' }).title).toBe('A track needs a title.');
    expect(lib.wordsProblems({ ...w, artist: '' }).artist).toBe('A track needs an artist.');
    expect(lib.wordsProblems({ ...w, category: 'Late Night' }).category).toBe(lib.CATEGORY_HINT);
    expect(lib.categoryName('late_night-2')).toBe('late_night-2');
    expect(lib.categoryName('x'.repeat(33))).toBeNull();
  });

  it('asks before a delete, with what is planned', () => {
    const d = lib.deleteWords(HARBOUR);
    expect(d.title).toBe('Delete Harbour Road by Firth Lights?');
    expect(d.lines[0]).toBe('The station deletes the track and its sound. It is planned 3 times in the next 24 hours; the station picks other tracks for those places.');
    expect(d.lines).toContain('To keep it and stop it playing, switch it off instead.');
    const off = lib.deleteWords({ ...HARBOUR, enabled: false, planned_uses: 0 });
    expect(off.lines[0]).toBe('The station deletes the track and its sound. It is not in the planned log.');
    expect(off.offer).toBe(false);
    expect(off.lines).toHaveLength(2);
  });
});

describe('Play between shows', () => {
  it('says each category, and what was set up through the API', () => {
    const music = { name: 'music', tracks: 1112, tracks_on: 1108, duration_ms_on: 247_200_000, ticked: true, clocks: ['Between shows'] };
    expect(lib.categoryWords(music)).toEqual({ line: '1,112 tracks · 68 h 40 min', notes: ['4 switched off'], dead: false, spoken: 'music, 1,112 tracks, 68 hours 40 minutes' });
    const soul = lib.categoryWords({ name: 'soul', tracks: 3, tracks_on: 0, duration_ms_on: 0, ticked: true, clocks: [] });
    expect(soul.dead).toBe(true);
    expect(soul.notes).toEqual(['all 3 switched off']);
    const api = lib.apiClockWords({ categories: [], default_set_elsewhere: true, default_clock_name: 'Day', clock_count: 3 });
    expect(api.body).toBe('Day is the default clock, one of 3. Play between shows would put one simple clock in its place; the other clocks, and the hours of the week that name them, stay as they are.');
    expect(api.ask).toBe('Replace Day as the default clock?');
  });
});

describe('the Podcast panel’s rules', () => {
  it('reads the station’s word on callers: asked, seen, or not kept', () => {
    expect(lib.callerRule(VIEW)).toEqual({ kind: 'ask', nothingKept: false });
    expect(lib.callerRule({ ...VIEW, callers_seen: 2 })).toEqual({ kind: 'seen', seen: 2 });
    expect(lib.callerRule({ ...VIEW, callers_seen: 2, caller_days: 0 })).toEqual({ kind: 'refused', seen: 2 });
    expect(lib.callerRule({ ...VIEW, caller_days: 0 })).toEqual({ kind: 'ask', nothingKept: true });
    expect(lib.seenWords(2)).toBe('2 callers were on air in this episode');
    expect(lib.seenWords(1)).toBe('A caller was on air in this episode');
  });

  it('says when a file with a caller comes down, in the station’s days and date', () => {
    expect(lib.keptSentence(VIEW, ZONE)).toBe('Callers agreed to their call being kept for 2 years. The station will take this episode down and delete its file on 5 December 2028.');
    expect(lib.keptSentence({ ...VIEW, caller_days: 90, comes_down_ms: Date.UTC(2027, 2, 5, 20) }, ZONE)).toBe('Callers agreed to their call being kept for 90 days. The station will take this episode down and delete its file on 5 March 2027.');
    expect(lib.keptSentence({ ...VIEW, caller_days: null, comes_down_ms: null }, ZONE)).toContain('with no end date');
    expect(lib.keptSentence({ ...VIEW, caller_days: 0, comes_down_ms: null }, ZONE)).toBeNull();
    expect(lib.keptWords(365)).toBe('a year');
  });

  it('says the file, and warns 30 days before it comes down', () => {
    expect(lib.fileFact(PUBLISHED)).toBe('MP3 · 1 h 58 min · 108 MB · with an Opus copy');
    expect(lib.fileFact({ ...PUBLISHED, opus: null, enclosure: { ...PUBLISHED.enclosure!, mime: 'audio/mp4', file: 'x.m4a' } })).toBe('M4A · 1 h 58 min · 108 MB');
    const down = Date.UTC(2028, 11, 5, 20);
    const caller = { ...PUBLISHED, caller_heard: true, comes_down_ms: down };
    expect(lib.comesDownSoon(caller, down - 31 * DAY)).toBe(false);
    expect(lib.comesDownSoon(caller, down - 30 * DAY)).toBe(true);
    expect(lib.comesDownSoon({ ...caller, caller_heard: false }, down - DAY)).toBe(false);
    expect(lib.comesDownChip(down, ZONE)).toBe('COMES DOWN 5 DEC');
    expect(lib.takenDownWords({ ...VIEW, state: 'taken-down', taken_down_ms: down, taken_down_reason: 'the time callers agreed to had ended' }, ZONE)).toBe('Taken down on 5 Dec 2028 and its file deleted: the time callers agreed to had ended. A version with no caller in it can be published.');
    expect(lib.olderPublish('1.4.0')).toBe('Publishing from here came with WeaveSignal 1.5. This station runs 1.4.0.');
    expect(lib.aheadWords(2)).toBe('Waits for 2 files ahead of it.');
  });

  it('sends the answer about a caller only where it is asked', () => {
    expect(publishPath('saturday-night', 3, 14, 'no')).toBe('/api/v1/shows/saturday-night/series/3/episodes/14/podcast?caller=no');
    expect(publishPath('saturday-night', 3, 14, null)).toBe('/api/v1/shows/saturday-night/series/3/episodes/14/podcast');
    expect(uploadPath({ category: 'music' })).toBe('/api/v1/library/tracks?category=music');
    expect(uploadPath({ category: 'music', title: ' Untitled take 3 ', artist: 'Firth Lights' })).toBe('/api/v1/library/tracks?category=music&title=Untitled+take+3&artist=Firth+Lights');
    expect(trackQuery({ q: ' harbour ', category: 'music', sort: 'added', offset: 200, limit: 200 })).toBe('?q=harbour&category=music&sort=added&offset=200&limit=200');
    expect(trackQuery({ sort: 'title' })).toBe('');
  });
});

describe('the panels', () => {
  it('are in the registry, and each is drawn by the component that says so', () => {
    expect(LIBRARY.map((p) => p.name)).toEqual(['library.toolbar', 'library.list', 'library.track', 'library.upload', 'library.play-between', 'library.space', 'library.delete', 'library.unready']);
    for (const p of ['calendar.episode-publish', 'calendar.episode-publish.file', 'calendar.episode-publish.unpublish']) expect(PANELS[p], p).toBeTruthy();
    const drawn: Record<string, string> = {
      'library.toolbar': './library/Library.svelte',
      'library.list': './library/Library.svelte',
      'library.space': './library/Library.svelte',
      'library.unready': './library/Library.svelte',
      'library.track': './library/TrackPage.svelte',
      'library.upload': './library/Upload.svelte',
      'library.play-between': './library/PlayBetween.svelte',
      'library.delete': './library/DeleteTrack.svelte',
      'calendar.episode-publish': './schedule/PublishPanel.svelte',
      'calendar.episode-publish.file': './schedule/PublishDialog.svelte',
      'calendar.episode-publish.unpublish': './schedule/Unpublish.svelte',
    };
    for (const [name, file] of Object.entries(drawn)) expect(read(file), name).toContain(`data-panel="${name}"`);
  });

  it('style the tab by its surface, not by a bare class another screen could take', () => {
    const css = read('./styles/library.css').replace(/\/\*[\s\S]*?\*\//g, '');
    expect(css).toMatch(/\.library\[data-surface='library'\]\s*\{[^}]*container-type:\s*inline-size/);
    expect(css.match(/(^|[},])\s*\.library\s*\{/g)).toBeNull();
    expect(read('./library/Library.svelte')).toMatch(/<div class="library" class:over data-surface="library"/);
    // Nothing is a lamp, nothing is filled red and no live colour is used.
    expect(css).not.toMatch(/--live-|lit-onair|background:\s*var\(--status-critical\)/);
    expect(read('./styles/schedule.css').split('calendar.episode-publish (1.5)')[1]).not.toMatch(/--live-|background:\s*var\(--status-critical\)/);
  });

  it('give the frame with seven tabs its economies from 1,800 px, and leave a frame without the Library tab as it was', () => {
    const app = read('./App.svelte');
    expect(app).toMatch(/<header class="frame" class:seven=\{libraryTab && keysTab\} class:lean=\{libraryTab && !keysTab\} data-panel="studio\.frame">/);
    expect(app).toMatch(/@container \(max-width: 1800px\) \{\s*\.frame\.seven \{\s*column-gap: var\(--s-2\);\s*\}\s*\.frame\.seven \.tab \{\s*gap: var\(--s-1\);\s*padding: 0 var\(--s-2\);\s*\}\s*\.frame\.seven \.seg button \{\s*padding: 0 var\(--s-2\);\s*\}\s*\}/);
    // Every frame's own rule is the one 1.4 had, at 1,300 px and under.
    expect(app).toMatch(/@container \(max-width: 1300px\) \{\s*\.frame \{\s*column-gap: var\(--s-2\);\s*\}\s*\.tab \{\s*gap: var\(--s-1\);\s*\}\s*\.seg button \{\s*padding: 0 var\(--s-2\);\s*\}\s*\.spacer \{\s*min-width: 3\.5rem;/);
    expect(app).not.toMatch(/@container \(max-width: 1500px\) \{\s*\.frame \{/);
  });

  it('give a presenter’s frame the economies from 1,500 px and closer tabs from 1,400 px, so it keeps one row with the Library tab', () => {
    const app = read('./App.svelte');
    expect(app).toMatch(/@container \(max-width: 1500px\) \{\s*\.frame\.lean \{\s*column-gap: var\(--s-2\);\s*\}\s*\.frame\.lean \.tab \{\s*gap: var\(--s-1\);\s*\}\s*\.frame\.lean \.seg button \{\s*padding: 0 var\(--s-2\);\s*\}\s*\}/);
    expect(app).toMatch(/@container \(max-width: 1400px\) \{\s*\.frame\.lean \{\s*column-gap: 0\.375rem;\s*padding-left: var\(--s-2\);\s*padding-right: var\(--s-2\);\s*\}\s*\.frame\.lean \.tabs \{\s*gap: 0\.125rem;\s*\}\s*\.frame\.lean \.tab \{\s*padding: 0 var\(--s-1\);\s*\}\s*\.frame\.lean \.settings-tab \{\s*margin-left: var\(--s-1\);\s*padding-left: var\(--s-2\);\s*\}\s*\}/);
  });
});

describe('the screens as drawn', () => {
  const tracks = (): Track[] => [HARBOUR, { ...HARBOUR, id: 't12', title: 'Harbour Road, the demo', album: '', enabled: false, planned_uses: 0, added_ms: null, added_by: null, loudness_lufs: null }, { ...HARBOUR, id: 't11', title: 'After Hours', category: 'late' }];
  function fill(me: Me) {
    Object.assign(account, { me, loaded: true });
    Object.assign(studio, { link: 'live', zone: ZONE, now: Date.UTC(2026, 11, 6, 14, 2) });
    Object.assign(ls, {
      ready: 'ok',
      tracks: tracks(),
      matching: 1204,
      all: 1204,
      allMs: 265_200_000,
      switchedOff: 6,
      lufs: -16,
      space: SPACE,
      between: { categories: [{ name: 'music', tracks: 1112, tracks_on: 1108, duration_ms_on: 247_200_000, ticked: true, clocks: ['Between shows'] }, { name: 'late', tracks: 13, tracks_on: 13, duration_ms_on: 3_960_000, ticked: false, clocks: [] }], default_set_elsewhere: false, clock_count: 1 },
    });
  }

  it('draws the tab for a producer: the toolbar, the list, Play between shows read, the space', () => {
    fill(staff('producer'));
    const { body } = render(Library);
    for (const p of ['library.toolbar', 'library.list', 'library.play-between', 'library.space']) expect(body, p).toContain(`data-panel="${p}"`);
    expect(body).toContain('Add tracks…');
    expect(body).toContain('1,204 tracks, the first 3 shown · 73 h 40 min · 6 switched off');
    expect(body).toContain('aria-label="Listen to Harbour Road by Firth Lights"');
    expect(body).toContain('−9.8 LUFS');
    expect(body).toContain('played 6.2 dB quieter');
    expect(body).toContain('2 Dec 2026');
    expect(body).toContain('by Shona Campbell');
    expect(body).toContain('not played between shows');
    // A switched-off track: the words for a screen reader, the chip for the eye.
    expect(body).toContain('<span class="sr-only">Switched off</span>');
    expect(body).toContain('not measured');
    expect(body).toContain('Show more (1,201 left)');
    expect(body).toMatch(/<b>46\.2 GB free<\/b>(<!--.*?-->)* (<!--.*?-->)*of 80 GB where the station keeps its sound/);
    // A producer reads what plays between shows: no tick boxes.
    expect(body).toContain('An admin chooses what plays between shows.');
    expect(body).not.toContain('type="checkbox"');
    expect(body).toContain('aria-sort="ascending"');
  });

  it('gives an admin the tick boxes, each named with its count', () => {
    fill(staff('admin'));
    const { body } = render(Library);
    expect(body).toContain('type="checkbox"');
    expect(body).toContain('aria-label="music, 1,112 tracks, 68 hours 40 minutes"');
    expect(body).not.toContain('An admin chooses what plays between shows.');
  });

  it('gives a presenter the list to look at and listen to, and nothing greyed out', () => {
    fill(staff('presenter'));
    ls.selected = 't1';
    const { body } = render(Library);
    expect(body).toContain('You can look and listen. A producer or an admin adds and changes tracks.');
    expect(body).not.toContain('Add tracks…');
    expect(body).toContain('data-panel="library.track"');
    expect(body).toContain('Plays on this computer only. Listeners never hear it.');
    expect(body).not.toContain('Delete track…');
    expect(body).not.toContain('<form');
    expect(body).not.toMatch(/<button[^>]*aria-disabled/);
    expect(body).toContain('3 times in the next 24 hours');
  });

  it('gives a producer the track’s page: the facts, the words, On and Off, Delete track…', () => {
    fill(staff('producer'));
    ls.selected = 't1';
    const { body } = render(Library);
    expect(body).toContain('aria-label="Position in Harbour Road"');
    expect(body).toContain('aria-valuetext="The start of 4 minutes 12 seconds"');
    expect(body).toContain('−9.8 LUFS as it came in; the station plays it 6.2 dB quieter to meet its −16.0 LUFS');
    expect(body).toContain('value="ZZ-KET-26-00014"');
    expect(body).toContain('New category…');
    expect(body).toContain('Delete track…');
    expect(body).toContain('aria-pressed="true"');
    // The side column is the page, not Play between shows.
    expect(body).not.toContain('data-panel="library.play-between"');
  });

  it('holds what changes the air in a preparing window, and says why', () => {
    fill({ ...staff('producer'), preparing: true } as Me);
    ls.selected = 't1';
    const { body } = render(Library);
    expect(body).toContain('This window is preparing. Switch to Live to change what plays.');
    expect(body).toContain('aria-disabled="true"');
  });

  it('says so when it is not connected, and offers no listening', () => {
    fill(staff('producer'));
    Object.assign(studio, { link: 'lost' });
    ls.readAt = Date.UTC(2026, 11, 6, 14, 2);
    const { body } = render(Library);
    expect(body).toContain('This is the library as it was at 14:02; changes and listening wait for the link.');
    expect(body).not.toContain('class="hear"');
    expect(body).toContain('Not connected. Adding tracks waits for the link.');
  });

  it('says what the library is when it is empty, and what it is not', () => {
    fill(staff('producer'));
    Object.assign(ls, { tracks: [], matching: 0, all: 0, allMs: 0, switchedOff: 0, between: { categories: [], default_set_elsewhere: false, clock_count: 0 } });
    const { body } = render(Library);
    expect(body).toContain('<strong>No tracks yet.</strong>');
    expect(body).toContain('Idents and stingers you fire by key are carts, on the Carts tab.');
    expect(body).toContain('Add tracks first. Each track’s category then appears here.');
    expect(body).not.toContain('type="search"');
  });

  it('draws a refusal of the whole tab in its place, with the station’s sentence', () => {
    fill(staff('producer'));
    ls.ready = lib.unreadyOf(new FieldError(503, 'playout is not configured: no library directory', null));
    const { body } = render(Library);
    expect(body).toContain('data-panel="library.unready"');
    expect(body).toContain('playout is not configured: no library directory');
    expect(body).toContain('Try again');
    expect(body).not.toContain('data-panel="library.list"');
  });

  it('draws the files being added, each state with its buttons, and the limits as the station states them', () => {
    fill(staff('producer'));
    ls.space = ODD;
    const job = (o: object) => ({ id: 0, kind: 'track', file: { name: 'x', size: 1 }, name: 'x', size: 38 * MB, state: 'waiting', sent: 0, startedAt: 0, category: 'music', title: '', artist: '', naming: false, fromName: false, lacks: '', line: '', again: false, note: '', drops: 0, track: null, episode: null, opus: null, onOpus: false, opusProblem: '', view: null, reason: '', ...o });
    uploads.jobs = [
      job({ id: 1, name: 'harbour-road.flac', state: 'added', track: HARBOUR }),
      job({ id: 2, name: 'untitled take 3.wav', state: 'details', lacks: 'No title or artist in the file’s tags.', title: 'untitled take 3', fromName: true }),
      job({ id: 3, name: 'all-night-set.wav', state: 'refused', line: lib.refusedLine('too-long', { size: 688 * MB, space: ODD }) }),
      job({ id: 4, name: 'haul-away.flac', state: 'sending', sent: 23 * MB }),
      job({ id: 5, name: 'hogmanay-ceilidh-full-set.flac', state: 'checking', sent: 38 * MB }),
      job({ id: 6, name: 'after-hours.mp3', state: 'stopped', line: lib.ROW_LINE.stopped }),
      job({ id: 7, name: 'strip-the-willow-long-set.flac', state: 'lost', line: lib.lostLine(41 * MB) }),
      job({ id: 8, name: 'the-ferry-reel.flac' }),
    ] as never;
    const { body } = render(Library);
    expect(body).toContain('data-panel="library.upload"');
    expect(body).toContain('<b>1 of 8 added</b> · 1 needs details · 1 refused · 1 stopped · 1 lost the link');
    for (const w of ['ADDED', 'NEEDS DETAILS', 'REFUSED', 'SENDING', 'CHECKING', 'STOPPED', 'LINK LOST', 'WAITING']) expect(body, w).toContain(w);
    expect(body).toContain('Harbour Road · Firth Lights');
    expect(body).toContain('from the file’s name: check it');
    expect(body).toContain('Too long. This station takes tracks up to 90 minutes.');
    expect(body).toContain('aria-label="Sending haul-away.flac"');
    expect(body).toContain('aria-valuenow="61"');
    expect(body).toContain('aria-label="Stop sending haul-away.flac"');
    expect(body).toContain('aria-label="The station is checking hogmanay-ceilidh-full-set.flac"');
    expect(body).toContain('aria-label="Stop checking hogmanay-ceilidh-full-set.flac"');
    expect(body).toContain('The link to the station dropped after 41 MB. Nothing of it was kept.');
    expect(body).toContain('Stop all…');
    expect(body).not.toContain('>Done<');
    // Stop, never Cancel, for a file on its way.
    expect(body).not.toContain('Cancel');
  });

  const EP = {
    show: { slug: 'saturday-night', name: 'Saturday Night Kettle' },
    series: { number: 3 },
    episode: { number: 14, title: 'The Forth’s lost ferries', aired_at: Date.UTC(2026, 11, 5, 20) / 1000 },
    resolved: { show: 'Saturday Night Kettle' },
  } as unknown as WeekEpisode;
  const NOW = Date.UTC(2026, 11, 6, 14, 2);
  const panel = (given: PodcastView, me: Me = staff('producer')) => {
    Object.assign(account, { me, loaded: true });
    Object.assign(studio, { link: 'live', zone: ZONE, now: NOW });
    return render(PublishPanel, { props: { item: EP, zone: ZONE, now: NOW, given } }).body;
  };

  it('draws the Podcast panel for each state the station names', () => {
    let body = panel(VIEW);
    expect(body).toContain('data-panel="calendar.episode-publish"');
    expect(body).toContain('NOT PUBLISHED');
    expect(body).toContain('Publish as a podcast episode…');
    expect(body).toContain('role="status"');

    body = panel(PUBLISHED);
    expect(body).toContain('PUBLISHED');
    expect(body).toContain('MP3 · 1 h 58 min · 108 MB · with an Opus copy');
    expect(body).toContain('Published 6 Dec 2026 by Shona Campbell. In the feed and on the show’s page.');
    for (const b of ['Listen', 'Replace…', 'Unpublish…']) expect(body, b).toContain(b);

    const down = Date.UTC(2028, 11, 5, 20);
    body = panel({ ...PUBLISHED, caller_heard: true, comes_down_ms: down });
    expect(body).toContain('<b>A caller is heard.</b>');
    expect(body).toContain('<b>5 Dec 2028</b>');
    expect(body).not.toContain('COMES DOWN');
    body = panel({ ...PUBLISHED, caller_heard: true, comes_down_ms: NOW + 12 * DAY });
    expect(body).toContain('COMES DOWN 18 DEC');

    body = panel({ ...VIEW, state: 'held-back', keyed: true, refusal: { kind: 'keyed', error: 'Held back' } });
    expect(body).toContain('HELD BACK');
    expect(body).toContain('Nothing of a keyed show goes in a podcast feed or is served as a file.');
    expect(body).toContain('Who can listen');
    expect(body).not.toContain('Publish as a podcast episode…');

    body = panel({ ...PUBLISHED, state: 'held-back', keyed: true });
    expect(body).toContain('The file published on 6 Dec 2026 stays at the station and is served to nobody.');
    expect(body).toContain('Unpublish…');
    expect(body).not.toContain('Replace…');

    body = panel({ ...VIEW, state: 'taken-down', taken_down_ms: down, taken_down_reason: 'the time callers agreed to had ended' });
    expect(body).toContain('TAKEN DOWN');
    expect(body).toContain('Publish as a podcast episode…');

    body = panel({ ...VIEW, state: 'cannot-publish', callers_seen: 2, caller_days: 0, refusal: { kind: 'callers-not-kept', error: 'It cannot be published: 2 callers were on air, and callers at this station are told their call is kept only until the show ends.' } });
    expect(body).toContain('<b>It cannot be published:</b> 2 callers were on air');
    expect(body).not.toContain('Publish as a podcast episode…');
  });

  it('gives someone else’s presenter the state and Listen, and a way in to nobody else', () => {
    const body = panel({ ...PUBLISHED, may_change: false }, staff('presenter'));
    expect(body).toContain('Publishing is for this show’s presenter, a producer or an admin.');
    expect(body).toContain('Listen');
    expect(body).not.toContain('Replace…');
    expect(body).not.toContain('Unpublish…');
    expect(panel({ ...VIEW, may_change: false }, staff('presenter'))).not.toContain('Publish as a podcast episode…');
  });

  it('draws a file on its way in the panel, with Stop, and says it is not public yet', () => {
    Object.assign(account, { me: staff('producer'), loaded: true });
    uploads.jobs = [{ id: 1, kind: 'episode', file: { name: 'snk-s3e14-final.mp3', size: 648 * MB }, name: 'snk-s3e14-final.mp3', size: 648 * MB, state: 'sending', sent: 212 * MB, startedAt: NOW - 120_000, episode: { show: 'saturday-night', series: 3, episode: 14, caller: 'no', replace: false, limits: LIMITS }, opus: null, onOpus: false, opusProblem: '', view: null, reason: '', note: '' }] as never;
    let body = panel(VIEW);
    expect(body).toContain('SENDING');
    expect(body).toContain('aria-label="Sending snk-s3e14-final.mp3"');
    expect(body).toContain('212 of 648 MB');
    expect(body).toContain('<b>Not public yet.</b>');
    expect(body).toContain('aria-label="Stop sending snk-s3e14-final.mp3"');
    expect(body).not.toContain('Publish as a podcast episode…');
    // A file that did not arrive: an alert, and the status role is then left off.
    uploads.jobs = [{ ...(uploads.jobs[0] as object), state: 'lost', reason: 'the link to the station dropped after 212 MB.' }] as never;
    body = panel(VIEW);
    expect(body).toContain('The file did not arrive: the link to the station dropped after 212 MB. Nothing of it was kept and nothing was published.');
    expect(body).toContain('Try again…');
    expect(body).toContain('role="alert"');
    expect(body).not.toContain('role="status"');
  });

  const dialog = (view: PodcastView, replace = false) => render(PublishDialog, { props: { item: EP, zone: ZONE, view, replace, onclose: () => {}, onstarted: () => {} } }).body;

  it('draws the dialog with the episode, the station’s limits and the question about a caller', () => {
    let body = dialog(VIEW);
    expect(body).toContain('data-panel="calendar.episode-publish.file"');
    expect(body).toContain('Saturday Night Kettle · series 3, episode 14 · The Forth’s lost ferries · aired Sat 5 Dec 2026');
    expect(body).toContain('An MP3 or an M4A, up to 3 hours; an MP3 up to 700 MB, an M4A up to 200 MB.');
    expect(body).toContain('role="radiogroup"');
    expect(body).toContain('Is a caller heard in this file?');
    expect(body).toContain('Upload and publish');
    expect(body).toContain('A podcast can need its own permission for the music in it.');
    // Neither answer is chosen at first.
    expect(body).not.toContain('checked');

    body = dialog({ ...VIEW, limits: { max_seconds: 5400, max_mp3_bytes: 320 * MB, max_m4a_bytes: 320 * MB, max_opus_bytes: 90 * MB } });
    expect(body).toContain('An MP3 or an M4A, up to 90 minutes and 320 MB.');
    expect(body).toContain('up to 90 MB');

    body = dialog({ ...VIEW, callers_seen: 2 });
    expect(body).toContain('<b>2 callers were on air in this episode,</b> so it is treated as having a caller, even if you cut them out.');
    expect(body).toContain('5 December 2028');
    expect(body).not.toContain('role="radiogroup"');

    body = dialog({ ...VIEW, callers_seen: 2, caller_days: 0 });
    expect(body).toContain('<b>This cannot be published.</b>');
    expect(body).toMatch(/<button type="submit" class="btn primary" aria-disabled="true">Upload and publish<\/button>/);

    body = dialog({ ...VIEW, commercial_music: true });
    expect(body).toContain('<b>This show is marked as playing commercial music.</b>');
    expect(body).toContain('This is a reminder; it blocks nothing.');

    body = dialog(PUBLISHED, true);
    expect(body).toContain('Replace the published file');
    expect(body).toContain('The new file takes the place of the one published on 6 Dec 2026');
    expect(body).toContain('Is a caller heard in the new file?');
    expect(body).toContain('Upload and replace');
  });
});
