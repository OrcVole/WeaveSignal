// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// The schedule calendar's model, with no page: the station's wall clock in its own zone (so a
// clocks-back Sunday has 25 hours and the axis stays in wall-clock time, calendar.md §1), the
// week's blocks from the control plane's episodes, automation filling every gap by the clock
// of each local hour (ADR-0045), conflicts, a moved instance, and the editor's field markers
// (inherited, set here, as aired; ADR-0055). Pure, so it is tested on its own.

import type { RehearsalBlock, ScheduleDate } from '../lib/api.ts';
import type { CardFields, Clock, HostFrom, Resolved, Show, WeekEpisode, WeekHour } from '../lib/schedule.ts';

export const HOUR_MS = 3_600_000;
export const DAY_MS = 24 * HOUR_MS;

/** A moment as the station's wall clock reads it. */
export interface Parts {
  y: number;
  m: number;
  d: number;
  hh: number;
  mm: number;
  /** Monday is 0. */
  wd: number;
}

const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
const formats = new Map<string, Intl.DateTimeFormat>();

function formatter(zone: string): Intl.DateTimeFormat {
  let f = formats.get(zone);
  if (!f) {
    f = new Intl.DateTimeFormat('en-GB', {
      timeZone: zone,
      hourCycle: 'h23',
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
      weekday: 'short',
    });
    formats.set(zone, f);
  }
  return f;
}

/** The wall clock in `zone` at `ms`. */
export function parts(ms: number, zone: string): Parts {
  const p: Record<string, string> = {};
  for (const x of formatter(zone).formatToParts(new Date(ms))) p[x.type] = x.value;
  return {
    y: Number(p.year),
    m: Number(p.month),
    d: Number(p.day),
    hh: Number(p.hour) % 24,
    mm: Number(p.minute),
    wd: (WEEKDAYS.indexOf(p.weekday) + 7) % 7,
  };
}

/** The moment at which `zone`'s wall clock reads `p` (the first one, on a clocks-back night). */
export function instant(p: Pick<Parts, 'y' | 'm' | 'd' | 'hh' | 'mm'>, zone: string): number {
  const asUtc = (q: Pick<Parts, 'y' | 'm' | 'd' | 'hh' | 'mm'>) => Date.UTC(q.y, q.m - 1, q.d, q.hh, q.mm);
  const want = asUtc(p);
  let guess = want;
  for (let i = 0; i < 3; i++) {
    const got = asUtc(parts(guess, zone));
    if (got === want) break;
    guess += want - got;
  }
  // On a clocks-back night two moments read the same; take the earlier.
  const earlier = guess - HOUR_MS;
  return asUtc(parts(earlier, zone)) === want ? earlier : guess;
}

/** A floating Date for a calendar library that draws local time: the station's wall clock at
 *  `ms`, in this machine's zone, so the grid shows station time whatever the machine's zone. */
export function floating(ms: number, zone: string): Date {
  const p = parts(ms, zone);
  return new Date(p.y, p.m - 1, p.d, p.hh, p.mm);
}

/** The moment a floating Date (station wall clock, in this machine's zone) names. */
export function fromFloating(d: Date, zone: string): number {
  return instant({ y: d.getFullYear(), m: d.getMonth() + 1, d: d.getDate(), hh: d.getHours(), mm: d.getMinutes() }, zone);
}

/** The week around `ms`: Monday 00:00 station time and each day's start, eight entries so the
 *  last is the next Monday; a clocks-back day is 25 hours between its start and the next. */
export function weekOf(ms: number, zone: string): { start: number; days: number[] } {
  const p = parts(ms, zone);
  const monday = new Date(Date.UTC(p.y, p.m - 1, p.d - p.wd));
  const days = Array.from({ length: 8 }, (_, i) => {
    const d = new Date(monday.getTime() + i * DAY_MS);
    return instant({ y: d.getUTCFullYear(), m: d.getUTCMonth() + 1, d: d.getUTCDate(), hh: 0, mm: 0 }, zone);
  });
  return { start: days[0], days };
}

