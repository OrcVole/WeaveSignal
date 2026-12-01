// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// The sandbox's playlists (1.4; ADR-0304): the control plane's playlist routes and the three
// words of the carts' commands, answered in the page as the real station answers them
// (crates/control `playlists.rs`; docs/reference/playlists.md), so "Try the desk" has a
// playlist to put on the desk and play. Kept apart from the station's simulation, which lends
// it the cart players (`Wall`): a row is a cart, fired and faded as its own key fires it.
//
// What it leaves out, and a real station does: the show's slot (the sandbox's show is on air
// for as long as the page is open, so play-through never meets its end), a desk that restarts,
// and a second person. Nothing here is sent anywhere, and a reload starts again.
import type { Catalogue, Sounding } from '../../../../packages/ui/carts.ts';
import type { ListState, ListedPlaylist, ListedRow, OnDesk, PlaylistCatalogue, PlaylistView, RowSave } from '../../../../packages/ui/playlist.ts';

/** A refusal, with the status the station gives it. */
export class PlaylistRefusal extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}

/** What the playlists need of the station's simulation. */
export interface Wall {
  catalogue: Catalogue;
  /** The show on air, by its slug. */
  show: string;
  /** Who presses the keys, by name. */
  by: string;
  sounding(): Sounding[];
  /** Start a cart on air, or in the cue; answers its play. */
  fire(cart: string, cue: boolean, now: number): Sounding;
  /** Fade a play out. */
  stop(s: Sounding, now: number): void;
}

interface Row {
  id: string;
  cart: string | null;
  /** The cart's name when it was added: what a REMOVED row keeps. */
  label: string;
}
interface List {
  id: string;
  show: string | null;
  name: string;
  play_through: boolean;
  version: number;
  changed_by: string;
  rows: Row[];
}
interface Run {
  show: string | null;
  playlist: string;
  next: string | null;
}

export const MAX_ROWS = 200;
export const MAX_LISTS = 20;

export class SandboxPlaylists {
  lists: List[] = [];
  runs: Run[] = [];
  version = 1;
  private seq = 0;
  /** The row the list started that sounds: its play, and whether a stop was asked of it. */
  private playing: { row: string; cart: string; play: number; started_ms: number; stopped: boolean } | null = null;
  private played = new Map<string, number>();
  private held = new Map<string, string>();
  private last: OnDesk['last'] = null;
  private skipped: string[] = [];

  constructor(private readonly wall: Wall) {}

  private id(kind: string): string {
    return `${kind}-${(++this.seq).toString(36).padStart(4, '0')}`;
  }

  /** A list made by the page itself (the demo's sample), with rows for carts by id. */
  seed(name: string, show: string | null, carts: readonly string[], playThrough = false): List {
    const l: List = { id: this.id('pl'), show, name, play_through: playThrough, version: 1, changed_by: '', rows: [] };
    for (const c of carts) {
      const cart = this.wall.catalogue.carts.find((x) => x.id === c);
      if (cart) l.rows.push({ id: this.id('row'), cart: cart.id, label: cart.label });
    }
    this.lists.push(l);
    this.version += 1;
    return l;
  }

  private listed(r: Row): ListedRow {
    const c = r.cart ? this.wall.catalogue.carts.find((x) => x.id === r.cart) : null;
    if (!c) return { id: r.id, cart: null, label: r.label, detail: '', removed: true, missing: false, mode: null, duration_ms: null };
    return { id: r.id, cart: c.id, label: c.label, detail: c.detail, removed: false, missing: c.missing || !c.file, mode: c.mode, duration_ms: c.duration_ms };
  }
  private playable(r: Row): boolean {
    const l = this.listed(r);
    return !l.removed && !l.missing;
  }

