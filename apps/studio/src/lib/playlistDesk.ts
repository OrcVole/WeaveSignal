// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// The playlist on this window's desk (1.4; ADR-0304), and the changes a window makes to the
// lists: what `carts.playlist`, `desk.playlist` and the two dialogs read and send. The shapes
// and the rows' rules are packages/ui/playlist.ts; the keys are `playlistKey` (lib/actions.ts).
//
// One source for what a window shows. A live window shows the list `F8` plays now, which the
// station names in its view (`playlist.on_desk`): the show's own while that show has the air,
// else the station's. The row it draws as NEXT is the row it sends with Next. A preparing
// window plays nothing: it shows its own show's list and mark, from the listing, and sets
// them up for when the show takes the air.
import { type CartsView } from '../../../../packages/ui/carts.ts';
import { keepRows, listsOf, moveRow, rowsNow, runOf, type ListState, type ListedPlaylist, type OnDesk, type PlaylistCatalogue, type RowNow, type RowPlaying, type RowSave } from '../../../../packages/ui/playlist.ts';
import * as api from './api.ts';
import type { View } from './api.ts';
import { dur, hm } from './format.ts';
import { reloadPlaylists, say, takePlaylists } from './studio.svelte.ts';

export interface WindowDesk {
  /** This window drives the desk: the list is the one `F8` plays now. False: a preparing
   *  window, shown its own show's list, which plays nothing from here. */
  live: boolean;
  /** Whose desk it is on: a show, by its slug, or null for the station's. */
  owner: string | null;
  id: string;
  name: string;
  playThrough: boolean;
  state: ListState;
  /** The station's reason for HELD; '' otherwise. */
  held: string;
  next: string | null;
  playing: RowPlaying | null;
  /** The list with its rows, once the lists are read; null for the moment before. */
  list: ListedPlaylist | null;
  rows: RowNow[];
}

/** The playlist this window shows, or null: none is on its desk (or the station has none). */
export function windowDesk(view: View | null, cat: PlaylistCatalogue | null, preparing: boolean, show: string | null, now: number): WindowDesk | null {
  if (!view?.playlist) return null;
  const carts: CartsView | null = view.carts ?? null;
  if (!preparing) {
    const on: OnDesk | null = view.playlist.on_desk;
    return on ? deskOf(on, cat, carts, now) : null;
  }
  // A preparing window: its own show's desk. Without a show of its own there is none to set up.
  if (show === null) return null;
  const run = runOf(cat, show);
  const list = run ? (cat?.playlists.find((p) => p.id === run.playlist) ?? null) : null;
  if (!run || !list) return null;
  return {
    live: false,
    owner: show,
    id: list.id,
    name: list.name,
    playThrough: list.play_through,
    state: run.next === null && list.rows.length ? 'ended' : list.play_through ? 'plays_through' : 'waits_for_next',
    held: '',
    next: run.next,
    playing: null,
    list,
    rows: rowsNow(list, { next: run.next }, carts, now),
  };
}

/** A list on a desk as the station describes it (`OnDesk`), with its rows from the listing. */
function deskOf(on: OnDesk, cat: PlaylistCatalogue | null, carts: CartsView | null, now: number): WindowDesk {
  const list = cat?.playlists.find((p) => p.id === on.playlist) ?? null;
  return {
    live: true,
    owner: on.show ?? null,
    id: on.playlist,
    name: on.name,
    playThrough: on.play_through,
    state: on.state,
    held: on.held ?? '',
    next: on.next,
    playing: on.playing,
    list,
    rows: list ? rowsNow(list, on, carts, now) : [],
  };
}

/**
 * The rehearsed show's playlist at the rehearsal desk (1.4): the list the live desk would play
 * for that show, on a mark of the rehearsal's own, as the rehearsal's view carries it
 * (`playlist`, in the shape of the live view's `on_desk`). Its rows come from the lists read
 * for the rehearsed show; what is cued comes from the rehearsal desk's own sounding carts.
 * Null with no session, with no list on that show's desk or the station's, and at a station
 * whose rehearsal studio has no playlist (older than 1.4).
 */
export function rehearsalList(on: OnDesk | null | undefined, cat: PlaylistCatalogue | null, sounding: readonly { cart: string; cue: boolean }[], now: number): WindowDesk | null {
  if (!on) return null;
  const cued = sounding.filter((s) => s.cue).map((s) => ({ cart: s.cart, cue: true }));
  return deskOf(on, cat, { sounding: cued, missing: [] } as unknown as CartsView, now);
}

// ---- the words of a row ----

/** A row's time: left for the one that plays, the clock time a played row started, its length
 *  otherwise; a bed says loop. Durations round up, as on the wall (a 0.7 s sting reads 0:01). */
export function rowTime(r: RowNow): string {
  if (r.state === 'removed') return '';
  if (r.state === 'playing' || r.state === 'ending' || r.state === 'stopping') return r.leftMs === null ? 'loop' : `−${dur(r.leftMs + 999)}`;
  if (r.state === 'played' && r.startedMs !== null) return hm(r.startedMs);
  if (r.row.mode === 'bed') return 'loop';
  return r.row.duration_ms === null ? '' : dur(r.row.duration_ms + 999);
}

