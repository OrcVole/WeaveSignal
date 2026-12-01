// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
//
// A stand-in station with playlists (1.4; ADR-0304), for the studio's screens: Kettle FM as
// tests/hosts has it, with a cart wall and the routes of crates/control `playlists.rs` and the
// playlist words of `POST /api/v1/carts/commands`, answered as docs/openapi describes them
// (shapes, refusals and their sentences from `reference/playlists.md`). A check of the screens,
// not of the station: nothing here proves the control plane. Not part of the product.
//
// People and shows are tests/hosts' (the Tartan National Names list): Finlay Grant's Steeped is
// on air at 14:31. Firth Lights, Rùnach and the Leith Shanty Collective are acts, as in the
// design note.
import { HostStation } from '../hosts/station.mjs';

let ids = 0;
const id = (p) => `${p}-${String(++ids).padStart(4, '0')}`;

export class PlaylistStation extends HostStation {
  constructor(o = {}) {
    super({ nowMinutes: 14 * 60 + 31, role: 'producer', step: 'solo', ...o });
    /** `false`: a station older than 1.4, whose view has no `playlist` and which has no routes. */
    this.playlistsOn = o.playlists !== false;
    this.t0 = Date.now();
    this.base = this.now;
    this.banks = [
      { number: 1, name: 'Steeped set', colour_slot: 3, show: 'steeped' },
      { number: 2, name: 'Stings', colour_slot: 2, show: null },
    ];
    this.carts = [];
    const cart = (bank, slot, label, detail, mode, seconds, show, missing = false) => {
      const c = { id: id('cart'), bank, slot, label, detail, mode, file: missing ? null : `${label}.opus`, duration_ms: Math.round(seconds * 1000), gain_db: 0, loudness_lufs: -16, true_peak_dbtp: -1, ramp_ms: null, origin: '', licence: '', missing, show, playlists: 0 };
      this.carts.push(c);
      return c;
    };
    this.c = {
      ident: cart(1, 1, 'Steeped ident', '', 'one_shot', 6.4, 'steeped'),
      sting: cart(1, 2, 'Sting', '', 'sweeper', 3.2, 'steeped'),
      low: cart(1, 3, 'Low Tide', 'Firth Lights', 'one_shot', 252, 'steeped'),
      salt: cart(1, 4, 'Salt Road', 'Rùnach', 'one_shot', 221, 'steeped'),
      haul: cart(1, 5, 'Haul Away', 'the Leith Shanty Collective', 'one_shot', 220, 'steeped'),
      bed: cart(1, 6, 'Back-anno bed', '', 'bed', 45, 'steeped'),
      reel: cart(1, 7, 'Harbour Reel', 'Rùnach', 'one_shot', 302, 'steeped'),
      close: cart(1, 8, 'Show close', '', 'one_shot', 12, 'steeped', true),
      long: cart(1, 9, 'The Lighthouse Keeper’s Daughter Comes Home', 'the Leith Shanty Collective', 'one_shot', 334, 'steeped'),
      top: cart(2, 1, 'Top of hour ID', '', 'one_shot', 8.6, null),
      news: cart(2, 2, 'News sting', '', 'sweeper', 4.1, null),
      weather: cart(2, 3, 'Weather bed', '', 'bed', 60, null),
    };
    this.cartsVersion = 3;
    this.lists = [];
    this.runs = [];
    this.plVersion = 10;
    /** What the list on the desk is doing (kept in memory, as the control plane keeps it). */
    this.playing = null;
    this.played = new Map();
    this.held = new Map();
    this.last = null;
    this.skipped = [];
    this.sounding = [];
    this.play = 100;
    /** `rehearsal: true`: the station has a rehearsal studio with Steeped's rehearsal open in it
     *  (crates/control `rehearsal.rs` and `rehearsal/playlist.rs`): three people, and the
     *  rehearsed show's playlist on a mark of the rehearsal's own. */
    this.rehearsalOn = !!o.rehearsal;
    this.rmark = null;
    this.rsounding = [];
    /** Refuse the next save as changed by someone else (409). */
    this.staleNext = false;
    /** Every request that changes something, for the driver's checks. */
    this.sent = [];
    const c = this.c;
    const friday = this.makeList('Friday set', 'steeped', [c.top, c.sting, c.low, c.ident, c.salt, c.haul, c.ident, c.bed, c.reel, c.close, c.top, c.long, c.reel, c.ident]);
    friday.rows[12] = { ...friday.rows[12], cart: null, label: 'Old jingle 2019', detail: '', removed: true };
    this.friday = friday;
    this.makeList('Late talk beds', 'steeped', [c.bed, c.sting, c.bed]);
    this.makeList('Station idents', null, [c.top, c.news, c.top, c.weather]);
    this.makeList('Empty for now', null, []);
  }