  catalogueFor(show: string | null): PlaylistCatalogue {
    const mine = (x: { show: string | null }) => x.show === null || x.show === show;
    const lists: ListedPlaylist[] = this.lists
      .filter(mine)
      .sort((a, b) => (a.show === null ? 0 : 1) - (b.show === null ? 0 : 1))
      .map((l) => ({ id: l.id, show: l.show, name: l.name, play_through: l.play_through, version: l.version, changed_by: l.changed_by, rows: l.rows.map((r) => this.listed(r)) }));
    return { version: this.version, show, playlists: lists, runs: this.runs.filter(mine).map((r) => ({ ...r })), max_rows: MAX_ROWS, max_lists: MAX_LISTS };
  }

  /** How many lists hold a cart, for the removal's question. */
  uses(cart: string): number {
    return this.lists.filter((l) => l.rows.some((r) => r.cart === cart)).length;
  }

  /** The run Next plays: the show on air's own if it has one on the desk, else the station's. */
  private deskRun(): Run | null {
    return this.runs.find((r) => r.show === this.wall.show) ?? this.runs.find((r) => r.show === null) ?? null;
  }

  view(now: number): PlaylistView {
    this.follow(now);
    const run = this.deskRun();
    const l = run ? this.lists.find((x) => x.id === run.playlist) : null;
    if (!run || !l) return { version: this.version, on_desk: null };
    const held = this.held.get(run.show ?? '') ?? null;
    const p = this.playing && l.rows.some((r) => r.id === this.playing?.row) ? this.playing : null;
    const s = p ? (this.wall.sounding().find((x) => x.play === p.play) ?? null) : null;
    const state: ListState = held ? 'held' : run.next === null && l.rows.length ? 'ended' : l.play_through ? 'plays_through' : 'waits_for_next';
    return {
      version: this.version,
      on_desk: {
        playlist: l.id,
        show: l.show,
        name: l.name,
        play_through: l.play_through,
        state,
        next: run.next,
        playing: p && s ? { row: p.row, cart: p.cart, play: p.play, started_ms: p.started_ms, ends_ms: s.stopping ? s.ends_ms : s.mode === 'bed' ? null : s.ends_ms, stopping: s.stopping } : null,
        held,
        played: l.rows.filter((r) => this.played.has(r.id)).map((r) => ({ row: r.id, started_ms: this.played.get(r.id) ?? 0 })),
        last: this.last,
        skipped: this.skipped,
      },
    };
  }

  // ---- the lists ----

  make(body: { name?: unknown; show?: unknown }, by: string): { id: string; catalogue: PlaylistCatalogue } {
    const show = typeof body.show === 'string' && body.show ? body.show : null;
    const name = typeof body.name === 'string' ? body.name.trim() : '';
    if (!name) throw new PlaylistRefusal(422, 'A playlist needs a name.');
    if (this.lists.filter((l) => l.show === show).length >= MAX_LISTS) throw new PlaylistRefusal(409, `An owner has ${MAX_LISTS} playlists at most.`);
    if (this.lists.some((l) => l.show === show && l.name.toLowerCase() === name.toLowerCase())) throw new PlaylistRefusal(409, `There is already a playlist called “${name}” here.`);
    const l: List = { id: this.id('pl'), show, name, play_through: false, version: 1, changed_by: by, rows: [] };
    this.lists.push(l);
    this.version += 1;
    return { id: l.id, catalogue: this.catalogueFor(show) };
  }

  private at(id: string, version: unknown): List {
    const l = this.lists.find((x) => x.id === id);
    if (!l) throw new PlaylistRefusal(404, 'There is no such playlist.');
    if (version !== l.version) throw new PlaylistRefusal(409, `${l.changed_by || 'Someone'} changed this playlist since this window read it.`);
    return l;
  }

