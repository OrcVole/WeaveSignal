// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// The Library tab's state (1.5; lib/library.ts has the rules and the words): the list as the
// station answers it, with its search, filters and sort; the track whose page is open; the
// space; and what plays between shows. The list is the station's: the studio keeps a page of it
// and asks again when anything changes.

import { sandboxed } from './api.ts';
import * as lib from './library.ts';
import type { UnreadyWords } from './library.ts';
import * as api from './libraryApi.ts';
import type { BetweenShows, LengthFilter, LoudnessFilter, PlayingFilter, Space, Track, TrackPatch, TrackSort } from './libraryApi.ts';
import { onStationChange } from './reset.ts';
import { stationNow, studio } from './studio.svelte.ts';
import { spaceKnown, spaceSource } from './uploads.svelte.ts';

const freshUi = () => ({
  /** What the keymap asked for: counted, so the tab acts on each press once. */
  add: 0,
  search: 0,
  up: 0,
  down: 0,
  open: 0,
  listen: 0,
  /** Esc asked to close the track's page. */
  close: 0,
});
/** The keymap's presses on the Library tab. */
export const libraryUi = $state(freshUi());

const fresh = () => ({
  /** `loading`, `ok`, or why the whole screen is refused. */
  ready: 'loading' as 'loading' | 'ok' | UnreadyWords,
  tracks: [] as Track[],
  matching: 0,
  all: 0,
  allMs: 0,
  switchedOff: 0,
  /** The library's level; null until read. */
  lufs: null as number | null,
  filter: { q: '', category: '', length: '' as LengthFilter, loudness: '' as LoudnessFilter, playing: '' as PlayingFilter },
  sort: 'title' as TrackSort,
  loadingMore: false,
  /** When the list was last read, for the line an offline window shows. */
  readAt: 0,
  /** The track whose page is open, and the track itself when the list's page does not hold it. */
  selected: null as string | null,
  one: null as Track | null,
  /** The page's words differ from the station's: nothing closes over them. */
  dirty: false,
  blocked: false,
  space: null as Space | null,
  between: null as BetweenShows | null,
  betweenProblem: '',
  /** After a batch: `12 tracks added to music.` */
  note: null as { text: string; unplayed: string | null } | null,
  /** Whether this station has the library at all: null until asked. */
  speaks: null as boolean | null,
});

export const ls = $state(fresh());

onStationChange('library', () => {
  Object.assign(libraryUi, freshUi());
  Object.assign(ls, fresh());
});

const queryOf = () => ({ ...ls.filter, sort: ls.sort });
export const filtered = (): boolean => !!(ls.filter.q.trim() || ls.filter.category || ls.filter.length || ls.filter.loudness || ls.filter.playing);

let asked = 0;

function take(list: api.TrackList): void {
  ls.matching = list.matching;
  ls.all = list.all;
  ls.allMs = list.all_ms;
  ls.switchedOff = list.switched_off;
  ls.lufs = list.library_lufs;
  ls.readAt = stationNow();
}

/** The space, as the footer shows it; null when the station did not say. */
export async function refreshSpace(): Promise<Space | null> {
  try {
    ls.space = await api.space();
  } catch {
    ls.space = null;
  }
  spaceKnown(ls.space);
  return ls.space;
}
spaceSource(refreshSpace);

/** What plays between shows. A refusal is said in the panel, in the station's words. */
export async function refreshBetween(): Promise<void> {
  try {
    ls.between = await api.betweenShows();
    ls.betweenProblem = '';
  } catch (e) {
    ls.betweenProblem = lib.actProblem(e);
  }
}

/** The list from its top, with the space and what plays between shows. A refusal of the list
 *  is a refusal of the screen, said in words (lib/library.ts `unreadyOf`). */
export async function refreshLibrary(): Promise<void> {
  const mine = ++asked;
  try {
    const list = await api.listTracks({ ...queryOf(), limit: lib.PAGE });
    if (mine !== asked) return;
    ls.tracks = list.tracks;
    take(list);
    ls.ready = 'ok';
    ls.speaks = true;
    void refreshSpace();
    void refreshBetween();
    if (ls.selected && !ls.tracks.some((t) => t.id === ls.selected) && ls.one?.id !== ls.selected) closeTrack(true);
  } catch (e) {
    if (mine !== asked) return;
    // An offline window keeps the list it has; the band says how old it is.
    if (ls.ready === 'ok' && studio.link !== 'live') return;
    ls.ready = lib.unreadyOf(e, studio.stationVersion);
    if (typeof ls.ready !== 'string' && ls.ready.kind === 'older') ls.speaks = false;
  }
}

