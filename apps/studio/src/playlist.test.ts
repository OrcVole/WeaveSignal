// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// The DJ's playlist in the studio app (1.4; ADR-0304; design note 1-4-dj-playlist.md). Held here:
// what each row and the list say now; that a live window draws the list F8 plays and sends the
// row it shows as NEXT, and a preparing window draws its own show's and plays nothing; the three
// keys on every tab, never from a text field or behind a dialog, never to the live desk from the
// rehearsal desk; what the keys say when there is nothing to act on, a station older than 1.4
// included; the words (never AUTO, HELD once, NEXT only in the playlist's own panels and with
// its key); and the panels under their registered names. The routes' shapes are checked against
// the station's own description.
import { render } from 'svelte/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import openapi from '../../../docs/openapi/weavesignal-v1.json';
import type { CartsView } from '../../../packages/ui/carts.ts';
import { KeyEngine, TABS, type Action } from '../../../packages/ui/keymap.ts';
import { PANELS } from '../../../packages/ui/panels.ts';
import { LIST_WHY, PLAYLIST_CHIP, heldWhy, keepRows, listChip, listLeft, listsOf, moveRow, placeOf, rowsNow, runOf, type ListedPlaylist, type OnDesk, type PlaylistCatalogue } from '../../../packages/ui/playlist.ts';
import { STATE_TIPS } from '../../../packages/ui/states.ts';
import CartWall from './carts/CartWall.svelte';
import DeskB from './desk/DeskB.svelte';
import { account } from './lib/account.svelte.ts';
import { PLAYLIST_SAYS, run } from './lib/actions.ts';
import * as api from './lib/api.ts';
import type { Me, View } from './lib/api.ts';
import { leftWords, listLength, listNameProblem, rowAria, rowTime, rowWord, windowDesk } from './lib/playlistDesk.ts';
import { changesAir } from './lib/prepare.ts';
import { prepare } from './lib/prepare.svelte.ts';
import { routeKey } from './lib/rehearsalDesk.ts';
import { gate, NO_SHOW } from './lib/steps.ts';
import { studio } from './lib/studio.svelte.ts';

vi.mock('./lib/api.ts', async (orig) => ({ ...(await orig<typeof api>()), carts: vi.fn() }));

const NOW = Date.UTC(2026, 10, 20, 14, 31, 7);
const row = (id: string, label: string, o: Partial<ListedPlaylist['rows'][number]> = {}) => ({ id, cart: `c-${id}`, label, detail: '', removed: false, missing: false, mode: 'one_shot' as const, duration_ms: 220_000, ...o });
/** Friday set, as the design note draws it: fourteen rows would be long; these seven hold every kind. */
const FRIDAY: ListedPlaylist = {
  id: 'pl-friday',
  show: 'steeped',
  name: 'Friday set',
  play_through: true,
  version: 4,
  changed_by: 'Finlay Grant',
  rows: [
    row('r1', 'Low Tide', { detail: 'Firth Lights', duration_ms: 252_000 }),
    row('r2', 'Steeped ident', { duration_ms: 6_400 }),
    row('r3', 'Salt Road', { detail: 'Rùnach', duration_ms: 221_000 }),
    row('r4', 'Haul Away', { detail: 'the Leith Shanty Collective', duration_ms: 220_000 }),
    row('r5', 'Back-anno bed', { mode: 'bed', duration_ms: 45_000 }),
    row('r6', 'Show close', { missing: true, duration_ms: 12_000 }),
    row('r7', 'Old jingle 2019', { cart: null, removed: true, mode: null, duration_ms: null }),
  ],
};
const STATION_LIST: ListedPlaylist = { id: 'pl-idents', show: null, name: 'Station idents', play_through: false, version: 1, changed_by: '', rows: [row('s1', 'Top of hour ID', { duration_ms: 8_600 })] };
const CAT: PlaylistCatalogue = { version: 9, show: 'steeped', playlists: [STATION_LIST, FRIDAY], runs: [{ show: 'steeped', playlist: 'pl-friday', next: 'r4' }], max_rows: 200, max_lists: 20 };
const ON: OnDesk = {
  playlist: 'pl-friday',
  show: 'steeped',
  name: 'Friday set',
  play_through: true,
  state: 'plays_through',
  next: 'r4',
  playing: { row: 'r3', cart: 'c-r3', play: 41, started_ms: NOW - 149_000, ends_ms: NOW + 72_000, stopping: false },
  held: null,
  played: [
    { row: 'r1', started_ms: NOW - 600_000 },
    { row: 'r2', started_ms: NOW - 300_000 },
    { row: 'r3', started_ms: NOW - 149_000 },
  ],
  last: { row: 'r3', by: '', through: true, at_ms: NOW - 149_000 },
  skipped: [],
};
const CARTS: CartsView = { version: 3, desk: true, desk_error: null, sounding: [], ducked: false, mic_open: false, missing: [], importing: null };
const STEP = { ...NO_SHOW, step: 'solo' as const, show: { slug: 'steeped', name: 'Steeped' }, on_air: true, may_change: true };