  save(id: string, body: { version?: unknown; name?: unknown; play_through?: unknown; rows?: unknown }, by: string): PlaylistCatalogue {
    const l = this.at(id, body.version);
    const name = typeof body.name === 'string' ? body.name.trim() : '';
    if (!name) throw new PlaylistRefusal(422, 'A playlist needs a name.');
    if (this.lists.some((x) => x !== l && x.show === l.show && x.name.toLowerCase() === name.toLowerCase())) throw new PlaylistRefusal(409, `There is already a playlist called “${name}” here.`);
    const asked = Array.isArray(body.rows) ? (body.rows as RowSave[]) : [];
    if (asked.length > MAX_ROWS) throw new PlaylistRefusal(422, `A playlist holds ${MAX_ROWS} tracks at most.`);
    const rows: Row[] = [];
    for (const r of asked) {
      if ('id' in r) {
        const have = l.rows.find((x) => x.id === r.id);
        if (!have || rows.includes(have)) throw new PlaylistRefusal(422, 'A row of another list, or a row named twice, cannot be saved here.');
        rows.push(have);
      } else {
        const c = this.wall.catalogue.carts.find((x) => x.id === r.cart);
        if (!c) throw new PlaylistRefusal(422, 'That cart is not on the wall.');
        if (l.show === null && (c.show ?? null) !== null) throw new PlaylistRefusal(422, 'A station playlist holds the station’s carts only.');
        if (l.show !== null && (c.show ?? null) !== null && c.show !== l.show) throw new PlaylistRefusal(422, 'A show’s playlist holds its own carts and the station’s.');
        rows.push({ id: this.id('row'), cart: c.id, label: c.label });
      }
    }
    // The mark follows the list: a NEXT row taken out passes it to the row after; rows put at
    // the end of a list that has ended become NEXT.
    for (const run of this.runs.filter((x) => x.playlist === l.id)) {
      if (run.next !== null && !rows.some((r) => r.id === run.next)) {
        const from = l.rows.findIndex((r) => r.id === run.next);
        run.next = l.rows.slice(from + 1).find((r) => rows.includes(r))?.id ?? null;
      } else if (run.next === null && rows.length > l.rows.length) run.next = rows.find((r) => !l.rows.includes(r))?.id ?? null;
    }
    Object.assign(l, { name, play_through: body.play_through === true, rows, version: l.version + 1, changed_by: by });
    this.version += 1;
    return this.catalogueFor(l.show);
  }

  remove(id: string, version: number): PlaylistCatalogue {
    const l = this.at(id, version);
    this.lists = this.lists.filter((x) => x !== l);
    this.runs = this.runs.filter((r) => r.playlist !== l.id);
    this.version += 1;
    return this.catalogueFor(l.show);
  }

  /** Put a list on its owner's desk, move the mark, or take the owner's list off. Nothing starts. */
  run(body: { show?: unknown; playlist?: unknown; next?: unknown; restart?: unknown }): PlaylistCatalogue {
    const show = typeof body.show === 'string' && body.show ? body.show : null;
    const prev = this.runs.find((r) => r.show === show) ?? null;
    this.runs = this.runs.filter((r) => r.show !== show);
    if (typeof body.playlist === 'string') {
      const l = this.lists.find((x) => x.id === body.playlist && x.show === show);
      if (!l) throw new PlaylistRefusal(404, 'There is no such playlist.');
      let next: string | null = l.rows[0]?.id ?? null;
      if (typeof body.next === 'string') {
        if (!l.rows.some((r) => r.id === body.next)) throw new PlaylistRefusal(422, 'That row is not in this list.');
        next = body.next;
      } else if (body.restart === true) for (const r of l.rows) this.played.delete(r.id);
      else if (prev?.playlist === l.id) next = prev.next;
      this.runs.push({ show, playlist: l.id, next });
    }
    this.held.delete(show ?? '');
    this.version += 1;
    return this.catalogueFor(show);
  }

  // ---- Next, Stop and Cue ----

  /** The first row from the mark that can play, with the rows passed over on the way. */
  private fromMark(l: List, run: Run): { row: Row | null; at: number; skipped: string[] } {
    const skipped: string[] = [];
    let at = l.rows.findIndex((r) => r.id === run.next);
    while (at >= 0 && at < l.rows.length && !this.playable(l.rows[at])) {
      skipped.push(l.rows[at].id);
      at += 1;
    }
    return { row: at >= 0 ? (l.rows[at] ?? null) : null, at, skipped };
  }