/** `25 h · clocks go back`, `23 h · clocks go forward`, or `24 h`. */
export function dayLength(days: number[], i: number): string {
  const h = Math.round((days[i + 1] - days[i]) / HOUR_MS);
  return h === 24 ? '24 h' : h > 24 ? `${h} h · clocks go back` : `${h} h · clocks go forward`;
}

const pad = (n: number) => String(n).padStart(2, '0');

export function hm(ms: number, zone: string): string {
  const p = parts(ms, zone);
  return `${pad(p.hh)}:${pad(p.mm)}`;
}

/** `Sat 24 Oct`. */
export function dayWords(ms: number, zone: string): string {
  const p = parts(ms, zone);
  return `${WEEKDAYS[p.wd]} ${p.d} ${MONTHS[p.m - 1]}`;
}

/** `Wednesday 18 November`, for a day's tooltip and its accessible name. */
export function longDayWords(ms: number, zone: string): string {
  const p = parts(ms, zone);
  return new Intl.DateTimeFormat('en-GB', { weekday: 'long', day: 'numeric', month: 'long', timeZone: 'UTC' }).format(new Date(Date.UTC(p.y, p.m - 1, p.d)));
}

/** `Wed 18 November 2026`, the toolbar's range in the Day view. */
export function dayRangeWords(ms: number, zone: string): string {
  const p = parts(ms, zone);
  const month = new Intl.DateTimeFormat('en-GB', { month: 'long', timeZone: 'UTC' }).format(new Date(Date.UTC(p.y, p.m - 1, 1)));
  return `${WEEKDAYS[p.wd]} ${p.d} ${month} ${p.y}`;
}

export const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** `Sat 24 Oct 2026 · 20:00–23:00`. */
export function whenWords(start: number, end: number, zone: string): string {
  const p = parts(start, zone);
  return `${WEEKDAYS[p.wd]} ${p.d} ${MONTHS[p.m - 1]} ${p.y} · ${hm(start, zone)}–${hm(end, zone)}`;
}

/** `19 – 25 October 2026` for the toolbar. */
export function rangeWords(days: number[], zone: string): string {
  const a = parts(days[0], zone);
  const b = parts(days[6], zone);
  const month = (p: Parts) => new Intl.DateTimeFormat('en-GB', { month: 'long' }).format(new Date(Date.UTC(p.y, p.m - 1, 1)));
  if (a.m === b.m) return `${a.d} – ${b.d} ${month(a)} ${a.y}`;
  if (a.y === b.y) return `${a.d} ${month(a)} – ${b.d} ${month(b)} ${a.y}`;
  return `${a.d} ${month(a)} ${a.y} – ${b.d} ${month(b)} ${b.y}`;
}

/** `7 h 30`, `1 h`, `45 min`. */
export function lengthWords(ms: number): string {
  const m = Math.round(ms / 60_000);
  const h = Math.floor(m / 60);
  const r = m % 60;
  if (!h) return `${r} min`;
  return r ? `${h} h ${pad(r)}` : `${h} h`;
}

/** The Studios view's two columns, by the ids the station gives them (1.3.0): everything on air,
 *  and the rehearsal studio, which never is. */
export const STUDIO = 'studio';
export const REHEARSAL = 'rehearsal';

/** What the grid draws: an episode, a date from a show's rule that nobody has drafted yet, or
 *  automation filling a gap by the clock of each local hour. */
export interface Block {
  id: string;
  kind: 'episode' | 'rule' | 'automation';
  /** Epoch ms. */
  start: number;
  end: number;
  show: string;
  slug: string;
  /** The show's bank slot, 1 to 12 (ADR-0066); null for automation. */
  colour: number | null;
  series: number | null;
  number: number | null;
  title: string;
  hosts: string[];
  /** A date from a rule (the show or series has one). */
  weekly: boolean;
  /** A dotted block's rule date (`2027-01-05`), which Skip this date acts on. */
  on?: string;
  aired: boolean;
  frozen: boolean;
  conflict: boolean;
  /** `was 07:00` on an instance moved off its rule's time this week. */
  moved: string | null;
  /** Automation: the clock's name. */
  clock: string | null;
  /** The column of the Studios view the block is in (1.3.0). Everything that goes on air is in
   *  `studio`, wherever its host is: there is one programme. Null only on a block made without
   *  one (a test's); the grid puts it in the first column. */
  studio: string | null;
  /** Where the show's host comes from (1.3.0): the room, or their own studio with a show key
   *  (the Studios view's *Own studio* chip). Absent on a dotted date and on automation, and
   *  from a station older than 1.3.0. */
  from?: HostFrom;
  /** An episode made beforehand and played out (ADR-0188), not presented live. */
  prerecorded?: boolean;
}