/** A station older than 1.4: its view has no `playlist`. */
const OLDER = 'older';
function view(on: OnDesk | null | typeof OLDER = ON): View {
  return {
    station: 'Kettle FM',
    now_ms: NOW,
    show: { title: 'Steeped', rundown: [] },
    desk: { reachable: true, error: null, playout: { connected: true, for_ms: 14_000 } },
    seats: { presenter: 'finlay', screener: null, presenter_name: 'Finlay Grant', screener_name: '' },
    sources: [],
    callers: [],
    desk_taking_callers: false,
    chat: { slow: false, hold_new: false, links_trusted: true, accounts_only: false, min_age_24h: false, influx: false, influx_since_ms: null, held: 0, open_reports: 0 },
    notices: [],
    carts: CARTS,
    listener_delay: { ms: 15_000, measured: false },
    step: STEP,
    audience: { listeners: 214, edges: false },
    ...(on === OLDER ? {} : { playlist: { version: 9, on_desk: on } }),
  } as View;
}
const STAFF = (preparing: boolean): Me => ({ kind: 'staff', role: 'producer', account: { id: 'a-shona', username: 'shona', name: 'Shona Campbell', role: 'producer', disabled_ms: null, created_ms: 1, has_email: false }, preparing }) as Me;
const noteNow = (): { title: string; message: string } | null => studio.note;
const text = (html: string) => html.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ').trim();
/** One panel's markup, from the end of its own opening tag to the next panel's. */
function part(body: string, name: string): string {
  const at = body.indexOf(`data-panel="${name}"`);
  expect(at, name).toBeGreaterThan(-1);
  const next = body.indexOf('data-panel="', at + 1);
  return body.slice(body.indexOf('>', at) + 1, next < 0 ? undefined : next);
}

beforeEach(() => {
  Object.assign(studio, { view: view(), playlists: CAT, playlistDialog: null, cartShow: 'steeped', catalogue: null, note: null, tab: 'carts', deskStudio: 'live', settings: false, now: NOW, skew: 0, showAll: false });
  account.me = STAFF(false);
  prepare.nudgedAt = 0;
  vi.mocked(api.carts).mockReset();
  vi.mocked(api.carts).mockImplementation(async () => studio.view as View);
});

