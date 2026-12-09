// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
//
// A stand-in station with a library and podcast publishing (1.5), for the studio's screens:
// Kettle FM as tests/hosts has it, on Sunday 6 December 2026 at 14:02, with 1,204 tracks in
// four categories and Saturday Night Kettle's series 3, episode 14 aired the night before. It
// answers the routes of crates/control `library.rs`, `onair_api.rs` (the upload) and
// `podcast.rs` as docs/openapi describes them: the same field names (checked against
// docs/openapi/weavesignal-v1.json by apps/studio/src/library.test.ts and by shapes.mjs here),
// the same rules for who may, the same kinds, codes and sentences when it refuses. A check of
// the screens, not of the station: nothing here proves the control plane. Not part of the
// product.
//
// It reads no sound. A driver's file says what it is in its first line (`fake()` below): the
// tags it carries, how long it is, how loud it came in, or what the station should make of it.
// A file without that line is not sound.
//
// Sample people are from the Tartan list (ADR-0071), the ones the design note draws: Heather
// Douglas (admin), Shona Campbell (producer), Eilidh Fraser-MacLeod (presenter) and Moira Campbell
// (screener). Firth Lights, Rùnach and the Leith Shanty Collective are acts, not people.
import { HostStation } from '../hosts/station.mjs';
import { instant } from '../newshow/station.mjs';

const MB = 1024 * 1024;
const GB = 1024 * MB;
const DAY = 86_400_000;
const LIBRARY_LUFS = -16;

const STAFF = {
  admin: { id: 'a-heather', username: 'heather', name: 'Heather Douglas', role: 'admin' },
  producer: { id: 'a-shona', username: 'shona', name: 'Shona Campbell', role: 'producer' },
  presenter: { id: 'a-eilidh', username: 'eilidh', name: 'Eilidh Fraser-MacLeod', role: 'presenter' },
  screener: { id: 'a-moira', username: 'moira', name: 'Moira Campbell', role: 'screener' },
};

/** A driver's file: one line that says what the station should find in it, then padding to
 *  `bytes`. `tags` are its title, artist and album; `seconds` its length; `lufs` how loud it
 *  came in; `as` what it is (`mp3`, `m4a`, `opus`, `flac`, `wav`). */
export function fake({ bytes = 2 * MB, ...facts } = {}) {
  const head = Buffer.from(`KETTLE ${JSON.stringify(facts)}\n`, 'utf8');
  return Buffer.concat([head, Buffer.alloc(Math.max(0, bytes - head.length))]);
}

/** A WAV of silence, `seconds` long: what the listen routes serve (8 kHz, 8 bit, one channel). */
export function silence(seconds) {
  const n = Math.round(seconds * 8000);
  const b = Buffer.alloc(44 + n, 128);
  b.write('RIFF', 0);
  b.writeUInt32LE(36 + n, 4);
  b.write('WAVEfmt ', 8);
  b.writeUInt32LE(16, 16);
  b.writeUInt16LE(1, 20);
  b.writeUInt16LE(1, 22);
  b.writeUInt32LE(8000, 24);
  b.writeUInt32LE(8000, 28);
  b.writeUInt16LE(1, 32);
  b.writeUInt16LE(8, 34);
  b.write('data', 36);
  b.writeUInt32LE(n, 40);
  return b;
}

const A = ['Harbour', 'Low', 'North', 'Salt', 'Slate', 'Ferry', 'Pilot', 'Shore', 'Kelp', 'Tide', 'Firth', 'Skerry', 'Lantern', 'Anchor', 'Herring', 'Creel', 'Breakwater', 'Causeway', 'Selkie', 'Haar', 'Machair', 'Cairn', 'Bothy', 'Heather', 'Thistle', 'Rowan', 'Gorse', 'Peat', 'Loch', 'Glen'];
const B = ['Road', 'Water', 'Light', 'Reel', 'Song', 'Waltz', 'Jig', 'Air', 'Lament', 'March', 'Crossing', 'Morning', 'Evening', 'Night', 'Hour', 'Line', 'Mile', 'Stone', 'Fire', 'Rain', 'Wind', 'Home', 'Way', 'Lullaby', 'Polka', 'Strathspey', 'Hornpipe', 'Blues', 'Shanty', 'Chorus', 'Echo', 'Drift', 'Swell', 'Run', 'Turn', 'Call', 'Leaving', 'Return', 'Dawn', 'Gloaming'];
const ACTS = [
  ['Firth Lights', ['Low Water', 'Northlink', '']],
  ['Leith Shanty Collective', ['Shore Leave', 'Hands to the Halyards']],
  ['Rùnach', ['Tìr', 'Cuan']],
];