/** `Tue 6 Apr` for a wall-clock date (`2027-04-06`, or a date and time), or null when it is not one. */
export function isoDayWords(iso: string): string | null {
  const o = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso);
  if (!o) return null;
  const [y, m, d] = [Number(o[1]), Number(o[2]), Number(o[3])];
  return `${WEEKDAYS[(new Date(Date.UTC(y, m - 1, d)).getUTCDay() + 6) % 7]} ${d} ${MONTHS[m - 1]}`;
}

/** What the MOVED chip says, or null when the episode is where its rule put it.
 *
 *  A station that stores rules says which rule date an episode fills (`occurrence`): an
 *  episode aired on another day says `was Tue 6 Apr`, one at another time that day `was 07:00`,
 *  and one made or left by hand (no `occurrence`) is not moved, it is its own. The rule is not
 *  expanded here: the two are only compared. An older station sends no `occurrence`, and the
 *  episode is read against its weekly slot in the same week, as it always was. */
export function movedWords(w: Pick<WeekEpisode, 'episode' | 'resolved'>, start: number, zone: string): string | null {
  const p = parts(start, zone);
  const at = p.hh * 60 + p.mm;
  const clock = (n: number) => `${pad(Math.floor(n / 60))}:${pad(n % 60)}`;
  const occ = w.episode.occurrence;
  if (occ !== undefined) {
    const o = /^(\d{4})-(\d{2})-(\d{2})/.exec(occ ?? '');
    if (!o) return null;
    const [y, m, d] = [Number(o[1]), Number(o[2]), Number(o[3])];
    if (y !== p.y || m !== p.m || d !== p.d) return `was ${isoDayWords(occ!)}`;
    const usual = w.resolved.rule?.start ?? w.resolved.slot?.start ?? null;
    if (usual === null || usual === at) return null;
    // A start the clocks moved (01:30 on the night they go forward) is the rule's own time.
    if (instant({ y, m, d, hh: Math.floor(usual / 60), mm: usual % 60 }, zone) === start) return null;
    return `was ${clock(usual)}`;
  }
  const slot = w.resolved.slot;
  if (!slot) return null;
  if (p.wd === slot.weekday - 1 && at === slot.start) return null;
  return p.wd === slot.weekday - 1 ? `was ${clock(slot.start)}` : `was ${WEEKDAYS[slot.weekday - 1]} ${clock(slot.start)}`;
}

/** The week's episodes as blocks; an episode with no air time or length draws nothing. */
export function episodeBlocks(eps: WeekEpisode[], zone: string, now: number): Block[] {
  const out: Block[] = [];
  for (const w of eps) {
    const r = w.resolved;
    if (w.episode.air_at === null) continue;
    const start = w.episode.air_at * 1000;
    const minutes = r.episode?.minutes ?? w.episode.minutes ?? r.rule?.minutes ?? r.slot?.minutes ?? 60;
    const end = start + minutes * 60_000;
    out.push({
      id: `ep:${w.episode.id}`,
      kind: 'episode',
      start,
      end,
      show: r.show,
      slug: r.slug,
      colour: r.colour_slot,
      series: w.series.number,
      number: w.episode.number,
      title: r.episode?.title ?? w.episode.title,
      hosts: r.hosts,
      weekly: !!(r.rule ?? r.slot),
      aired: w.episode.aired_at !== null || end <= now,
      frozen: w.episode.aired_at !== null,
      conflict: false,
      moved: movedWords(w, start, zone),
      clock: null,
      // An older station sends neither: it has the one studio, and its hosts are in the room.
      studio: w.studio ?? STUDIO,
      from: w.from === 'own' ? 'own' : 'room',
      prerecorded: w.episode.kind === 'prerecorded',
    });
  }
  return markConflicts(out);
}