/** What a row says under its name, in the wall's own words. */
export function rowWord(r: RowNow): string {
  switch (r.state) {
    case 'removed':
      return 'Removed';
    case 'missing':
      return 'File missing';
    case 'playing':
      return r.row.mode === 'bed' ? 'Loop · playing' : 'Playing';
    case 'ending':
      return 'Ending';
    case 'stopping':
      return 'Fading';
    case 'cued':
      return 'Cue · in your headphones';
    default:
      return '';
  }
}

/** A row, for a screen reader: its place, its name, what it is doing, and the mark. */
export function rowAria(r: RowNow): string {
  const parts = [`${r.n}`, r.row.label];
  if (r.state === 'removed') parts.push('removed from the cart wall, passed over');
  else if (r.state === 'missing') parts.push('file missing, passed over');
  else if (r.state === 'playing' || r.state === 'ending') parts.push(r.leftMs === null ? 'looping' : `playing, ${dur(r.leftMs + 999)} left`);
  else if (r.state === 'stopping') parts.push('fading out');
  else if (r.state === 'cued') parts.push('cued, in your headphones');
  else if (r.state === 'played' && r.startedMs !== null) parts.push(`played at ${hm(r.startedMs)}`);
  else parts.push(r.row.mode === 'bed' ? 'a bed, loops until Next or Stop' : rowTime(r));
  if (r.next) parts.push('next, F8 plays it');
  return parts.filter(Boolean).join(', ');
}

/** The foot's two facts: `9 left · 31:20` and `ends about 15:04`. */
export function leftWords(left: { rows: number; ms: number; about: boolean }, now: number): { left: string; ends: string } {
  if (left.rows === 0 && left.ms === 0) return { left: 'Nothing left', ends: '' };
  const time = `${left.about ? 'about ' : ''}${dur(left.ms + 999)}`;
  return { left: `${left.rows} left · ${time}`, ends: `ends about ${hm(now + left.ms)}` };
}

// ---- changes ----

/** A list's save with nothing changed: what every change starts from. */
function saveOf(list: ListedPlaylist): { version: number; name: string; play_through: boolean; rows: RowSave[] } {
  return { version: list.version, name: list.name, play_through: list.play_through, rows: keepRows(list) };
}

/** Move a row up or down. */
export const moveListRow = (list: ListedPlaylist, index: number, by: -1 | 1) => api.savePlaylist(list.id, { ...saveOf(list), rows: moveRow(keepRows(list), index, by) });

/** Take a row out of the list; its cart stays on the wall. */
export const removeListRow = (list: ListedPlaylist, row: string) => api.savePlaylist(list.id, { ...saveOf(list), rows: keepRows(list).filter((r) => !('id' in r) || r.id !== row) });

/** Put carts at the end of the list, in the order given. */
export const addListCarts = (list: ListedPlaylist, carts: readonly string[]) => api.savePlaylist(list.id, { ...saveOf(list), rows: [...keepRows(list), ...carts.map((cart) => ({ cart }))] });

/** After each track: wait for Next, or play the next one. */
export const setPlayThrough = (list: ListedPlaylist, on: boolean) => api.savePlaylist(list.id, { ...saveOf(list), play_through: on });

export const renameList = (list: ListedPlaylist, name: string) => api.savePlaylist(list.id, { ...saveOf(list), name });

/** A name's problem before it is sent, or null. The station has the last word (a name in use). */
export function listNameProblem(name: string, others: readonly Pick<ListedPlaylist, 'name'>[]): string | null {
  const n = name.trim();
  if (!n) return 'Give the playlist a name.';
  if ([...n].length > 80) return 'A name is 80 characters at most.';
  if (others.some((o) => o.name.trim().toLowerCase() === n.toLowerCase())) return `There is a playlist called “${n}” here already.`;
  return null;
}

/** How long a list is, in words: `14 tracks · 52:10`, with "about" when a bed is among them. */
export function listLength(list: Pick<ListedPlaylist, 'rows'>): string {
  const n = list.rows.length;
  if (!n) return 'empty';
  let ms = 0;
  let about = false;
  for (const r of list.rows) {
    if (r.removed || r.duration_ms === null) continue;
    if (r.mode === 'bed') about = true;
    else ms += r.duration_ms;
  }
  return `${n} ${n === 1 ? 'track' : 'tracks'} · ${about ? 'about ' : ''}${dur(ms + 999)}`;
}

export { listsOf, runOf };

/** Send a change to the lists and keep what the station answers. A refusal is said in the
 *  station's own sentence; when someone else changed the list since this window read it (409)
 *  the lists are read again, so the window shows the newer one. */
export async function changeLists(p: Promise<PlaylistCatalogue>): Promise<boolean> {
  try {
    takePlaylists(await p);
    return true;
  } catch (e) {
    say('warning', 'Not done', e instanceof Error ? e.message : String(e), 9000);
    if ((e as { status?: number } | null)?.status === 409) void reloadPlaylists();
    return false;
  }
}