export class LibraryStation extends HostStation {
  /** `library`: `true`; `'older'` is a station before 1.5 (none of these routes, version 1.4.0);
   *  `'not-set-up'` and `'refused'` are the two refusals of the whole tab; `'empty'` has no
   *  track. `space`: `room`, `low`, `full` or `unknown`. `clocks`: `ours` (Play between shows
   *  wrote the default clock), `api` (set another way) or `none`. `limits`: what the station
   *  takes, in MB and seconds, so a driver can state odd ones. `callerDays`: how long a caller's
   *  call is kept (730; null no end; 0 nothing). `callersSeen`: callers the station saw in the
   *  aired episode. `rate`: bytes a second an upload is read at, and `checkMs` how long the
   *  station then checks it (the driver's server uses both). */
  constructor({ library = true, space = 'room', clocks = 'ours', limits = {}, callerDays = 730, callersSeen = 0, keyed = false, commercial = false, rate = 0, checkMs = 0, ...o } = {}) {
    super({ today: '2026-12-06', nowMinutes: 14 * 60 + 2, role: 'producer', step: 'full', ...o });
    if (library === 'older') this.version = '1.4.0';
    this.libraryUp = library;
    this.spaceIs = space;
    this.limits = { uploadMb: 700, seconds: 3 * 3600, mp3Mb: 700, m4aMb: 200, opusMb: 200, minFreeMb: 2048, ...limits };
    this.callerDays = callerDays;
    this.callersSeen = callersSeen;
    this.rate = rate;
    this.checkMs = checkMs;
    this.seq = 0;
    this.tickets = new Map();
    this.tracks = [];
    this.uploadsSeen = [];
    /** What the next save of Play between shows answers, when a driver wants a refusal. */
    this.betweenRefusal = null;
    this.gaps = [];
    this.ticked = clocks === 'ours' ? ['music', 'ceilidh', 'ident'] : [];
    this.apiClocks = clocks === 'api' ? { name: 'Day', count: 3, plays: ['music', 'ident'] } : null;
    if (library !== 'empty') this.seed();

    // Saturday Night Kettle, series 3: episode 14 aired last night, episode 15 is next Saturday.
    const snk = this.shows.find((s) => s.slug === 'saturday-night');
    snk.hosts = ['Shona Campbell', 'Catriona MacKenzie-Buchanan'];
    snk.presenter = 'Shona Campbell';
    snk.commercial_music = commercial;
    /** Saturday Night Kettle is kept for people with a key: its podcast is held back. */
    this.keyedShow = keyed ? 'saturday-night' : null;
    this.episodes = this.episodes.filter((e) => e.slug !== 'saturday-night');
    snk.series = [{ id: 'saturday-night-s3', show_id: snk.id, number: 3, title: null, description: null, hosts: null, slot: null, rule: null, starts_on: null, planned_episodes: 20, tags: null, cards: null }];
    const ep = (number, on, title, aired) => {
      const air = instant(on, 20 * 60);
      return { id: `saturday-night-${number}`, series_id: 'saturday-night-s3', slug: 'saturday-night', number, title, description: '', kind: 'live', air_at: air, minutes: null, hosts: null, guests: [], tags: null, aired_at: aired ? air : null, occurrence: on, frozen: null, files: null, cards: null };
    };
    this.aired = ep(14, '2026-12-05', 'The Forth’s lost ferries', true);
    this.next = ep(15, '2026-12-12', 'Hogmanay, the long list', false);
    this.episodes.push(this.aired, this.next);
    // Steeped, Finlay Grant's: an aired episode a presenter of another show reads.
    const st = this.shows.find((s) => s.slug === 'steeped');
    st.series = [{ id: 'steeped-s1', show_id: st.id, number: 1, title: null, description: null, hosts: null, slot: null, rule: null, starts_on: null, planned_episodes: null, tags: null, cards: null }];
    this.episodes = this.episodes.filter((e) => e.slug !== 'steeped');
    const sAir = instant('2026-12-04', 14 * 60);
    this.other = { id: 'steeped-61', series_id: 'steeped-s1', slug: 'steeped', number: 61, title: 'Lapsang, properly', description: '', kind: 'live', air_at: sAir, minutes: null, hosts: null, guests: [], tags: null, aired_at: sAir, occurrence: '2026-12-04', frozen: null, files: null, cards: null };
    this.episodes.push(this.other);
    /** Published files, by `slug/series/episode`. */
    this.pods = new Map();
  }