/** Every block that shares time with another carries CONFLICT, an episode and a dotted date
 *  alike (week-clashes.md: a date nobody has drafted clashes too, and never said so).
 *
 *  The rule is never keyed on the studio column (rehearsal-mode-build-plan.md section 2.1):
 *  there is one programme, so two shows that overlap on air clash wherever their hosts are, a
 *  host in their own studio and one in the room alike. The rehearsal studio's bookings and
 *  sessions are not blocks at all (`rehearsalBlocks`), so one beside an episode is never a
 *  clash. Automation never conflicts, it yields. */
export function markConflicts(blocks: Block[]): Block[] {
  const all = blocks.filter((b) => b.kind !== 'automation');
  for (const a of all) {
    for (const b of all) {
      if (a !== b && a.start < b.end && b.start < a.end) a.conflict = true;
    }
  }
  return blocks;
}

/** The dotted blocks: each date a show's rule gives in the window that no episode fills yet,
 *  as the control plane sent it with the week (`dates`). The studio expands nothing (new-show.md
 *  section 8); a station too old to send them (`null`) draws none. `shows` gives each show's
 *  name and colour. */
export function dateBlocks(dates: readonly ScheduleDate[] | null, shows: readonly Pick<Show, 'slug' | 'name' | 'colour_slot'>[]): Block[] {
  const out: Block[] = [];
  for (const d of dates ?? []) {
    const s = shows.find((x) => x.slug === d.show);
    if (!s) continue;
    const start = d.start * 1000;
    out.push({
      id: `rule:${s.slug}:${d.on || start}`,
      kind: 'rule',
      start,
      end: start + d.minutes * 60_000,
      show: s.name,
      slug: s.slug,
      colour: s.colour_slot,
      series: d.series,
      number: d.number,
      title: '',
      hosts: [],
      weekly: true,
      on: d.on,
      aired: false,
      frozen: false,
      conflict: false,
      moved: d.moved_from && isoDayWords(d.moved_from) ? `was ${isoDayWords(d.moved_from)}` : null,
      clock: null,
      studio: STUDIO,
    });
  }
  return out;
}

/** The clock of a local hour, by name; `default` for the hours the grid leaves to the default
 *  clock, and null for hours nothing fills (the fallback's). */
export function clockAt(ms: number, zone: string, hours: WeekHour[], clocks: Clock[], fallback: string | null): string | null {
  const p = parts(ms, zone);
  const id = hours.find((h) => h.weekday === p.wd && h.hour === p.hh)?.clock ?? fallback;
  if (!id) return null;
  return clocks.find((c) => c.id === id)?.name ?? 'Automation';
}

/** Automation fills every gap between the week's blocks, one block per run of local hours
 *  with the same clock, so the week is never silent and nobody schedules it by hand. */
export function automationBlocks(
  blocks: Block[],
  days: number[],
  zone: string,
  hours: WeekHour[],
  clocks: Clock[],
  defaultClock: string | null,
): Block[] {
  const out: Block[] = [];
  const busy = blocks.filter((b) => b.kind !== 'automation').sort((a, b) => a.start - b.start);
  for (let day = 0; day < 7; day++) {
    const dayStart = days[day];
    const dayEnd = days[day + 1];
    let cursor = dayStart;
    const gaps: [number, number][] = [];
    for (const b of busy) {
      if (b.end <= cursor || b.start >= dayEnd) continue;
      if (b.start > cursor) gaps.push([cursor, Math.min(b.start, dayEnd)]);
      cursor = Math.max(cursor, b.end);
    }
    if (cursor < dayEnd) gaps.push([cursor, dayEnd]);
    for (const [from, to] of gaps) {
      // Split the gap where the clock of the local hour changes.
      let runStart = from;
      let runClock = clockAt(from, zone, hours, clocks, defaultClock);
      let t = from - (from % HOUR_MS) + HOUR_MS;
      for (; t < to; t += HOUR_MS) {
        const c = clockAt(t, zone, hours, clocks, defaultClock);
        if (c !== runClock) {
          out.push(auto(day, runStart, t, runClock));
          runStart = t;
          runClock = c;
        }
      }
      out.push(auto(day, runStart, to, runClock));
    }
  }
  return out;
}