describe('a row, now', () => {
  const rows = rowsNow(FRIDAY, ON, CARTS, NOW);

  it('says what each row is doing: played, playing with its time left, NEXT, a bed, FILE MISSING, REMOVED', () => {
    expect(rows.map((r) => r.state)).toEqual(['played', 'played', 'playing', 'idle', 'idle', 'missing', 'removed']);
    expect(rows.map((r) => r.next)).toEqual([false, false, false, true, false, false, false]);
    expect(rows[2].leftMs).toBe(72_000);
    expect(rowTime(rows[2])).toBe('−1:12');
    expect(rowTime(rows[3])).toBe('3:40');
    expect(rowTime(rows[4])).toBe('loop');
    expect(rowTime(rows[6])).toBe('');
    expect(rowTime(rows[0])).toMatch(/^\d\d:\d\d$/); // the time it started
    expect(rows.map(rowWord)).toEqual(['', '', 'Playing', '', '', 'File missing', 'Removed']);
    expect(rowAria(rows[2])).toBe('3, Salt Road, playing, 1:12 left');
    expect(rowAria(rows[3])).toBe('4, Haul Away, 3:40, next, F8 plays it');
    expect(rowAria(rows[6])).toBe('7, Old jingle 2019, removed from the cart wall, passed over');
  });

  it('says ENDING under five seconds, fading while it stops, and loop for a bed that plays', () => {
    const on = (p: Partial<NonNullable<OnDesk['playing']>>) => rowsNow(FRIDAY, { ...ON, playing: { ...ON.playing!, ...p } }, CARTS, NOW);
    expect(on({ ends_ms: NOW + 4_000 })[2].state).toBe('ending');
    expect(on({ stopping: true })[2].state).toBe('stopping');
    const bed = rowsNow(FRIDAY, { ...ON, next: 'r6', playing: { row: 'r5', cart: 'c-r5', play: 44, started_ms: NOW - 20_000, ends_ms: null, stopping: false } }, CARTS, NOW)[4];
    expect([bed.state, bed.leftMs, rowTime(bed), rowWord(bed)]).toEqual(['playing', null, 'loop', 'Loop · playing']);
  });

  it('does not call a row playing because its cart was fired by its own key: that is not the list’s', () => {
    const own: CartsView = { ...CARTS, sounding: [{ cart: 'c-r4', pool: 'shot', player: 0, mode: 'one_shot', cue: false, play: 50, started_ms: NOW - 1000, ends_ms: NOW + 219_000, stopping: false, seq: 1 }] };
    const r = rowsNow(FRIDAY, { ...ON, playing: null }, own, NOW);
    expect(r[3].state).toBe('idle');
    // ⇧F8 cues the NEXT row: the wall's own record of the cue says so.
    const cued: CartsView = { ...CARTS, sounding: [{ ...own.sounding[0], cue: true }] };
    expect(rowsNow(FRIDAY, { ...ON, playing: null }, cued, NOW)[3].state).toBe('cued');
  });

  it('counts what is left from the mark, says "about" when a bed is among it, and where the list is', () => {
    const left = listLeft(rows);
    // Left of Salt Road, then Haul Away; the bed counts as nothing; two rows ahead cannot play.
    expect(left).toEqual({ rows: 2, ms: 72_000 + 220_000, about: true, cannot: 2 });
    expect(leftWords(left, NOW)).toEqual({ left: '2 left · about 4:52', ends: expect.stringMatching(/^ends about \d\d:\d\d$/) });
    expect(placeOf(rows)).toEqual({ at: 3, of: 7 });
    expect(leftWords({ rows: 0, ms: 0, about: false }, NOW)).toEqual({ left: 'Nothing left', ends: '' });
    expect(listLength(FRIDAY)).toBe('7 tracks · about 11:52');
    expect(listLength({ rows: [] })).toBe('empty');
  });

  it('draws NEXT on the row F8 will play: the first from the mark that can', () => {
    // The mark is on a row whose sound is gone: Next passes over it, so NEXT is not drawn there.
    const r = rowsNow({ rows: [FRIDAY.rows[2], FRIDAY.rows[5], FRIDAY.rows[6], FRIDAY.rows[3]] }, { next: 'r6' }, CARTS, NOW);
    expect(r.map((x) => [x.row.id, x.mark, x.next])).toEqual([['r3', false, false], ['r6', true, false], ['r7', false, false], ['r4', false, true]]);
    expect(listLeft(r)).toMatchObject({ rows: 1, cannot: 2 });
    // Nothing from the mark on can play: no row is NEXT.
    expect(rowsNow({ rows: [FRIDAY.rows[5], FRIDAY.rows[6]] }, { next: 'r6' }, CARTS, NOW).some((x) => x.next)).toBe(false);
    // The usual case: the mark and NEXT are the same row.
    expect(rows.filter((x) => x.mark).map((x) => x.row.id)).toEqual(rows.filter((x) => x.next).map((x) => x.row.id));
  });

  it('marks the rows the last start passed over, and reads a file that goes missing from the view at once', () => {
    expect(rowsNow(FRIDAY, { ...ON, skipped: ['r6'] }, CARTS, NOW)[5].skipped).toBe(true);
    expect(rowsNow(FRIDAY, { ...ON, playing: null }, { ...CARTS, missing: ['c-r4'] }, NOW)[3].state).toBe('missing');
  });
});

