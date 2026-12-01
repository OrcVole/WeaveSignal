// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// The sandbox's playlists (1.4): "Try the desk" answers the playlist routes and the three
// command words in the page, as docs/reference/playlists.md says a station does. Held here on
// the simulated station itself: a list is made and changed at its version, put on the desk
// with a mark, played with Next (the row expected), stopped and cued; a row whose cart is gone
// is REMOVED and passed over; play-through follows a row that ran out and never one that was
// stopped; and the view says what the screens read.
import { describe, expect, it } from 'vitest';
import pack from '../../../../assets/carts-demo/carts.json';
import openapi from '../../../../docs/openapi/weavesignal-v1.json';
import { PlaylistRefusal } from './playlists.ts';
import { Refusal, Station, catalogueFrom, type PackCart } from './station.ts';

const T0 = Date.UTC(2026, 10, 20, 9, 0, 0);
function fresh() {
  const catalogue = catalogueFrom(pack as { banks: Record<string, string>; carts: PackCart[] });
  const st = new Station(T0, catalogue);
  const show = st.view(T0).step!.show!.slug;
  const own = catalogue.carts.filter((c) => c.show === show).sort((a, b) => a.slot - b.slot);
  const shots = own.filter((c) => c.mode !== 'bed');
  return { st, pl: st.playlists, catalogue, show, own, shots };
}

describe('the lists', () => {
  it('makes a list for an owner, refuses a name in use, and saves at the version read', () => {
    const { pl, show, shots } = fresh();
    const made = pl.make({ name: 'Morning running order', show }, 'Eilidh Fraser-MacLeod');
    expect(made.catalogue.playlists.map((l) => [l.name, l.show, l.play_through, l.rows.length])).toEqual([['Morning running order', show, false, 0]]);
    expect(() => pl.make({ name: 'morning RUNNING order', show }, 'x')).toThrow(/already a playlist called/);
    expect(() => pl.make({ name: ' ', show }, 'x')).toThrow(PlaylistRefusal);
    const saved = pl.save(made.id, { version: 1, name: 'Morning running order', play_through: false, rows: [{ cart: shots[0].id }, { cart: shots[1].id }, { cart: shots[0].id }] }, 'Eilidh Fraser-MacLeod');
    const rows = saved.playlists[0].rows;
    expect(rows.map((r) => r.label)).toEqual([shots[0].label, shots[1].label, shots[0].label]);
    expect(saved.playlists[0].version).toBe(2);
    // Someone else's save came first: this one is refused, naming who.
    expect(() => pl.save(made.id, { version: 1, name: 'x', play_through: false, rows: [] }, 'x')).toThrow(/Eilidh Fraser-MacLeod changed this playlist since/);
    // Rows are kept by their ids, so a move never loses one.
    const moved = pl.save(made.id, { version: 2, name: 'Morning running order', play_through: true, rows: [{ id: rows[2].id }, { id: rows[0].id }] }, 'x');
    expect(moved.playlists[0].rows.map((r) => r.id)).toEqual([rows[2].id, rows[0].id]);
    expect(moved.playlists[0].play_through).toBe(true);
  });

  it('a station list takes the station’s carts only', () => {
    const { pl, own, catalogue } = fresh();
    const made = pl.make({ name: 'Idents' }, 'x');
    expect(() => pl.save(made.id, { version: 1, name: 'Idents', play_through: false, rows: [{ cart: own[0].id }] }, 'x')).toThrow(/station’s carts only/);
    const stationCart = catalogue.carts.find((c) => (c.show ?? null) === null)!;
    expect(pl.save(made.id, { version: 1, name: 'Idents', play_through: false, rows: [{ cart: stationCart.id }] }, 'x').playlists[0].rows).toHaveLength(1);
  });
});