  me() {
    const a = STAFF[this.role] ?? STAFF.producer;
    return { kind: 'staff', role: a.role, account: { ...a, disabled_ms: null, created_ms: 1 }, preparing: this.preparing };
  }

  // ---- the driver's hands ----

  seed() {
    const now = this.now * 1000;
    const t = (title, artist, album, category, seconds, lufs, days, by, o = {}) => this.put({ title, artist, album, category, duration_ms: seconds * 1000, loudness_lufs: lufs, added_ms: now - days * DAY, added_by: by, ...o });
    // The twelve the design note draws.
    this.harbour = t('Harbour Road', 'Firth Lights', 'Low Water', 'music', 252, -9.8, 4, 'Shona Campbell', { label: 'Firth Records', isrc: 'ZZ-KET-26-00014', planned: 3 });
    t('Low Tide', 'Firth Lights', 'Low Water', 'music', 228, -11.2, 4, 'Shona Campbell', { planned: 2 });
    t('Northlink', 'Firth Lights', '', 'music', 302, -14.9, 8, 'Heather Douglas', { planned: 1 });
    t('Haul Away', 'Leith Shanty Collective', 'Shore Leave', 'music', 220, -12.6, 8, 'Heather Douglas');
    t('The Pilot’s Daughter', 'Leith Shanty Collective', 'Shore Leave', 'music', 178, -13.0, 8, 'Heather Douglas');
    t('Salt and Slate', 'Rùnach', 'Tìr', 'ceilidh', 221, -17.1, 15, 'Shona Campbell');
    t('The Ferry Reel', 'Rùnach', 'Tìr', 'ceilidh', 266, -18.4, 15, 'Shona Campbell');
    t('Strip the Willow, the long set', 'Rùnach', 'Tìr', 'ceilidh', 375, -16.3, 15, 'Shona Campbell');
    t('Kettle FM ident, morning', 'Kettle FM', '', 'ident', 8, -15.6, 22, 'Heather Douglas');
    t('Kettle FM ident, late', 'Kettle FM', '', 'ident', 6, -16.0, 22, 'Heather Douglas');
    t('After Hours', 'Firth Lights', 'Low Water', 'late', 464, -20.2, 27, 'Shona Campbell');
    this.demo = t('Harbour Road, the demo', 'Firth Lights', '', 'music', 245, -8.1, 27, 'Shona Campbell', { enabled: false });
    // The rest of 1,204: 1,112 music, 61 ceilidh, 18 ident, 13 late; six switched off.
    const want = { music: 1112 - 6, ceilidh: 61 - 3, ident: 18 - 2, late: 13 - 1 };
    const drawn = new Set(this.tracks.map((x) => x.title));
    let n = 0;
    for (const [cat, count] of Object.entries(want)) {
      for (let i = 0; i < count; i += 1, n += 1) {
        const [artist, albums] = cat === 'ident' ? ['Kettle FM', ['']] : ACTS[n % ACTS.length];
        const made = `${A[n % A.length]} ${B[(n * 7 + Math.floor(n / A.length) + 1) % B.length]}`;
        // Never a second track under one of the twelve's titles.
        const title = cat === 'ident' ? `Kettle FM ident ${i + 3}` : `${drawn.has(made) ? `${A[n % A.length]} Lights` : made}${n >= A.length * B.length ? `, part ${Math.floor(n / (A.length * B.length)) + 1}` : ''}`;
        const seconds = cat === 'ident' ? 5 + (n % 6) : 150 + ((n * 37) % 260);
        const off = (cat === 'music' && i < 3) || (cat === 'ceilidh' && i < 2);
        // Tracks from before 1.5 carry no date and no name.
        const old = n % 9 === 8;
        t(title, artist, albums[n % albums.length], cat, seconds, n % 31 === 30 ? null : -(8 + ((n * 13) % 130) / 10), 30 + (n % 300), old ? null : n % 2 ? 'Shona Campbell' : 'Heather Douglas', { enabled: !off, ...(old ? { added_ms: null } : {}) });
      }
    }
  }

  put(o) {
    const id = `${String(++this.seq).padStart(8, '0')}-7a1c-4e5f-9b2d-3c4d5e6f7081`;
    const lufs = o.loudness_lufs ?? null;
    const t = { id, title: '', artist: '', album: '', label: '', isrc: null, category: 'music', file: `${id}.flac`, duration_ms: 0, gain_db: lufs === null ? 0 : Math.round((LIBRARY_LUFS - lufs) * 10) / 10, loudness_lufs: lufs, true_peak_dbtp: lufs === null ? null : -1.0, enabled: true, added_ms: null, added_by: null, planned: 0, ...o };
    this.tracks.push(t);
    return t;
  }

