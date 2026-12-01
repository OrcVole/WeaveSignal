// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// The DJ's playlist (1.4; ADR-0304): the control plane's shapes (crates/control `playlists.rs`,
// docs/openapi) and what a row and a list show now, kept out of the components so the tests can
// hold them. A playlist is a named, ordered list of rows; a row is a cart on the wall. One list
// is on the desk at a time, and one of its rows carries the mark NEXT, the row `F8` plays.
//
// The words borrow shapes the state vocabulary has (design system section 3) and add no colour:
// NEXT is accent and hollow, always with its key; REMOVED is EMPTY's dashed standby; WAITS FOR
// NEXT and ENDED are STANDBY's; PLAYS THROUGH is accent and hollow; HELD is warning and hollow,
// with the station's reason beside it. Never AUTO: that lamp means automation holds the air
// (ADR-0183), and a list that plays on by itself is not automation.

import { ENDING_MS, type CartMode, type CartsView } from './carts.ts';
import type { Chip } from './states.ts';

/** What a list on the desk is doing. */
export type ListState = 'waits_for_next' | 'plays_through' | 'held' | 'ended';

/** A row sounding (`OnDesk.playing`). */
export interface RowPlaying {
  row: string;
  cart: string;
  /** The desk's number for this play, as the wall's `sounding` carries it. */
  play: number;
  started_ms: number;
  /** When it ends; null for a bed, which loops until Next or Stop. */
  ends_ms: number | null;
  /** Fading out (300 ms). */
  stopping: boolean;
}

/** The list Next plays now, in the studio's view. */
export interface OnDesk {
  playlist: string;
  /** The show whose own list it is, by its slug; null for the station's. */
  show: string | null;
  name: string;
  play_through: boolean;
  state: ListState;
  /** The row Next plays (NEXT); null once the list has ended, or while it has no rows. */
  next: string | null;
  playing: RowPlaying | null;
  /** Why play-through stopped itself (HELD), in the station's sentence. */
  held: string | null;
  /** The rows that have played, each with when it last started. */
  played: { row: string; started_ms: number }[];
  /** The last start a list made: who pressed Next, or play-through. */
  last: { row: string; by: string; through: boolean; at_ms: number } | null;
  /** The rows the last start passed over (FILE MISSING or REMOVED). */
  skipped: string[];
}

/** The studio view's `playlist` (absent from a station older than 1.4). */
export interface PlaylistView {
  /** Moves whenever a list changes, or a cart it holds: read the lists again. */
  version: number;
  on_desk: OnDesk | null;
}

/** A row of a list, as `GET /api/v1/playlists` lists it. */
export interface ListedRow {
  /** The row's own id: a save names the rows it keeps by it, and the mark names it. */
  id: string;
  /** The cart it plays; null once that cart was taken off the wall. */
  cart: string | null;
  /** The cart's name; for a REMOVED row, the name it had. */
  label: string;
  /** The cart's second line (an artist, say). */
  detail: string;
  removed: boolean;
  missing: boolean;
  mode: CartMode | null;
  duration_ms: number | null;
}

export interface ListedPlaylist {
  id: string;
  show: string | null;
  name: string;
  play_through: boolean;
  /** Sent back with a save: a list changed since is refused (409). */
  version: number;
  changed_by: string;
  rows: ListedRow[];
}

/** An owner's desk: which of its lists is on it, and the mark. */
export interface ListedRun {
  show: string | null;
  playlist: string;
  next: string | null;
}

/** `GET /api/v1/playlists?show=`. */
export interface PlaylistCatalogue {
  version: number;
  show: string | null;
  /** The station's lists first, then the show's. */
  playlists: ListedPlaylist[];
  runs: ListedRun[];
  max_rows: number;
  max_lists: number;
}

/** A row in a save: one the list has (`id`), or a new one (`cart`). */
export type RowSave = { id: string } | { cart: string };

// ---- the words ----