function auto(day: number, start: number, end: number, clock: string | null): Block {
  return {
    id: `auto:${day}:${start}`,
    kind: 'automation',
    start,
    end,
    show: clock ?? 'Automation',
    slug: '',
    colour: null,
    series: null,
    number: null,
    title: '',
    hosts: [],
    weekly: false,
    aired: false,
    frozen: false,
    conflict: false,
    moved: null,
    clock,
    studio: STUDIO,
  };
}

/** What the Rehearsal column draws (1.3.0, rehearsal-mode-build-plan.md section 2): a booking,
 *  the studio held ahead for a show, or a session, the studio as it was used or is being used.
 *  Not a `Block`: nothing here goes on air, so it never clashes with a show, automation never
 *  yields to it, and it is never drawn in the week. */
export interface Rehearsal {
  /** `reh:<the station's id>`: the selection's id, apart from every block's. */
  id: string;
  /** The booking's or the session's id at the station. */
  ref: string;
  kind: 'booking' | 'session';
  /** Epoch ms. An open session ends at `now`. */
  start: number;
  end: number;
  show: string;
  slug: string;
  /** The show's bank slot, 1 to 12 (ADR-0066). */
  colour: number | null;
  /** Who booked it, or who opened the session. */
  by: string;
  /** A session still open. Never a booking. */
  open: boolean;
  /** How a session ended; null while open and for a booking. */
  ended: 'ended' | 'moved' | 'idle' | null;
  /** It is over. */
  past: boolean;
}

/** The selection's id for a booking or a session. */
export const rehearsalId = (ref: string): string => `reh:${ref}`;
/** Whether a selection's id names a booking or a session (or the booking being made). */
export const isRehearsalId = (id: string | null | undefined): boolean => !!id && id.startsWith('reh:');

/** The Rehearsal column's blocks from what the station sent with the week (`rehearsals`),
 *  bookings first, each kind by start. A session still open runs to `now`: the station's own
 *  end for it was the moment the week was read, and the week is not read again every minute. */
export function rehearsalBlocks(raw: readonly RehearsalBlock[], now: number): Rehearsal[] {
  const out = raw.map((r): Rehearsal => {
    const open = r.kind === 'session' && r.open;
    const end = open ? Math.max(now, r.start_ms) : r.end_ms;
    return {
      id: rehearsalId(r.id),
      ref: r.id,
      kind: r.kind,
      start: r.start_ms,
      end,
      show: r.show_name || r.show,
      slug: r.show,
      colour: r.colour_slot >= 1 && r.colour_slot <= 12 ? r.colour_slot : null,
      by: r.by,
      open,
      ended: r.kind === 'session' && !open ? (r.ended ?? 'ended') : null,
      past: !open && end <= now,
    };
  });
  return out.sort((a, b) => (a.kind === b.kind ? a.start - b.start || a.id.localeCompare(b.id) : a.kind === 'booking' ? -1 : 1));
}

/** Which marker an editor field carries (calendar.md §4). */
export type Marker = 'inherited' | 'set' | 'frozen' | 'own';

export function marker(r: Pick<Resolved, 'inherited' | 'frozen'>, field: string, inheritable = true): Marker {
  if (r.frozen) return 'frozen';
  if (!inheritable) return 'own';
  return r.inherited.includes(field) ? 'inherited' : 'set';
}

/** `Ep 212`, `S3 Ep 7 · Ghost Train night`. */
export function episodeLine(b: Block): string {
  if (b.number === null) return '';
  const n = b.series !== null && b.series > 1 ? `S${b.series} Ep ${b.number}` : `Ep ${b.number}`;
  return b.title ? `${n} · ${b.title}` : n;
}