  /** Publish the aired episode as a driver wants it found. */
  publish(ep = this.aired, { caller = false, opus = true, by = 'Shona Campbell', at = this.now * 1000 - 3600_000, file = 'mp3' } = {}) {
    const show = this.shows.find((s) => s.slug === ep.slug);
    const series = show.series[0].number;
    const name = `${ep.slug}-s${series}-e${ep.number}-0a1b2c3d`;
    this.pods.set(this.key(ep), {
      enclosure: { file: `${name}.${file}`, mime: file === 'mp3' ? 'audio/mpeg' : 'audio/mp4', length: 108 * MB, duration_ms: (3600 + 58 * 60) * 1000 },
      opus: opus ? { file: `${name}.opus`, mime: 'audio/ogg', length: 61 * MB, duration_ms: (3600 + 58 * 60) * 1000 } : null,
      published_by: by,
      published_ms: at,
      caller,
      taken_down_ms: null,
      taken_down_reason: null,
    });
  }

  /** The station took the file down when the time callers agreed to ended. */
  takeDown(ep = this.aired, at = this.now * 1000 - 2 * DAY) {
    this.pods.set(this.key(ep), { enclosure: null, opus: null, published_by: null, published_ms: null, caller: null, taken_down_ms: at, taken_down_reason: 'the time callers agreed to had ended' });
  }

  key(ep) {
    const show = this.shows.find((s) => s.slug === ep.slug);
    return `${ep.slug}/${show.series[0].number}/${ep.number}`;
  }

  // ---- what the routes answer ----

  view(t) {
    const { planned, ...track } = t;
    return { ...track, planned_uses: t.enabled ? planned : 0 };
  }

  spaceNow() {
    const used = this.tracks.reduce((n, t) => n + Math.round((t.duration_ms / 1000) * 104_000), 0);
    const disk = 80 * GB;
    const free = this.spaceIs === 'low' ? Math.round(6.1 * GB) : this.spaceIs === 'full' ? Math.round(1.6 * GB) : this.spaceIs === 'unknown' ? 0 : Math.round(46.2 * GB);
    const min = this.limits.minFreeMb * MB;
    return {
      used_bytes: used,
      tracks: this.tracks.length,
      free_bytes: free,
      disk_bytes: this.spaceIs === 'unknown' ? 0 : disk,
      min_free_bytes: min,
      warn_free_bytes: min * 4,
      other_bytes: this.spaceIs === 'unknown' ? 0 : Math.max(0, disk - free - used),
      max_upload_bytes: this.limits.uploadMb * MB,
      max_seconds: this.limits.seconds,
    };
  }

  between() {
    const names = [...new Set(this.tracks.map((t) => t.category))];
    const order = ['music', 'ceilidh', 'ident', 'late'];
    names.sort((a, b) => (order.indexOf(a) + 99) % 99 - ((order.indexOf(b) + 99) % 99) || a.localeCompare(b));
    const ours = !this.apiClocks && this.ticked.length > 0;
    return {
      categories: names.map((name) => {
        const of = this.tracks.filter((t) => t.category === name);
        const on = of.filter((t) => t.enabled);
        const ticked = !this.apiClocks && this.ticked.includes(name);
        return { name, tracks_on: on.length, tracks: of.length, duration_ms_on: on.reduce((n, t) => n + t.duration_ms, 0), ticked, clocks: this.apiClocks ? (this.apiClocks.plays.includes(name) ? [this.apiClocks.name] : []) : ticked ? ['Between shows'] : [] };
      }),
      clock: ours ? '5b0c8a52-0d0e-4b7c-9d43-1f2e3a4b5c6d' : null,
      default_clock: this.apiClocks ? '9a1b2c3d-4e5f-4a6b-8c7d-0e1f2a3b4c5d' : ours ? '5b0c8a52-0d0e-4b7c-9d43-1f2e3a4b5c6d' : null,
      default_set_elsewhere: !!this.apiClocks,
      default_clock_name: this.apiClocks ? this.apiClocks.name : ours ? 'Between shows' : null,
      clock_count: this.apiClocks ? this.apiClocks.count : ours ? 1 : 0,
    };
  }