describe('changing a list', () => {
  it('moves a row by one and stops at the ends; a save names the rows it keeps by their ids', () => {
    const rows = keepRows(FRIDAY);
    expect(rows[0]).toEqual({ id: 'r1' });
    expect(moveRow(rows, 0, 1).map((r) => ('id' in r ? r.id : '')).slice(0, 3)).toEqual(['r2', 'r1', 'r3']);
    expect(moveRow(rows, 0, -1)).toEqual(rows);
    expect(moveRow(rows, 6, 1)).toEqual(rows);
  });

  it('says what is wrong with a name before it is sent', () => {
    expect(listNameProblem('  ', [])).toBe('Give the playlist a name.');
    expect(listNameProblem('friday SET', [FRIDAY])).toBe('There is a playlist called “friday SET” here already.');
    expect(listNameProblem('x'.repeat(81), [])).toBe('A name is 80 characters at most.');
    expect(listNameProblem('Sunday slow set', [FRIDAY])).toBeNull();
  });

  it('lists an owner’s lists and its run', () => {
    expect(listsOf(CAT, 'steeped').map((l) => l.name)).toEqual(['Friday set']);
    expect(listsOf(CAT, null).map((l) => l.name)).toEqual(['Station idents']);
    expect(runOf(CAT, 'steeped')?.next).toBe('r4');
    expect(runOf(CAT, null)).toBeNull();
  });
});

describe('the list a window shows', () => {
  it('a live window: the list F8 plays, from the view, with its rows from the listing', () => {
    const d = windowDesk(view(), CAT, false, 'steeped', NOW)!;
    expect([d.live, d.owner, d.id, d.name, d.state, d.next]).toEqual([true, 'steeped', 'pl-friday', 'Friday set', 'plays_through', 'r4']);
    expect(d.rows.find((r) => r.next)?.row.id).toBe(ON.next);
    // The lists are a moment behind the view: the head is drawn, the rows wait.
    expect(windowDesk(view(), null, false, 'steeped', NOW)).toMatchObject({ name: 'Friday set', list: null, rows: [] });
    expect(windowDesk(view(null), CAT, false, 'steeped', NOW)).toBeNull();
  });

  it('a preparing window: its own show’s list and mark, playing nothing, whatever is on air', () => {
    const air: OnDesk = { ...ON, playlist: 'pl-idents', show: null, name: 'Station idents', next: 's1', playing: null, played: [] };
    const d = windowDesk(view(air), CAT, true, 'steeped', NOW)!;
    expect([d.live, d.owner, d.name, d.next, d.playing]).toEqual([false, 'steeped', 'Friday set', 'r4', null]);
    expect(d.rows.every((r) => r.state !== 'playing')).toBe(true);
    // With no show of its own, or none of its lists on its desk, there is nothing to set up.
    expect(windowDesk(view(air), CAT, true, null, NOW)).toBeNull();
    expect(windowDesk(view(air), { ...CAT, runs: [] }, true, 'steeped', NOW)).toBeNull();
  });

  it('a station older than 1.4 has none', () => {
    expect(windowDesk(view(OLDER), CAT, false, 'steeped', NOW)).toBeNull();
    expect(windowDesk(null, CAT, false, 'steeped', NOW)).toBeNull();
  });
});