  stationNow() {
    return this.base * 1000 + (Date.now() - this.t0);
  }

  makeList(name, show, carts) {
    const l = { id: id('list'), show, name, play_through: false, version: 1, changed_by: 'Finlay Grant', rows: carts.map((c) => ({ id: id('row'), cart: c.id })) };
    this.lists.push(l);
    return l;
  }

  cartOf(cid) {
    return this.carts.find((c) => c.id === cid) ?? null;
  }

  /** A row as the listing shows it. */
  listed(row) {
    if (row.removed) return { id: row.id, cart: null, label: row.label, detail: '', removed: true, missing: false, mode: null, duration_ms: null };
    const c = this.cartOf(row.cart);
    return { id: row.id, cart: c.id, label: c.label, detail: c.detail, removed: false, missing: c.missing, mode: c.mode, duration_ms: c.duration_ms };
  }

  catalogue(show) {
    return {
      version: this.plVersion,
      show: show ?? null,
      playlists: this.lists.filter((l) => l.show === null || l.show === show).sort((a, b) => (a.show === null ? 0 : 1) - (b.show === null ? 0 : 1)).map((l) => ({ ...l, rows: l.rows.map((r) => this.listed(r)) })),
      runs: this.runs.filter((r) => r.show === null || r.show === show).map((r) => ({ ...r })),
      max_rows: 200,
      max_lists: 20,
    };
  }

  cartCatalogue(show) {
    const uses = (cid) => this.lists.reduce((n, l) => n + (l.rows.some((r) => r.cart === cid) ? 1 : 0), 0);
    return {
      version: this.cartsVersion,
      show: show ?? null,
      banks: this.banks.filter((b) => b.show === null || b.show === show),
      carts: this.carts.filter((c) => c.show === null || c.show === show).map((c) => ({ ...c, playlists: uses(c.id) })),
      loudness_lufs: -16,
      max_upload_mb: 64,
      max_seconds: 600,
    };
  }

  /** The show the step comes from: the one on air. */
  airShow() {
    return super.studioView().step?.show?.slug ?? null;
  }

  /** The run Next plays: the on-air show's own if it has one on the desk, else the station's. */
  deskRun() {
    const show = this.airShow();
    return this.runs.find((r) => r.show === show && show !== null) ?? this.runs.find((r) => r.show === null) ?? null;
  }

  onDesk() {
    const run = this.deskRun();
    if (!run) return null;
    const l = this.lists.find((x) => x.id === run.playlist);
    if (!l) return null;
    const held = this.held.get(run.show ?? '') ?? null;
    const playing = this.playing && l.rows.some((r) => r.id === this.playing.row) ? this.playing : null;
    return {
      playlist: l.id,
      show: l.show,
      name: l.name,
      play_through: l.play_through,
      state: held ? 'held' : run.next === null && l.rows.length ? 'ended' : l.play_through ? 'plays_through' : 'waits_for_next',
      next: run.next,
      playing,
      held,
      played: l.rows.filter((r) => this.played.has(r.id)).map((r) => ({ row: r.id, started_ms: this.played.get(r.id) })),
      last: this.last,
      skipped: this.skipped,
    };
  }

  studioView() {
    this.now = this.base + Math.floor((Date.now() - this.t0) / 1000);
    const v = super.studioView();
    v.now_ms = this.stationNow();
    v.carts = { version: this.cartsVersion, desk: true, desk_error: null, sounding: this.sounding.map((s) => ({ ...s })), ducked: false, mic_open: false, missing: this.carts.filter((c) => c.missing).map((c) => c.id), importing: null };
    if (this.playlistsOn) v.playlist = { version: this.plVersion, on_desk: this.onDesk() };
    return v;
  }

  // ---- the rehearsal studio ----

  /** The list the live desk would play for the rehearsed show: its own on its desk, else the station's. */
  rehearsalRun() {
    return this.runs.find((r) => r.show === 'steeped') ?? this.runs.find((r) => r.show === null) ?? null;
  }

  /** The rehearsal's own mark: it starts where the live mark stands, and the live one never follows it. */
  rehearsalMark() {
    const run = this.rehearsalRun();
    if (!run) return (this.rmark = null);
    if (!this.rmark || this.rmark.playlist !== run.playlist) this.rmark = { playlist: run.playlist, next: run.next, playing: null, played: new Map() };
    return this.rmark;
  }