describe('on the desk', () => {
  function onDesk(playThrough = false) {
    const f = fresh();
    const l = f.pl.seed('Morning running order', f.show, [f.shots[0].id, f.shots[1].id, f.shots[2].id], playThrough);
    f.pl.run({ show: f.show, playlist: l.id });
    return { ...f, l };
  }

  it('nothing is on the desk until a list is put there; then the first row is NEXT and nothing starts', () => {
    const f = fresh();
    expect(f.st.view(T0).playlist).toEqual({ version: 1, on_desk: null });
    const l = f.pl.seed('Morning running order', f.show, [f.shots[0].id, f.shots[1].id]);
    expect(f.st.view(T0).playlist!.on_desk).toBeNull();
    f.pl.run({ show: f.show, playlist: l.id });
    const on = f.st.view(T0).playlist!.on_desk!;
    expect([on.name, on.state, on.next, on.playing]).toEqual(['Morning running order', 'waits_for_next', l.rows[0].id, null]);
    expect(f.st.sounding).toHaveLength(0);
  });

  it('Next plays the row expected and moves the mark; a press that finds it moved starts nothing', () => {
    const { st, l } = onDesk();
    st.carts({ op: 'playlist_next', expect: l.rows[0].id }, T0);
    let on = st.view(T0).playlist!.on_desk!;
    expect([on.playing?.row, on.next, on.last?.through]).toEqual([l.rows[0].id, l.rows[1].id, false]);
    expect(st.sounding.map((s) => [s.cart, s.cue])).toEqual([[l.rows[0].cart, false]]);
    expect(() => st.carts({ op: 'playlist_next', expect: l.rows[0].id }, T0 + 100)).toThrow(Refusal);
    expect(st.sounding).toHaveLength(1);
    // The next press fades the row that sounds as the new one starts.
    st.carts({ op: 'playlist_next', expect: l.rows[1].id }, T0 + 1000);
    on = st.view(T0 + 1000).playlist!.on_desk!;
    expect(on.playing?.row).toBe(l.rows[1].id);
    expect(st.sounding.find((s) => s.cart === l.rows[0].cart)?.stopping).toBe(true);
    expect(on.played.map((p) => p.row)).toEqual([l.rows[0].id, l.rows[1].id]);
  });

  it('Stop fades the row and leaves the mark; Cue plays the NEXT row in the headphones and moves nothing', () => {
    const { st, l } = onDesk();
    st.carts({ op: 'playlist_cue' }, T0);
    expect(st.sounding.map((s) => [s.cart, s.cue])).toEqual([[l.rows[0].cart, true]]);
    expect(st.view(T0).playlist!.on_desk!.next).toBe(l.rows[0].id);
    st.carts({ op: 'playlist_cue' }, T0 + 500);
    expect(st.sounding[0].stopping).toBe(true);
    st.carts({ op: 'playlist_next', expect: null }, T0 + 1000);
    st.carts({ op: 'playlist_stop' }, T0 + 2000);
    const on = st.view(T0 + 2000).playlist!.on_desk!;
    expect([on.playing?.stopping, on.next]).toEqual([true, l.rows[1].id]);
  });

  it('the end is the end: after the last row Next says the list has ended', () => {
    const { st, l } = onDesk();
    for (let i = 0; i < 3; i++) st.carts({ op: 'playlist_next', expect: l.rows[i].id }, T0 + i * 1000);
    expect(st.view(T0 + 3000).playlist!.on_desk!.next).toBeNull();
    expect(() => st.carts({ op: 'playlist_next', expect: null }, T0 + 4000)).toThrow(/The list has ended/);
  });

  it('a row whose cart was taken off the wall is REMOVED, keeps its name, and is passed over', () => {
    const { st, pl, l, catalogue, show } = onDesk();
    const gone = l.rows[0].cart;
    const label = l.rows[0].label;
    catalogue.carts = catalogue.carts.filter((c) => c.id !== gone);
    const listed = pl.catalogueFor(show).playlists.find((x) => x.id === l.id)!.rows[0];
    expect([listed.removed, listed.cart, listed.label]).toEqual([true, null, label]);
    st.carts({ op: 'playlist_next', expect: l.rows[0].id }, T0);
    const on = st.view(T0).playlist!.on_desk!;
    expect([on.playing?.row, on.skipped]).toEqual([l.rows[1].id, [l.rows[0].id]]);
  });

  it('play-through starts the next row when one runs out, and never after a stop', () => {
    const { st, l, shots } = onDesk(true);
    expect(st.view(T0).playlist!.on_desk!.state).toBe('plays_through');
    st.carts({ op: 'playlist_next', expect: l.rows[0].id }, T0);
    // The row runs out: the next starts by itself.
    const end = T0 + shots[0].duration_ms + 100;
    st.tick(end);
    let on = st.view(end).playlist!.on_desk!;
    expect([on.playing?.row, on.last?.through, on.last?.by, on.next]).toEqual([l.rows[1].id, true, '', l.rows[2].id]);
    // Stopped by F9: nothing follows.
    st.carts({ op: 'playlist_stop' }, end + 500);
    st.tick(end + 1000);
    st.tick(end + shots[1].duration_ms + 5000);
    on = st.view(end + shots[1].duration_ms + 5000).playlist!.on_desk!;
    expect([on.playing, on.next]).toEqual([null, l.rows[2].id]);
    // Stopped by the cart's own key: nothing follows either.
    st.carts({ op: 'playlist_next', expect: l.rows[2].id }, end + 400_000);
    st.carts({ op: 'toggle', cart: l.rows[2].cart! }, end + 400_500);
    st.tick(end + 401_000);
    expect(st.view(end + 401_000).playlist!.on_desk!.playing).toBeNull();
    expect(st.sounding).toHaveLength(0);
  });

  it('a list that waits for Next starts nothing when a row runs out', () => {
    const { st, l, shots } = onDesk(false);
    st.carts({ op: 'playlist_next', expect: l.rows[0].id }, T0);
    st.tick(T0 + shots[0].duration_ms + 100);
    const on = st.view(T0 + shots[0].duration_ms + 100).playlist!.on_desk!;
    expect([on.playing, on.next, on.state]).toEqual([null, l.rows[1].id, 'waits_for_next']);
  });

  it('Next from here moves the mark, From the top forgets what has played, and taking the list off clears the desk', () => {
    const { st, pl, l, show } = onDesk();
    st.carts({ op: 'playlist_next', expect: l.rows[0].id }, T0);
    pl.run({ show, playlist: l.id, next: l.rows[2].id });
    expect(st.view(T0).playlist!.on_desk!.next).toBe(l.rows[2].id);
    pl.run({ show, playlist: l.id, restart: true });
    const on = st.view(T0).playlist!.on_desk!;
    expect([on.next, on.played]).toEqual([l.rows[0].id, []]);
    pl.run({ show, playlist: null });
    expect(st.view(T0).playlist!.on_desk).toBeNull();
  });
});