describe('the keys (ADR-0304: F8, F9, ⇧F8, on every tab)', () => {
  const key = (code: string, o: { shift?: boolean; ctrl?: boolean; repeat?: boolean } = {}) => ({ code, key: code, shift: false, ctrl: false, alt: false, meta: false, repeat: false, ...o });
  const ctx = (tab: (typeof TABS)[number], o: { inTextField?: boolean; dialog?: 'statement' | null } = {}) => ({ tab, inTextField: false, dialog: null, ...o });

  it('F8 is Next, F9 is Stop and ⇧F8 is Cue on every tab, with no confirming', () => {
    for (const tab of TABS) {
      const k = new KeyEngine();
      expect(k.down(key('F8'), ctx(tab), 1).action, tab).toEqual({ type: 'playlist-next' });
      expect(k.down(key('F9'), ctx(tab), 2).action, tab).toEqual({ type: 'playlist-stop' });
      expect(k.down(key('F8', { shift: true }), ctx(tab), 3).action, tab).toEqual({ type: 'playlist-cue' });
    }
  });

  it('they do nothing in a text field or behind a dialog, a held key is not a new press, and F10 to F12 stay free', () => {
    const k = new KeyEngine();
    for (const code of ['F8', 'F9']) {
      expect(k.down(key(code), ctx('carts', { inTextField: true }), 1).handled, code).toBe(false);
      expect(k.down(key(code), ctx('screener', { dialog: 'statement' }), 1).action ?? null, code).toBeNull();
      expect(k.down(key(code, { repeat: true }), ctx('desk'), 1).action ?? null, code).toBeNull();
      expect(k.down(key(code, { ctrl: true }), ctx('desk'), 1).handled, code).toBe(false);
    }
    expect(k.down(key('F9', { shift: true }), ctx('desk'), 1).handled).toBe(false);
    for (const code of ['F10', 'F11', 'F12']) expect(k.down(key(code), ctx('desk'), 1).handled, code).toBe(false);
  });

  it('are keys that change the air: a preparing window is nudged, the rehearsal desk takes them for itself, and no step keeps them off', () => {
    for (const type of ['playlist-next', 'playlist-stop', 'playlist-cue'] as const) {
      const a: Action = { type };
      expect(changesAir(a), type).toBe(true);
      // At the rehearsal desk the key goes to the rehearsal's own route (its own mark), and so
      // never to the live desk (rehearsal-desk.test.ts holds what is sent).
      expect(routeKey(a, 'desk', 'rehearsal'), type).toBe('rehearsal');
      expect(routeKey(a, 'desk', 'live'), type).toBe('live');
      expect(routeKey(a, 'carts', 'rehearsal'), type).toBe('live');
      for (const step of ['solo', 'guests', 'callers', 'full'] as const) expect(gate(a, step, { step, all: false } as never, view()).allow, `${type} at ${step}`).toBe(true);
    }
  });
});