  podcastLimits() {
    return { max_seconds: this.limits.seconds, max_mp3_bytes: this.limits.mp3Mb * MB, max_m4a_bytes: Math.min(this.limits.mp3Mb, this.limits.m4aMb) * MB, max_opus_bytes: this.limits.opusMb * MB };
  }

  podcastView(ep, show) {
    const me = this.me();
    const rec = this.pods.get(this.key(ep)) ?? null;
    const enclosure = rec?.enclosure ?? null;
    const seen = ep === this.aired ? this.callersSeen : 0;
    const days = this.callerDays;
    const callerHeard = enclosure ? (seen > 0 ? true : rec.caller) : null;
    const comes = ep.aired_at !== null && days !== null && days > 0 && (!enclosure || callerHeard === true) ? ep.aired_at * 1000 + days * DAY : null;
    const keyed = this.keyedShow === show.slug;
    const refusal =
      ep.aired_at === null
        ? { kind: 'not-aired', error: 'A podcast episode can be published once this episode has aired.' }
        : keyed
          ? { kind: 'keyed', error: 'Held back: this show is kept for people with a key. Nothing of a keyed show goes in a podcast feed or is served as a file; open the show to everyone first.' }
          : seen > 0 && days === 0
            ? { kind: 'callers-not-kept', error: `It cannot be published: ${seen === 1 ? 'a caller was' : `${seen} callers were`} on air, and callers at this station are told their call is kept only until the show ends.` }
            : null;
    const state = ep.aired_at === null ? 'not-aired' : keyed ? 'held-back' : enclosure ? 'published' : rec?.taken_down_ms ? 'taken-down' : refusal ? 'cannot-publish' : 'not-published';
    return {
      state,
      enclosure,
      opus: rec?.opus ?? null,
      published_by: rec?.published_by ?? null,
      published_ms: rec?.published_ms ?? null,
      caller_heard: callerHeard,
      callers_seen: seen,
      caller_days: days,
      comes_down_ms: comes,
      taken_down_ms: rec?.taken_down_ms ?? null,
      taken_down_reason: rec?.taken_down_reason ?? null,
      keyed,
      commercial_music: !!show.commercial_music,
      may_change: me.role === 'admin' || me.role === 'producer' || (me.role === 'presenter' && show.presenter_account === me.account.id),
      refusal,
      limits: this.podcastLimits(),
    };
  }

  ticket(what) {
    const t = `${String(++this.seq).padStart(6, '0')}${'c0ffee'.repeat(5)}`.slice(0, 32);
    this.tickets.set(t, { what, until: this.now * 1000 + 15 * 60_000 });
    return t;
  }

  /** What a listen route serves: silence as long as the file, or null when the ticket is not good. */
  audio(path) {
    const url = new URL(path, 'http://station');
    const t = this.tickets.get(url.searchParams.get('ticket') ?? '');
    let m;
    if ((m = /^\/api\/v1\/library\/tracks\/([^/]+)\/audio$/.exec(url.pathname))) {
      const track = this.tracks.find((x) => x.id === m[1]);
      if (!t || t.what !== `track:${m[1]}` || !track) return null;
      return silence(Math.min(600, track.duration_ms / 1000));
    }
    if ((m = /^\/api\/v1\/shows\/([^/]+)\/series\/(\d+)\/episodes\/(\d+)\/podcast\/audio$/.exec(url.pathname))) {
      if (!t || !t.what.startsWith(`podcast:${m[1]}/${m[2]}/${m[3]}`)) return null;
      return silence(600);
    }
    return null;
  }

  /** What the first line of a driver's file says; null when it has none (not sound). */
  static facts(head) {
    const line = Buffer.from(head).toString('utf8').split('\n')[0];
    if (!line.startsWith('KETTLE ')) return null;
    try {
      return JSON.parse(line.slice(7));
    } catch {
      return null;
    }
  }

  /** An upload's refusal before its body is read: its size, and the room. Null: read it. */
  early(path, length) {
    const url = new URL(path, 'http://station');
    const p = url.pathname;
    const podcast = /\/podcast(\/opus)?$/.test(p);
    const max = podcast ? (p.endsWith('/opus') ? this.limits.opusMb : this.limits.mp3Mb) : this.limits.uploadMb;
    if (length > max * MB) return [413, { error: `the file is larger than ${max} MB`, kind: 'too-big' }];
    const s = this.spaceNow();
    if (this.spaceIs !== 'unknown' && s.free_bytes - length < s.min_free_bytes) return [507, { error: 'the station has too little space to take this file', kind: 'no-room' }];
    return null;
  }