  rehearsalView() {
    const person = (identity, name, over = {}) => ({ identity, name, role: 'guest', on: true, mute: false, cue: false, talk: false, talk_to: null, present: true, linked: true, lufs: -21.5, ...over });
    const m = this.rehearsalMark();
    const l = m ? this.lists.find((x) => x.id === m.playlist) : null;
    return {
      enabled: true,
      desk: { linked: true, error: null },
      session: { id: '7c1b1d5e-5b7a-4d0e-9a55-2f6f1d3c9a01', show: 'steeped', show_name: 'Steeped', opened_by: 'Finlay', opened_at_ms: this.stationNow() - 22 * 60_000 },
      people: [person('presenter-finlay', 'Finlay Grant', { role: 'presenter', lufs: -19.8 }), person('guest-gregor', 'Gregor Stewart', { mute: true }), person('guest-kirsty', 'Kirsty Wilson', { on: false, lufs: -27.1 })],
      carts_sounding: this.rsounding.map((x) => ({ ...x })),
      max_people: 6,
      window: null,
      may_run: true,
      playlist: l ? { playlist: l.id, show: l.show, name: l.name, play_through: l.play_through, state: m.next === null && l.rows.length ? 'ended' : 'waits_for_next', next: m.next, playing: m.playing, held: null, played: [...m.played].map(([row, started_ms]) => ({ row, started_ms })), last: null, skipped: [] } : null,
      playlist_words: l ? 'In rehearsal the list waits for Next.' : null,
    };
  }

  /** The playlist's words of the rehearsal's commands: the rehearsal's own mark, never the live one. */
  rehearsalCommand(c) {
    const m = this.rehearsalMark();
    const l = m ? this.lists.find((x) => x.id === m.playlist) : null;
    const now = this.stationNow();
    if (c?.op === 'playlist_stop') {
      if (m?.playing) m.playing = null;
      this.rsounding = this.rsounding.filter((x) => x.cue);
      return [200, this.rehearsalView()];
    }
    if (c?.op !== 'playlist_next' && c?.op !== 'playlist_cue') return [200, this.rehearsalView()];
    if (!m || !l) return [409, { error: 'No playlist is on the desk.' }];
    if (m.next === null) return [409, { error: 'The list has ended.' }];
    if (c.op === 'playlist_next' && c.expect && c.expect !== m.next) return [409, { error: 'Someone already pressed Next in the rehearsal.' }];
    let at = l.rows.findIndex((r) => r.id === m.next);
    while (at < l.rows.length && (l.rows[at].removed || this.cartOf(l.rows[at].cart)?.missing)) at += 1;
    if (at >= l.rows.length) return [409, { error: 'No track from the mark on can play.' }];
    const row = l.rows[at];
    const cart = this.cartOf(row.cart);
    const sound = (cue) => ({ cart: cart.id, label: cart.label, mode: cart.mode, cue, elapsed_ms: 0, remaining_ms: cart.mode === 'bed' ? null : cart.duration_ms, loop: cart.mode === 'bed', stopping: false });
    if (c.op === 'playlist_cue') {
      // Taking it out of the cue takes every cued cart at the rehearsal desk out with it.
      this.rsounding = this.rsounding.some((x) => x.cue && x.cart === cart.id) ? this.rsounding.filter((x) => !x.cue) : [...this.rsounding, sound(true)];
      return [200, this.rehearsalView()];
    }
    m.playing = { row: row.id, cart: cart.id, play: ++this.play, started_ms: now, ends_ms: cart.mode === 'bed' ? null : now + cart.duration_ms, stopping: false };
    m.played.set(row.id, now);
    m.next = l.rows[at + 1]?.id ?? null;
    this.rsounding = [...this.rsounding.filter((x) => x.cue), sound(false)];
    return [200, this.rehearsalView()];
  }

  // ---- what a test sets up ----

  /** Put a list on its owner's desk with the mark on row `n` (from 1; 0: ended). */
  putOnDesk(list, n = 1) {
    this.runs = this.runs.filter((r) => r.show !== list.show);
    this.runs.push({ show: list.show, playlist: list.id, next: n ? (list.rows[n - 1]?.id ?? null) : null });
    this.plVersion += 1;
  }