  private onDesk(): { run: Run; l: List } {
    const run = this.deskRun();
    const l = run ? this.lists.find((x) => x.id === run.playlist) : null;
    if (!run || !l) throw new PlaylistRefusal(409, 'No playlist is on the desk.');
    return { run, l };
  }

  /** `F8`. `expect` is the row the window shows as NEXT; `through` a start by play-through. */
  next(expect: string | null, now: number, through = false): void {
    this.follow(now);
    const { run, l } = this.onDesk();
    if (run.next === null) throw new PlaylistRefusal(409, 'The list has ended.');
    if (expect !== null && expect !== run.next) throw new PlaylistRefusal(409, `${this.last?.by || 'Someone'} already pressed Next.`);
    const { row, at, skipped } = this.fromMark(l, run);
    if (!row || !row.cart) throw new PlaylistRefusal(409, 'No track from the mark on can play: their sounds are missing, or their carts were removed.');
    // The row of the list that sounds fades as the new one starts; the same cart twice running
    // is stopped and started again from the top.
    const sounding = this.wall.sounding();
    for (const s of sounding.filter((x) => !x.cue && !x.stopping && (x.play === this.playing?.play || x.cart === row.cart))) this.wall.stop(s, now);
    const s = this.wall.fire(row.cart, false, now);
    this.playing = { row: row.id, cart: row.cart, play: s.play, started_ms: now, stopped: false };
    this.played.set(row.id, now);
    this.last = { row: row.id, by: through ? '' : this.wall.by, through, at_ms: now };
    this.skipped = skipped;
    run.next = l.rows[at + 1]?.id ?? null;
    this.held.delete(run.show ?? '');
  }

  /** `F9`: fade the row the list started. The mark stays; nothing follows it. */
  stop(now: number): void {
    this.follow(now);
    if (!this.playing) return;
    this.playing.stopped = true;
    const s = this.wall.sounding().find((x) => x.play === this.playing?.play && !x.stopping);
    if (s) this.wall.stop(s, now);
  }

  /** `⇧F8`: cue the NEXT row, or take it out of the cue. The mark does not move. */
  cue(now: number): void {
    const { run, l } = this.onDesk();
    if (run.next === null) throw new PlaylistRefusal(409, 'The list has ended.');
    const { row } = this.fromMark(l, run);
    if (!row || !row.cart) throw new PlaylistRefusal(409, 'No track from the mark on can play: their sounds are missing, or their carts were removed.');
    const cued = this.wall.sounding().find((x) => x.cue && x.cart === row.cart && !x.stopping);
    if (cued) this.wall.stop(cued, now);
    else this.wall.fire(row.cart, true, now);
  }

  /** A stop asked of the list's row by anything else (its own key, Stop last, Fade all): it
   *  ends as stopped, so nothing follows it. */
  stoppedBy(play: number): void {
    if (this.playing?.play === play) this.playing.stopped = true;
  }

  /** Follow the row the list started: when it has run out, and only then, play-through starts
   *  the next. Never after a stop. Called on every tick and before every answer. */
  follow(now: number): void {
    const p = this.playing;
    if (!p) return;
    const s = this.wall.sounding().find((x) => x.play === p.play);
    if (s) {
      if (s.stopping) p.stopped = true;
      return;
    }
    this.playing = null;
    if (p.stopped) return;
    const run = this.deskRun();
    const l = run ? this.lists.find((x) => x.id === run.playlist) : null;
    if (!run || !l || !l.play_through || !l.rows.some((r) => r.id === p.row) || run.next === null || this.held.has(run.show ?? '')) return;
    try {
      this.next(null, now, true);
    } catch (e) {
      // After anything unexpected the list holds: it never skips ahead by itself.
      this.held.set(run.show ?? '', `HELD: ${e instanceof Error ? e.message : 'the next track did not start'}`);
    }
  }
}