  /** A file arrived whole: `head` is its first bytes, `length` its size. */
  upload(method, path, { head, length }) {
    const url = new URL(path, 'http://station');
    const p = url.pathname;
    this.calls.push({ method, path, body: { length } });
    this.uploadsSeen.push({ path, length });
    if (this.libraryUp === 'older') return [404, { error: 'not found' }];
    const me = this.me();
    const by = me.account.name;
    const facts = LibraryStation.facts(head);
    let m;
    if (p === '/api/v1/library/tracks' && method === 'PUT') {
      if (me.role !== 'admin' && me.role !== 'producer') return [403, { error: 'Only a producer or an admin adds tracks.' }];
      const category = url.searchParams.get('category') ?? '';
      if (!/^[a-z0-9_-]{1,32}$/.test(category)) return [422, { error: 'a category is small letters, digits, - and _, at most 32', field: 'category' }];
      if (!facts || facts.as === 'pdf') return [422, { error: 'the file is not audio the station can read', kind: 'not-audio' }];
      if (facts.fail) return [500, { error: facts.fail }];
      const seconds = facts.seconds ?? 200;
      if (seconds > this.limits.seconds) return [422, { error: `the file is longer than ${this.limits.seconds} s`, kind: 'too-long' }];
      const tags = { title: facts.tags?.title ?? '', artist: facts.tags?.artist ?? '', album: facts.tags?.album ?? '' };
      const title = (url.searchParams.get('title') ?? '').trim() || tags.title;
      const artist = (url.searchParams.get('artist') ?? '').trim() || tags.artist;
      if (!title || !artist) {
        const missing = !title && !artist ? 'No title or artist in the file’s tags.' : !title ? 'No title in the file’s tags.' : 'No artist in the file’s tags.';
        return [422, { error: `${missing} Send it again with a title and an artist.`, kind: 'needs-details', tags }];
      }
      const t = this.put({ title, artist, album: tags.album, category, duration_ms: seconds * 1000, loudness_lufs: facts.lufs ?? -12.4, added_ms: this.now * 1000, added_by: by });
      const { planned: _planned, ...track } = t;
      return [201, track];
    }
    if ((m = /^\/api\/v1\/shows\/([^/]+)\/series\/(\d+)\/episodes\/(\d+)\/podcast(\/opus)?$/.exec(p)) && method === 'PUT') {
      const found = this.episodeOf(m[1], +m[2], +m[3]);
      if (!found) return [404, { error: 'that episode does not exist' }];
      const { ep, show } = found;
      const v = this.podcastView(ep, show);
      if (!v.may_change) return [403, { error: 'Publishing is for this show’s presenter, a producer or an admin.' }];
      if (v.refusal) return [409, { ...v.refusal }];
      const lim = this.podcastLimits();
      const as = facts?.as ?? null;
      if (m[4]) {
        if (!v.enclosure) return [409, { error: 'Publish the episode first; the Opus copy goes with a published file.', kind: 'not-published' }];
        if (as !== 'opus') return [422, { error: `This is ${as ?? 'not sound'}. The Opus copy is an Ogg Opus file.`, kind: 'not-podcast' }];
        const rec = this.pods.get(this.key(ep));
        rec.opus = { file: rec.enclosure.file.replace(/\.[a-z0-9]+$/, '.opus'), mime: 'audio/ogg', length, duration_ms: rec.enclosure.duration_ms };
        return [200, this.podcastView(ep, show)];
      }
      if (as !== 'mp3' && as !== 'm4a') return [422, { error: `This is ${as ?? 'not sound'}. A podcast episode is an MP3 or an M4A, and the station does not convert. Export one from your editor and send it.`, kind: 'not-podcast' }];
      if (as === 'm4a' && length > lim.max_m4a_bytes) return [413, { error: `an M4A may be at most ${lim.max_m4a_bytes / MB} MB here (an MP3 ${lim.max_mp3_bytes / MB} MB)`, kind: 'too-big' }];
      const seconds = facts.seconds ?? 7080;
      if (seconds > lim.max_seconds) return [422, { error: `the file is longer than ${lim.max_seconds} s`, kind: 'too-long' }];
      let caller = null;
      if (v.callers_seen === 0) {
        const said = url.searchParams.get('caller');
        if (said !== 'yes' && said !== 'no') return [422, { error: 'Say whether a caller is heard in this file: `caller=yes` or `caller=no`.', kind: 'caller-answer' }];
        caller = said === 'yes';
        if (caller && this.callerDays === 0) return [409, { error: 'It cannot be published: callers at this station are told their call is kept only until the show ends.', kind: 'callers-not-kept' }];
      }
      const name = `${ep.slug}-s${m[2]}-e${m[3]}-${String(++this.seq).padStart(8, '0')}`;
      // A replace deletes the Opus copy with the old file.
      this.pods.set(this.key(ep), { enclosure: { file: `${name}.${as}`, mime: as === 'mp3' ? 'audio/mpeg' : 'audio/mp4', length, duration_ms: seconds * 1000 }, opus: null, published_by: by, published_ms: this.now * 1000, caller, taken_down_ms: null, taken_down_reason: null });
      return [200, this.podcastView(ep, show)];
    }
    return [404, { error: 'not found' }];
  }