  /** Row `n` of a list is playing with `leftS` left, started by Next or by play-through. */
  playRow(list, n, leftS, { by = 'Finlay Grant', through = false } = {}) {
    const row = list.rows[n - 1];
    const c = this.cartOf(row.cart);
    const now = this.stationNow();
    const started = c.mode === 'bed' ? now - 20_000 : now - (c.duration_ms - leftS * 1000);
    const play = ++this.play;
    this.playing = { row: row.id, cart: c.id, play, started_ms: started, ends_ms: c.mode === 'bed' ? null : now + leftS * 1000, stopping: false };
    this.sounding = [{ cart: c.id, label: c.label, pool: c.mode === 'bed' ? 'bed' : 'shot', player: 0, mode: c.mode, cue: false, play, started_ms: started, ends_ms: this.playing.ends_ms, stopping: false, seq: play }];
    this.played.set(row.id, started);
    this.last = { row: row.id, by: through ? '' : by, through, at_ms: started };
  }

  /** Rows of a list marked as played, each `minutesAgo` before now. */
  markPlayed(list, ns, minutesAgo) {
    ns.forEach((n, i) => this.played.set(list.rows[n - 1].id, this.stationNow() - minutesAgo[i] * 60_000));
  }

  // ---- the routes ----

  handle(method, path, body) {
    const url = new URL(path, 'http://x');
    const p = url.pathname;
    const me = this.me();
    if (p === '/api/v1/carts' && method === 'GET') return [200, this.cartCatalogue(url.searchParams.get('show'))];
    if (p === '/api/v1/carts/commands' && method === 'POST') {
      this.sent.push({ method, path: p, body });
      if (me.preparing) return [409, { error: 'This window is preparing a show, so it cannot change what is on air. Switch it to Live first.' }];
      return this.command(body);
    }
    if (this.rehearsalOn && p === '/api/v1/rehearsal' && method === 'GET') return [200, this.rehearsalView()];
    if (this.rehearsalOn && p === '/api/v1/rehearsal/commands' && method === 'POST') {
      this.sent.push({ method, path: p, body });
      return this.rehearsalCommand(body);
    }
    if (!p.startsWith('/api/v1/playlists')) return super.handle(method, path, body);
    if (!this.playlistsOn) return [404, { error: 'not found' }];
    if (method === 'GET' && p === '/api/v1/playlists') return [200, this.catalogue(url.searchParams.get('show'))];
    this.sent.push({ method, path: p + url.search, body });
    if (method === 'POST' && p === '/api/v1/playlists') {
      const show = body?.show ?? null;
      const name = String(body?.name ?? '').trim();
      if (!name) return [422, { error: 'A playlist needs a name.', field: 'name' }];
      if (this.lists.some((l) => l.show === show && l.name.toLowerCase() === name.toLowerCase())) return [409, { error: `There is already a playlist called “${name}” here.`, field: 'name' }];
      const l = this.makeList(name, show, []);
      l.changed_by = me.account.name;
      this.plVersion += 1;
      return [201, { id: l.id, catalogue: this.catalogue(show) }];
    }
    if (method === 'PUT' && p === '/api/v1/playlists/run') {
      const show = body?.show ?? null;
      if (me.preparing && (show === null || show === this.airShow())) return [409, { error: 'This window is preparing a show, so it cannot change the playlist on the desk. Switch it to Live first.' }];
      const prev = this.runs.find((r) => r.show === show) ?? null;
      this.runs = this.runs.filter((r) => r.show !== show);
      if (body?.playlist) {
        const l = this.lists.find((x) => x.id === body.playlist && x.show === show);
        if (!l) return [404, { error: 'There is no such playlist.' }];
        // The mark: Next from here, the first row (a restart, or a list new to the desk), or where it was.
        const next = body.next ?? (body.restart || prev?.playlist !== l.id ? (l.rows[0]?.id ?? null) : prev.next);
        if (body.restart) for (const r of l.rows) this.played.delete(r.id);
        this.runs.push({ show, playlist: l.id, next });
      }
      this.held.delete(show ?? '');
      this.plVersion += 1;
      return [200, this.catalogue(show)];
    }
    const m = /^\/api\/v1\/playlists\/([^/]+)$/.exec(p);
    const l = m ? this.lists.find((x) => x.id === decodeURIComponent(m[1])) : null;
    if (!l) return [404, { error: 'There is no such playlist.' }];
    const version = method === 'DELETE' ? Number(url.searchParams.get('version')) : body?.version;
    if (this.staleNext || version !== l.version) {
      this.staleNext = false;
      l.version += 1;
      l.changed_by = 'Shona Campbell';
      this.plVersion += 1;
      return [409, { error: 'Shona Campbell changed this playlist since this window read it.' }];
    }
    if (method === 'DELETE') {
      this.lists = this.lists.filter((x) => x !== l);
      this.runs = this.runs.filter((r) => r.playlist !== l.id);
      this.plVersion += 1;
      return [200, this.catalogue(l.show)];
    }
    if (method === 'PUT') {
      const rows = [];
      for (const r of body.rows ?? []) {
        if (r.id) {
          const have = l.rows.find((x) => x.id === r.id);
          if (!have) return [422, { error: 'A row of another list cannot be saved here.', field: 'rows' }];
          rows.push(have);
        } else {
          const c = this.cartOf(r.cart);
          if (!c) return [422, { error: 'That cart is not on the wall.', field: 'rows' }];
          if (l.show === null && c.show !== null) return [422, { error: 'A station playlist holds the station’s carts only.', field: 'rows' }];
          rows.push({ id: id('row'), cart: c.id });
        }
      }
      // The mark follows the list: a NEXT row taken out passes to the row after it.
      for (const run of this.runs.filter((x) => x.playlist === l.id)) {
        if (run.next && !rows.some((r) => r.id === run.next)) {
          const at = l.rows.findIndex((r) => r.id === run.next);
          run.next = l.rows.slice(at + 1).find((r) => rows.includes(r))?.id ?? null;
        } else if (run.next === null && rows.length > l.rows.length) run.next = rows[l.rows.length].id;
      }
      Object.assign(l, { name: String(body.name).trim(), play_through: !!body.play_through, rows, version: l.version + 1, changed_by: me.account.name });
      this.plVersion += 1;
      return [200, this.catalogue(l.show)];
    }
    return [405, { error: 'no such method' }];
  }