/** The surface words of the playlist; none has a tooltip sentence of the state vocabulary's. */
export const PLAYLIST_CHIP = {
  next: { cls: 'hollow hollow-accent', glyph: 'g-next', glyphCls: 'g-accent', word: 'Next' },
  removed: { cls: 'hollow hollow-standby dashed', glyph: 'g-standby', glyphCls: '', word: 'Removed' },
  waits: { cls: 'hollow hollow-standby', glyph: 'g-standby', glyphCls: '', word: 'Waits for Next' },
  through: { cls: 'hollow hollow-accent', glyph: 'g-through', glyphCls: 'g-accent', word: 'Plays through' },
  held: { cls: 'hollow hollow-warning', glyph: 'g-hold', glyphCls: 'g-warning', word: 'Held' },
  ended: { cls: 'hollow hollow-standby', glyph: 'g-standby', glyphCls: '', word: 'Ended' },
} as const satisfies Record<string, Chip>;

/** The list's own word. */
export function listChip(state: ListState): Chip {
  return state === 'plays_through' ? PLAYLIST_CHIP.through : state === 'held' ? PLAYLIST_CHIP.held : state === 'ended' ? PLAYLIST_CHIP.ended : PLAYLIST_CHIP.waits;
}

/** What each word means, for its tooltip and the docs. */
export const LIST_WHY: Record<ListState, string> = {
  waits_for_next: 'Each track waits for Next (F8).',
  plays_through: 'When a track runs out, the next one starts by itself. Stop (F9) ends that.',
  held: 'The list stopped itself and waits for Next (F8).',
  ended: 'The last track has played. Nothing starts again by itself.',
};

/** The station's reason for HELD without its leading word, which the chip already says, as a
 *  sentence of its own. */
export function heldWhy(held: string | null | undefined): string {
  const why = (held ?? '').replace(/^\s*held\s*:\s*/i, '').trim();
  return why ? why[0].toUpperCase() + why.slice(1) : '';
}

// ---- a row now ----

export type RowState = 'removed' | 'missing' | 'played' | 'playing' | 'ending' | 'stopping' | 'cued' | 'idle';

export interface RowNow {
  row: ListedRow;
  /** Its place in the list, from 1. */
  n: number;
  state: RowState;
  /** The row Next plays, and so the one drawn as NEXT: the row with the station's mark, or,
   *  when that row cannot play (FILE MISSING or REMOVED), the first after it that can. */
  next: boolean;
  /** This row carries the station's mark, which goes with a press as the row expected. It is
   *  the NEXT row unless it cannot play: then Next passes over it. */
  mark: boolean;
  /** Time left of this pass; null for a bed, or a row that is not sounding. */
  leftMs: number | null;
  /** When it last started, for a row that has played. */
  startedMs: number | null;
  /** The last start passed over it (FILE MISSING or REMOVED). */
  skipped: boolean;
}

/** Whether Next can play a row: its cart is on the wall and its file is there. */
export function playable(row: Pick<ListedRow, 'cart' | 'removed' | 'missing'>, carts?: Pick<CartsView, 'missing'> | null): boolean {
  return !row.removed && !row.missing && row.cart !== null && !(carts?.missing.includes(row.cart) ?? false);
}

/**
 * Every row of a list as it stands. `desk` is the list on the desk when it is this list (a live
 * window), or only its mark (a preparing window, which reads its own show's run): a row is
 * playing only when the station says the list started it. A cart fired by its own key is not
 * the list's, so a row whose cart sounds that way is not marked playing; a row cued with ⇧F8
 * is, from the wall's own record of the cue.
 */