  episodeOf(slug, series, number) {
    const show = this.shows.find((s) => s.slug === slug);
    const ep = this.episodes.find((e) => e.slug === slug && e.number === number);
    if (!show || !ep || show.series[0]?.number !== series) return null;
    return { ep, show };
  }

  handle(method, path, body) {
    const url = new URL(path, 'http://station');
    const p = url.pathname;
    let m;
    const pod = /^\/api\/v1\/shows\/([^/]+)\/series\/(\d+)\/episodes\/(\d+)\/podcast(?:\/(listen))?$/.exec(p);
    if (!p.startsWith('/api/v1/library/') && !pod) return super.handle(method, path, body);
    this.calls.push({ method, path, body });
    // A station older than 1.5 has none of these routes.
    if (this.libraryUp === 'older') return [404, { error: 'not found' }];
    const me = this.me();
    const q = url.searchParams;

    if (pod) {
      const found = this.episodeOf(pod[1], +pod[2], +pod[3]);
      if (!found) return [404, { error: 'that episode does not exist' }];
      const { ep, show } = found;
      if (me.role === 'screener' && (pod[4] || method !== 'GET')) return [403, { error: 'Publishing is for this show’s presenter, a producer or an admin.' }];
      const v = this.podcastView(ep, show);
      if (pod[4] === 'listen' && method === 'POST') {
        const which = q.get('file') === 'opus' ? 'opus' : 'enclosure';
        if (!v[which]) return [404, { error: 'nothing is published for this episode' }];
        const t = this.ticket(`podcast:${pod[1]}/${pod[2]}/${pod[3]}:${which}`);
        return [200, { path: `${p.replace(/\/listen$/, '/audio')}?file=${which}&ticket=${t}`, expires_ms: this.now * 1000 + 15 * 60_000 }];
      }
      if (method === 'GET') return [200, v];
      if (method === 'DELETE') {
        if (!v.may_change) return [403, { error: 'Publishing is for this show’s presenter, a producer or an admin.' }];
        if (!v.enclosure) return [409, { error: 'Nothing is published for this episode.', kind: 'not-published' }];
        this.pods.delete(this.key(ep));
        return [200, this.podcastView(ep, show)];
      }
      return [405, { error: 'not here' }];
    }

    if (me.role === 'screener') return [403, { error: 'The library is for presenters, producers and admins.' }];
    if (this.libraryUp === 'not-set-up') return [503, { error: 'playout is not configured: no library directory' }];
    if (this.libraryUp === 'refused') return [500, { error: 'the library folder /app/data/library cannot be read: permission denied' }];
    const change = me.role === 'admin' || me.role === 'producer';

    if (p === '/api/v1/library/space' && method === 'GET') return [200, this.spaceNow()];

    if (p === '/api/v1/library/between-shows') {
      if (method === 'GET') return [200, this.between()];
      if (method !== 'PUT') return [405, { error: 'not here' }];
      if (me.role !== 'admin') return [403, { error: 'Only an admin chooses what plays between shows.' }];
      if (this.betweenRefusal) return this.betweenRefusal;
      const cats = body?.categories ?? [];
      if (this.apiClocks && !body?.replace && cats.length) return [409, { error: 'The default clock was set another way. Send `replace: true` to put Play between shows in its place.' }];
      if (this.apiClocks && body?.replace) this.apiClocks = null;
      if (!this.apiClocks) this.ticked = cats.filter((c) => this.tracks.some((t) => t.category === c));
      return [200, { ...this.between(), gaps: this.gaps }];
    }

    if (p === '/api/v1/library/tracks' && method === 'GET') {
      const text = (q.get('q') ?? '').trim().toLowerCase();
      const [cat, len, loud, playing, sort] = ['category', 'length', 'loudness', 'playing', 'sort'].map((k) => q.get(k) ?? '');
      const lenOf = (t) => (t.duration_ms < 60_000 ? 'short' : t.duration_ms <= 600_000 ? 'mid' : 'long');
      const loudOf = (t) => (t.loudness_lufs === null ? 'unmeasured' : Math.abs(t.loudness_lufs - LIBRARY_LUFS) <= 3 ? 'near' : t.loudness_lufs < LIBRARY_LUFS ? 'quieter' : 'louder');
      let rows = this.tracks.filter((t) => (!text || `${t.title}\n${t.artist}\n${t.album}`.toLowerCase().includes(text)) && (!cat || t.category === cat) && (!len || lenOf(t) === len) && (!loud || loudOf(t) === loud) && (!playing || (playing === 'on') === t.enabled));
      const by = {
        title: (a, b) => a.title.localeCompare(b.title, 'en'),
        artist: (a, b) => a.artist.localeCompare(b.artist, 'en') || a.title.localeCompare(b.title, 'en'),
        category: (a, b) => a.category.localeCompare(b.category) || a.title.localeCompare(b.title, 'en'),
        length: (a, b) => a.duration_ms - b.duration_ms,
        loudness: (a, b) => (a.loudness_lufs ?? -99) - (b.loudness_lufs ?? -99),
        added: (a, b) => (b.added_ms ?? 0) - (a.added_ms ?? 0),
      }[sort || 'title'];
      if (!by) return [422, { error: '`title`, `artist`, `category`, `length`, `loudness` or `added`', field: 'sort' }];
      rows = [...rows].sort(by);
      const offset = +(q.get('offset') ?? 0);
      const limit = Math.min(500, +(q.get('limit') ?? 200) || 200);
      return [200, { tracks: rows.slice(offset, offset + limit).map((t) => this.view(t)), matching: rows.length, matching_ms: rows.reduce((n, t) => n + t.duration_ms, 0), all: this.tracks.length, all_ms: this.tracks.reduce((n, t) => n + t.duration_ms, 0), switched_off: this.tracks.filter((t) => !t.enabled).length, library_lufs: LIBRARY_LUFS }];
    }

    if ((m = /^\/api\/v1\/library\/tracks\/([^/]+)\/listen$/.exec(p)) && method === 'POST') {
      const t = this.tracks.find((x) => x.id === m[1]);
      if (!t) return [404, { error: 'that track does not exist' }];
      return [200, { path: `/api/v1/library/tracks/${t.id}/audio?ticket=${this.ticket(`track:${t.id}`)}`, expires_ms: this.now * 1000 + 15 * 60_000 }];
    }

    if ((m = /^\/api\/v1\/library\/tracks\/([^/]+)$/.exec(p))) {
      const t = this.tracks.find((x) => x.id === m[1]);
      if (!t) return [404, { error: 'that track does not exist' }];
      if (!change) return [403, { error: 'Only a producer or an admin changes tracks.' }];
      if (method === 'DELETE') {
        this.tracks = this.tracks.filter((x) => x !== t);
        return [204, null];
      }
      if (method !== 'PATCH') return [405, { error: 'not here' }];
      const b = body ?? {};
      for (const f of ['title', 'artist']) if (b[f] !== undefined && b[f] !== null && !String(b[f]).trim()) return [422, { error: `a track needs ${f === 'title' ? 'a title' : 'an artist'}`, field: f }];
      if (b.category !== undefined && b.category !== null && !/^[a-z0-9_-]{1,32}$/.test(b.category)) return [422, { error: 'a category is small letters, digits, - and _, at most 32', field: 'category' }];
      if (b.isrc && !/^[A-Za-z]{2}-?[A-Za-z0-9]{3}-?\d{2}-?\d{5}$/.test(b.isrc)) return [422, { error: 'an ISRC is twelve letters and digits, such as ZZ-KET-26-00014', field: 'isrc' }];
      const plays = b.category !== undefined || b.enabled !== undefined;
      if (plays && me.preparing) return [409, { error: 'This window is preparing. Switch to Live to change what plays.' }];
      for (const f of ['title', 'artist', 'album', 'label', 'category', 'enabled']) if (b[f] !== undefined && b[f] !== null) t[f] = typeof b[f] === 'string' ? b[f].trim() : b[f];
      if (b.isrc !== undefined) t.isrc = b.isrc;
      const { planned: _planned, ...track } = t;
      return [200, { track, replanned: plays, gaps: [] }];
    }
    return [404, { error: 'not found' }];
  }
}