  /** The playlist's words of the carts' commands (the other words answer the view as it is). */
  command(c) {
    const run = this.deskRun();
    const l = run ? this.lists.find((x) => x.id === run.playlist) : null;
    const now = this.stationNow();
    if (c?.op === 'playlist_stop') {
      if (this.playing) {
        this.playing = { ...this.playing, stopping: true };
        this.sounding = [];
        setTimeout(() => (this.playing = null), 300);
      }
      return [200, this.studioView()];
    }
    if (c?.op !== 'playlist_next' && c?.op !== 'playlist_cue') return [200, this.studioView()];
    if (!run || !l) return [409, { error: 'No playlist is on the desk.' }];
    if (run.next === null) return [409, { error: 'The list has ended.' }];
    if (c.op === 'playlist_next' && c.expect && c.expect !== run.next) {
      const name = this.playing ? this.cartOf(this.playing.cart).label : 'A track';
      return [409, { error: `Shona Campbell already pressed Next: ${name} is playing.` }];
    }
    // Rows that cannot play are passed over; the first that can is the one.
    const from = l.rows.findIndex((r) => r.id === run.next);
    const skipped = [];
    let at = from;
    while (at < l.rows.length && (l.rows[at].removed || this.cartOf(l.rows[at].cart)?.missing)) skipped.push(l.rows[at++].id);
    if (at >= l.rows.length) return [409, { error: 'No track from the mark on can play: their sounds are missing or their carts were removed.' }];
    const row = l.rows[at];
    const cart = this.cartOf(row.cart);
    if (c.op === 'playlist_cue') {
      const cued = this.sounding.find((s) => s.cue && s.cart === cart.id);
      this.sounding = cued ? this.sounding.filter((s) => s !== cued) : [...this.sounding, { cart: cart.id, label: cart.label, pool: 'shot', player: 1, mode: cart.mode, cue: true, play: ++this.play, started_ms: now, ends_ms: cart.mode === 'bed' ? null : now + cart.duration_ms, stopping: false, seq: this.play }];
      return [200, this.studioView()];
    }
    const play = ++this.play;
    this.playing = { row: row.id, cart: cart.id, play, started_ms: now, ends_ms: cart.mode === 'bed' ? null : now + cart.duration_ms, stopping: false };
    this.sounding = [{ cart: cart.id, label: cart.label, pool: cart.mode === 'bed' ? 'bed' : 'shot', player: 0, mode: cart.mode, cue: false, play, started_ms: now, ends_ms: this.playing.ends_ms, stopping: false, seq: play }];
    this.played.set(row.id, now);
    this.last = { row: row.id, by: this.me().account.name, through: false, at_ms: now };
    this.skipped = skipped;
    run.next = l.rows[at + 1]?.id ?? null;
    this.held.delete(run.show ?? '');
    return [200, this.studioView()];
  }
}