export function rowsNow(list: Pick<ListedPlaylist, 'rows'>, desk: Pick<OnDesk, 'next'> & Partial<Pick<OnDesk, 'playing' | 'played' | 'skipped'>>, carts: CartsView | null, now: number): RowNow[] {
  const played = new Map((desk.played ?? []).map((p) => [p.row, p.started_ms]));
  const cued = new Set((carts?.sounding ?? []).filter((s) => s.cue).map((s) => s.cart));
  // Next passes over rows that cannot play: the NEXT row is the first from the mark that can.
  const from = list.rows.findIndex((r) => r.id === desk.next);
  const plays = from < 0 ? null : (list.rows.slice(from).find((r) => playable(r, carts))?.id ?? null);
  return list.rows.map((row, i) => {
    const base = { row, n: i + 1, next: plays === row.id, mark: desk.next === row.id, leftMs: null as number | null, startedMs: played.get(row.id) ?? null, skipped: desk.skipped?.includes(row.id) ?? false };
    const p = desk.playing?.row === row.id ? desk.playing : null;
    if (p) {
      if (p.ends_ms === null) return { ...base, state: p.stopping ? 'stopping' : 'playing', startedMs: p.started_ms };
      const left = Math.max(0, p.ends_ms - now);
      return { ...base, state: p.stopping ? 'stopping' : left < ENDING_MS ? 'ending' : 'playing', leftMs: left, startedMs: p.started_ms };
    }
    if (row.removed || row.cart === null) return { ...base, state: 'removed' };
    if (!playable(row, carts)) return { ...base, state: 'missing' };
    if (base.next && cued.has(row.cart)) return { ...base, state: 'cued' };
    if (base.startedMs !== null) return { ...base, state: 'played' };
    return { ...base, state: 'idle' };
  });
}

// ---- what is left ----

export interface ListLeft {
  /** Rows from the mark to the end that can play, the playing row not counted. */
  rows: number;
  /** Their lengths added, with what is left of the playing row. A bed counts as nothing. */
  ms: number;
  /** A bed is among them (it loops until Next), or a row has no length: the figure is "about". */
  about: boolean;
  /** Rows from the mark on that cannot play (FILE MISSING or REMOVED). */
  cannot: number;
}

/** What is left of the list from the mark, and of the row that plays. */
export function listLeft(rows: readonly RowNow[]): ListLeft {
  const at = rows.findIndex((r) => r.mark);
  const playing = rows.find((r) => r.state === 'playing' || r.state === 'ending');
  const ahead = at < 0 ? [] : rows.slice(at);
  let ms = playing?.leftMs ?? 0;
  let about = !!playing && playing.leftMs === null;
  let count = 0;
  let cannot = 0;
  for (const r of ahead) {
    if (r.state === 'removed' || r.state === 'missing') {
      cannot += 1;
      continue;
    }
    count += 1;
    if (r.row.mode === 'bed' || r.row.duration_ms === null) about = true;
    else ms += r.row.duration_ms;
  }
  return { rows: count, ms, about, cannot };
}

/** Where the mark is, as "5 of 14": the playing row, else the NEXT row, else the end. */
export function placeOf(rows: readonly RowNow[]): { at: number; of: number } {
  const p = rows.find((r) => r.state === 'playing' || r.state === 'ending' || r.state === 'stopping') ?? rows.find((r) => r.next);
  return { at: p ? p.n : rows.length, of: rows.length };
}

// ---- changing a list ----

/** The rows of a save that keeps every row in its order. */
export const keepRows = (list: Pick<ListedPlaylist, 'rows'>): RowSave[] => list.rows.map((r) => ({ id: r.id }));

/** The rows with one moved up (`by` −1) or down (+1); unchanged at an end. */
export function moveRow(rows: readonly RowSave[], index: number, by: -1 | 1): RowSave[] {
  const to = index + by;
  if (index < 0 || index >= rows.length || to < 0 || to >= rows.length) return [...rows];
  const out = [...rows];
  [out[index], out[to]] = [out[to], out[index]];
  return out;
}

/** The lists of one owner (`null`: the station's), in the order the station gives them. */
export function listsOf(cat: Pick<PlaylistCatalogue, 'playlists'> | null, show: string | null): ListedPlaylist[] {
  return (cat?.playlists ?? []).filter((p) => (p.show ?? null) === show);
}

/** An owner's run: which of its lists is on its desk, and the mark. */
export function runOf(cat: Pick<PlaylistCatalogue, 'runs'> | null, show: string | null): ListedRun | null {
  return cat?.runs.find((r) => (r.show ?? null) === show) ?? null;
}