describe('what a key sends, and says', () => {
  it('Next sends the station’s mark, which is the row this window shows as NEXT', async () => {
    await run({ type: 'playlist-next' });
    expect(vi.mocked(api.carts).mock.calls).toEqual([[{ op: 'playlist_next', expect: 'r4' }]]);
    // The same row the column draws with the mark.
    expect(windowDesk(studio.view, CAT, false, 'steeped', NOW)!.rows.find((r) => r.next)!.row.id).toBe('r4');
  });

  it('Stop and Cue send their words; Stop with nothing playing sends nothing and says so', async () => {
    await run({ type: 'playlist-stop' });
    await run({ type: 'playlist-cue' });
    expect(vi.mocked(api.carts).mock.calls.map((c) => c[0])).toEqual([{ op: 'playlist_stop' }, { op: 'playlist_cue' }]);
    vi.mocked(api.carts).mockClear();
    studio.view = view({ ...ON, playing: null });
    await run({ type: 'playlist-stop' });
    expect(api.carts).not.toHaveBeenCalled();
    expect(studio.note).toMatchObject(PLAYLIST_SAYS.idle('Friday set'));
  });

  it('says what started on a tab that draws no playlist, and always names a row passed over', async () => {
    const started: OnDesk = { ...ON, next: 'r5', playing: { ...ON.playing!, row: 'r4', cart: 'c-r4' } };
    vi.mocked(api.carts).mockImplementation(async () => view(started));
    studio.tab = 'schedule';
    await run({ type: 'playlist-next' });
    expect(studio.note).toMatchObject({ tone: 'good', title: 'Playing “Haul Away”', message: 'From the playlist “Friday set”. Next, on F8: “Back-anno bed”. F9 stops it.' });
    // On the Carts tab the column shows it: no notice.
    studio.note = null;
    studio.view = view();
    studio.tab = 'carts';
    await run({ type: 'playlist-next' });
    expect(studio.note).toBeNull();
    vi.mocked(api.carts).mockImplementation(async () => view({ ...started, skipped: ['r6'] }));
    studio.view = view();
    await run({ type: 'playlist-next' });
    expect(studio.note).toMatchObject({ tone: 'warning', title: 'A track was passed over' });
    // (Read through a function: the assignment above narrows `studio.note` to null for the type checker.)
    expect(noteNow()?.message).toContain('“Show close”');
  });

  it('a refusal is said in the station’s own words (someone else pressed first)', async () => {
    vi.mocked(api.carts).mockRejectedValue(new api.ApiError(409, 'Shona Campbell already pressed Next: Salt Road is playing.'));
    vi.stubGlobal('fetch', async () => new Response('{}', { status: 401 }));
    await run({ type: 'playlist-next' });
    expect(studio.note).toMatchObject({ tone: 'warning', message: 'Shona Campbell already pressed Next: Salt Road is playing.' });
    vi.unstubAllGlobals();
  });

  it('sends nothing with nothing to act on: the list ended, none on the desk, a station older than 1.4', async () => {
    studio.view = view({ ...ON, state: 'ended', next: null, playing: null });
    await run({ type: 'playlist-next' });
    expect(studio.note).toMatchObject(PLAYLIST_SAYS.ended('Friday set'));
    await run({ type: 'playlist-cue' });
    studio.view = view(null);
    for (const type of ['playlist-next', 'playlist-stop', 'playlist-cue'] as const) {
      studio.note = null;
      await run({ type });
      expect(studio.note, type).toMatchObject(PLAYLIST_SAYS.none);
    }
    studio.view = view(OLDER);
    for (const type of ['playlist-next', 'playlist-stop', 'playlist-cue'] as const) {
      studio.note = null;
      await run({ type });
      expect(studio.note, type).toMatchObject(PLAYLIST_SAYS.older);
    }
    expect(api.carts).not.toHaveBeenCalled();
  });

  it('a preparing window sends nothing: the band answers instead', async () => {
    account.me = STAFF(true);
    for (const type of ['playlist-next', 'playlist-stop', 'playlist-cue'] as const) await run({ type });
    expect(api.carts).not.toHaveBeenCalled();
    expect(prepare.nudgedAt).toBeGreaterThan(0);
    expect(studio.note).toBeNull();
  });
});