describe('against the station’s own description', () => {
  const schemas = (openapi as unknown as { components: { schemas: Record<string, { properties?: Record<string, unknown> }> } }).components.schemas;
  const fields = (name: string) => Object.keys(schemas[name]?.properties ?? {}).sort();
  const keys = (o: object | null | undefined) => Object.keys(o ?? {}).sort();

  it('answers in the shapes the control plane documents, field for field', () => {
    const f = fresh();
    const l = f.pl.seed('Morning running order', f.show, [f.shots[0].id, f.shots[1].id]);
    f.pl.run({ show: f.show, playlist: l.id });
    f.st.carts({ op: 'playlist_next', expect: l.rows[0].id }, T0);
    const cat = f.pl.catalogueFor(f.show);
    expect(keys(cat)).toEqual(fields('PlaylistCatalogue'));
    expect(keys(cat.playlists[0])).toEqual(fields('ListedPlaylist'));
    expect(keys(cat.playlists[0].rows[0])).toEqual(fields('ListedRow'));
    expect(keys(cat.runs[0])).toEqual(fields('ListedRun'));
    const view = f.st.view(T0).playlist!;
    expect(keys(view)).toEqual(fields('PlaylistView'));
    expect(keys(view.on_desk)).toEqual(fields('OnDesk'));
    expect(keys(view.on_desk!.playing)).toEqual(fields('RowPlaying'));
    expect(keys(view.on_desk!.played[0])).toEqual(fields('RowPlayed'));
    expect(keys(view.on_desk!.last)).toEqual(fields('LastStartView'));
    expect(keys(f.pl.make({ name: 'Another', show: f.show }, 'x'))).toEqual(fields('PlaylistMade'));
  });
});