export async function moreTracks(): Promise<void> {
  if (ls.loadingMore || ls.tracks.length >= ls.matching) return;
  ls.loadingMore = true;
  try {
    const list = await api.listTracks({ ...queryOf(), limit: lib.PAGE, offset: ls.tracks.length });
    const have = new Set(ls.tracks.map((t) => t.id));
    ls.tracks = [...ls.tracks, ...list.tracks.filter((t) => !have.has(t.id))];
    take(list);
  } catch {
    // The list as it is stays; Show more can be pressed again.
  } finally {
    ls.loadingMore = false;
  }
}

/** The track whose page is open. */
export function selectedTrack(): Track | null {
  if (!ls.selected) return null;
  return ls.tracks.find((t) => t.id === ls.selected) ?? (ls.one?.id === ls.selected ? ls.one : null);
}

/** Open a track's page. With changes not saved on the open page nothing closes: the page says
 *  so, and the answer is false. */
export function openTrack(t: Track): boolean {
  if (ls.selected === t.id) return true;
  if (ls.dirty) {
    ls.blocked = true;
    return false;
  }
  ls.selected = t.id;
  ls.one = t;
  ls.blocked = false;
  return true;
}

/** Close the page; never over changes not saved, unless `force` (the track is gone). */
export function closeTrack(force = false): boolean {
  if (ls.dirty && !force) {
    ls.blocked = true;
    return false;
  }
  ls.selected = null;
  ls.one = null;
  ls.dirty = false;
  ls.blocked = false;
  return true;
}

/** A track as the station just answered it: in the list's place and the page's. */
function took(t: Track): void {
  const old = ls.tracks.find((x) => x.id === t.id);
  const kept = { ...t, planned_uses: t.planned_uses ?? old?.planned_uses ?? ls.one?.planned_uses };
  ls.tracks = ls.tracks.map((x) => (x.id === t.id ? kept : x));
  if (ls.selected === t.id) ls.one = kept;
}

/** Change a track: its words, its category, or whether it plays. Throws the refusal, in words. */
export async function changeTrack(id: string, patch: TrackPatch): Promise<void> {
  try {
    const out = await api.changeTrack(id, patch);
    took(out.track);
    if (patch.enabled !== undefined || patch.category !== undefined) {
      // What plays changed: the totals, the categories and the plan are the station's to say.
      void refreshLibrary();
    }
  } catch (e) {
    throw new Error(lib.actProblem(e));
  }
}

export async function deleteTrack(id: string): Promise<void> {
  try {
    await api.deleteTrack(id);
  } catch (e) {
    throw new Error(lib.actProblem(e));
  }
  ls.tracks = ls.tracks.filter((t) => t.id !== id);
  if (ls.selected === id) closeTrack(true);
  void refreshLibrary();
}

/** Save what plays between shows. Throws the station's sentence when it refuses. */
export async function saveBetween(categories: string[], replace = false): Promise<void> {
  try {
    ls.between = await api.saveBetweenShows(categories, replace);
    ls.betweenProblem = '';
  } catch (e) {
    throw new Error(lib.actProblem(e));
  }
}

/** Whether this station has the library and publishing (1.5), found by asking for the route,
 *  not by reading a version: a station older than 1.5 answers 404. Null: not known (no answer). */
export async function speaks15(): Promise<boolean | null> {
  if (sandboxed()) return false;
  if (ls.speaks !== null) return ls.speaks;
  try {
    await api.space();
    ls.speaks = true;
  } catch (e) {
    const status = (e as { status?: number }).status;
    if (status === 404 || status === 405) ls.speaks = false;
    else if (status !== undefined && status !== 0) ls.speaks = true;
  }
  return ls.speaks;
}

/** The categories the station has, for the selects: from Play between shows' list. */
export const categories = (): { name: string; tracks: number }[] => (ls.between?.categories ?? []).map((c) => ({ name: c.name, tracks: c.tracks }));