describe('the words', () => {
  it('never say AUTO, automatic or auto-advance: that lamp means automation holds the air', () => {
    const all = [...Object.values(PLAYLIST_CHIP).map((c) => c.word), ...Object.values(LIST_WHY), ...Object.values(PLAYLIST_SAYS).map((s) => (typeof s === 'function' ? `${s('x').title} ${s('x').message}` : `${s.title} ${s.message}`)), PANELS['carts.playlist'], PANELS['carts.playlist-choose'], PANELS['carts.playlist-add'], PANELS['desk.playlist']].join(' ');
    expect(all).not.toMatch(/\bauto\b|automatic|auto-advance|autoplay/i);
    // And the one tooltip that called the fallback files a playlist no longer does.
    expect(Object.values(STATE_TIPS).join(' ')).not.toMatch(/fallback playlist/i);
  });

  it('each list state has its word, on a borrowed shape, and HELD’s reason does not say the word twice', () => {
    expect([listChip('waits_for_next').word, listChip('plays_through').word, listChip('held').word, listChip('ended').word]).toEqual(['Waits for Next', 'Plays through', 'Held', 'Ended']);
    expect(listChip('held').cls).toBe('hollow hollow-warning');
    expect(PLAYLIST_CHIP.removed.cls).toBe('hollow hollow-standby dashed');
    expect(PLAYLIST_CHIP.next.cls).toBe('hollow hollow-accent');
    expect(heldWhy('HELD: the desk restarted. Salt Road was cut off.')).toBe('The desk restarted. Salt Road was cut off.');
    expect(heldWhy('held:  the show’s time has ended, so the list waits for Next.')).toBe('The show’s time has ended, so the list waits for Next.');
    expect(heldWhy(null)).toBe('');
  });
});

describe('the panels', () => {
  it('the Carts tab draws the column with the list on the desk, and Playlist… in the strip', () => {
    const { body } = render(CartWall);
    expect(body).toMatch(/data-panel="carts\.playlist" data-state="plays_through"/);
    const t = text(body.slice(body.indexOf('data-panel="carts.playlist"'), body.indexOf('data-panel="carts.sounding"')));
    expect(t).toContain('Friday set');
    expect(t).toContain('3 of 7');
    expect(t).toContain('Plays through');
    expect(t).toMatch(/3 Salt Road Rùnach · Playing −1:12/);
    expect(t).toMatch(/4 Haul Away Next F8 3:40/);
    expect(t).toMatch(/Show close File missing passed over/);
    expect(t).toMatch(/Old jingle 2019 Removed off the wall · passed over/);
    expect(t).toMatch(/2 left · about 4:52 ends about \d\d:\d\d/);
    expect(t).toMatch(/Next F8 Stop F9 Cue ⇧F8 Add…/);
    expect(body).toContain('data-testid="playlist-open"');
    expect(body).toContain('data-panel="carts.playlist-choose"');
    expect(body).toContain('data-panel="carts.playlist-add"');
    for (const m of body.matchAll(/data-panel="([^"]+)"/g)) expect(PANELS[m[1]], m[1]).toBeTruthy();
    // NEXT is the playlist's word: nowhere on the tab but in its own panel.
    const outside = body.slice(0, body.indexOf('data-panel="carts.playlist"')) + body.slice(body.indexOf('data-panel="carts.sounding"'));
    expect(text(outside)).not.toMatch(/\bNext\b/);
    expect(text(body)).not.toMatch(/\bauto\b|automatic/i);
  });

  it('draws no column with no list on the desk, and neither column nor button at a station older than 1.4', () => {
    studio.view = view(null);
    let body = render(CartWall).body;
    expect(body).not.toContain('data-panel="carts.playlist"');
    expect(body).toContain('data-testid="playlist-open"');
    studio.view = view(OLDER);
    body = render(CartWall).body;
    expect(body).not.toContain('data-panel="carts.playlist');
    expect(body).not.toContain('data-testid="playlist-open"');
  });

  it('HELD gives the station’s reason once; a preparing window’s Next, Stop and Cue are off', () => {
    studio.view = view({ ...ON, state: 'held', playing: null, held: 'HELD: the desk restarted. Salt Road was cut off.' });
    let col = text(part(render(CartWall).body, 'carts.playlist'));
    expect(col).toContain('Held');
    expect(col).toContain('The desk restarted. Salt Road was cut off.');
    expect(col.match(/held/gi)).toHaveLength(1);
    account.me = STAFF(true);
    const html = part(render(CartWall).body, 'carts.playlist');
    col = text(html);
    expect(col).toContain('This window is preparing: it sets the list up and plays nothing.');
    for (const b of ['Next', 'Stop', 'Cue']) expect(html, b).toMatch(new RegExp(`<button[^>]*\\bdisabled\\b[^>]*>${b} <kbd>`));
  });

  it('the Desk tab draws two lines inside the carts panel, and the status bar’s item for the one-column desk', () => {
    studio.tab = 'desk';
    const { body } = render(DeskB);
    const carts = body.slice(body.indexOf('data-panel="desk.carts"'));
    const end = carts.indexOf('</section>');
    expect(carts.indexOf('data-panel="desk.playlist"')).toBeGreaterThan(-1);
    expect(carts.indexOf('data-panel="desk.playlist"')).toBeLessThan(end);
    const t = text(part(body, 'desk.playlist'));
    expect(t).toMatch(/Playlist Friday set Plays through 3 Salt Road · Rùnach −1:12 Next F8 4 Haul Away 3:40/);
    // The list's name is the panel's title on the Desk: there is no room for a label beside it.
    expect(part(body, 'desk.playlist')).toMatch(/<b data-panel-title=""[^>]*>Friday set<\/b>/);
    expect(text(body.slice(body.indexOf('data-testid="playlist-bar"') - 40))).toMatch(/Playlist Salt Road −1:12 · next F8 Haul Away/);
    // `desk.next` is the next DJ's seat: the playlist's NEXT is only in its own panel, with its key.
    expect(text(part(body, 'desk.playlist')).match(/Next F8/g)).toHaveLength(1);
    studio.view = view(null);
    const none = render(DeskB).body;
    expect(none).not.toContain('data-panel="desk.playlist"');
    expect(none).not.toContain('data-testid="playlist-bar"');
  });
});