/** Initials for a person chip: `SC`, `CM` (the first and the last word). */
export function initials(name: string): string {
  const w = name.trim().split(/\s+/).filter(Boolean);
  if (!w.length) return '?';
  const first = w[0].replace(/^(Dr|Mr|Mrs|Ms|Prof)\.?$/i, '') || w[0];
  const last = w.length > 1 ? w[w.length - 1] : '';
  return ((first[0] ?? '') + (last[0] ?? '')).toUpperCase();
}

/** A show's path segment from its name: `saturday-night-kettle`. */
export function slugOf(name: string): string {
  return name
    .toLowerCase()
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 60);
}

/** An RFC 9557 zoned time for the control plane, `2026-10-24T20:00:00+01:00[Europe/London]`. */
export function zonedString(ms: number, zone: string): string {
  const p = parts(ms, zone);
  const wall = Date.UTC(p.y, p.m - 1, p.d, p.hh, p.mm);
  const offsetMin = Math.round((wall - ms) / 60_000);
  const sign = offsetMin < 0 ? '-' : '+';
  const a = Math.abs(offsetMin);
  return `${p.y}-${pad(p.m)}-${pad(p.d)}T${pad(p.hh)}:${pad(p.mm)}:00${sign}${pad(Math.floor(a / 60))}:${pad(a % 60)}[${zone}]`;
}

/** A `datetime-local` value for the station's wall clock at `ms`. */
export function localInputValue(ms: number, zone: string): string {
  const p = parts(ms, zone);
  return `${p.y}-${pad(p.m)}-${pad(p.d)}T${pad(p.hh)}:${pad(p.mm)}`;
}

/** The moment a `datetime-local` value names in the station's zone. */
export function fromLocalInput(v: string, zone: string): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(v);
  if (!m) return null;
  return instant({ y: Number(m[1]), m: Number(m[2]), d: Number(m[3]), hh: Number(m[4]), mm: Number(m[5]) }, zone);
}

/** Names or tags typed as one line: commas, semicolons or new lines between them. */
export function splitList(s: string): string[] {
  return s
    .split(/[,;\n]/)
    .map((x) => x.trim())
    .filter(Boolean);
}

/** What a corrections-log line changed, one phrase per field: `title: The ferrys → The ferries`.
 *  A list shows its names; nothing prints a field the line did not change. */
export function changeWords(c: { old_values: Record<string, unknown>; new_values: Record<string, unknown> }): string[] {
  const show = (v: unknown): string =>
    Array.isArray(v) ? (v.length ? v.join(', ') : 'none') : v === '' || v === null || v === undefined ? 'empty' : String(v);
  return Object.keys(c.new_values).map((k) => `${k}: ${show(c.old_values[k])} → ${show(c.new_values[k])}`);
}

const WEEKDAY_NAMES = ['monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday', 'sunday'];

/** The card's fields (the cards crate's `CardData`, less the station) from a resolved show,
 *  series or episode, cut to the level asked for. */
export function cardFields(r: Resolved, level: 'show' | 'series' | 'episode', zone: string): CardFields {
  const slot = r.slot
    ? {
        weekday: WEEKDAY_NAMES[r.slot.weekday - 1],
        start: `${pad(Math.floor(r.slot.start / 60))}:${pad(r.slot.start % 60)}`,
        ...(r.slot.minutes !== null
          ? { end: `${pad(Math.floor(((r.slot.start + r.slot.minutes) % 1440) / 60))}:${pad((r.slot.start + r.slot.minutes) % 60)}` }
          : {}),
      }
    : null;
  const f: CardFields = {
    layout: r.layout === 'slate' ? 'slate' : 'poster',
    colour_slot: r.colour_slot,
    show: { name: r.show, slug: r.slug, description: r.description, slot },
    hosts: r.hosts,
    guests: level === 'episode' ? r.guests : [],
  };
  if (level !== 'show' && r.series) {
    f.series = { number: r.series.number, title: r.series.title, first: r.series.first, last: r.series.last, episodes: r.series.episodes };
  }
  if (level === 'episode' && r.episode) {
    f.episode = {
      number: r.episode.number,
      title: r.episode.title,
      air: r.episode.air_at === null ? null : zonedString(r.episode.air_at * 1000, zone),
    };
  }
  return f;
}