describe('against the station’s own description', () => {
  const doc = openapi as unknown as { paths: Record<string, Record<string, unknown>>; components: { schemas: Record<string, { properties?: Record<string, unknown>; required?: string[]; oneOf?: { properties?: Record<string, { enum?: string[] }> }[] }> } };
  const fields = (name: string) => Object.keys(doc.components.schemas[name]?.properties ?? {}).sort();

  it('has the routes the client calls', () => {
    expect(Object.keys(doc.paths['/api/v1/playlists']).sort()).toEqual(['get', 'post']);
    expect(Object.keys(doc.paths['/api/v1/playlists/{id}']).sort()).toEqual(['delete', 'put']);
    expect(Object.keys(doc.paths['/api/v1/playlists/run'])).toEqual(['put']);
  });

  it('has the fields the screens read and send, under these names', () => {
    expect(fields('PlaylistView')).toEqual(['on_desk', 'version']);
    expect(fields('OnDesk')).toEqual(Object.keys(ON).sort());
    expect(fields('RowPlaying')).toEqual(Object.keys(ON.playing!).sort());
    expect(fields('PlaylistCatalogue')).toEqual(Object.keys(CAT).sort());
    expect(fields('ListedPlaylist')).toEqual(Object.keys(FRIDAY).sort());
    expect(fields('ListedRow')).toEqual(Object.keys(FRIDAY.rows[0]).sort());
    expect(fields('ListedRun')).toEqual(['next', 'playlist', 'show']);
    expect(fields('PlaylistSave')).toEqual(['name', 'play_through', 'rows', 'version']);
    expect(fields('RowSave')).toEqual(['cart', 'id']);
    expect(fields('RunRequest')).toEqual(['next', 'playlist', 'restart', 'show']);
    expect(fields('NewPlaylist')).toEqual(['name', 'play_through', 'show']);
    expect(fields('PlaylistMade')).toEqual(['catalogue', 'id']);
    const ops = (doc.components.schemas.CartCommand.oneOf ?? []).flatMap((o) => o.properties?.op?.enum ?? []);
    for (const op of ['playlist_next', 'playlist_stop', 'playlist_cue']) expect(ops, op).toContain(op);
    expect(JSON.stringify(doc.components.schemas.ListState)).toMatch(/waits_for_next.*plays_through.*held.*ended/);
    // How many lists hold a cart, for the removal's question.
    expect(JSON.stringify(doc.components.schemas.CatalogueCart)).toContain('"playlists":{"type":"integer"');
  });
});
