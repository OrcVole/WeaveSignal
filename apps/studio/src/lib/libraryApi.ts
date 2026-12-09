// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// The library and publishing a podcast episode (1.5): the station's routes as the control plane
// answers them (docs/openapi/weavesignal-v1.json; library.test.ts checks these names against
// it; the station's side is docs `reference/library-and-publishing.md`). The route names are in
// one place (`ROUTES`), so a renamed route is one line.
//
// Three stores stay apart: the library is the music automation plays; carts are fired by key
// (the Carts tab); a published episode is the podcast file (the Schedule tab).

import { FieldError, base, headers, netFetch } from './api.ts';

const id = encodeURIComponent;
const ep = (show: string, series: number, episode: number) => `/api/v1/shows/${id(show)}/series/${series}/episodes/${episode}/podcast`;

export const ROUTES = {
  tracks: '/api/v1/library/tracks',
  track: (t: string) => `/api/v1/library/tracks/${id(t)}`,
  listen: (t: string) => `/api/v1/library/tracks/${id(t)}/listen`,
  space: '/api/v1/library/space',
  between: '/api/v1/library/between-shows',
  podcast: ep,
  podcastOpus: (show: string, series: number, episode: number) => `${ep(show, series, episode)}/opus`,
  podcastListen: (show: string, series: number, episode: number) => `${ep(show, series, episode)}/listen`,
} as const;

/** A track of the library. */
export interface Track {
  id: string;
  title: string;
  artist: string;
  album: string;
  label: string;
  isrc?: string | null;
  category: string;
  /** The station's own copy, `<uuid>.flac`. Never shown. */
  file: string;
  duration_ms: number;
  /** What playout adds to meet the library's level (negative: played quieter). */
  gain_db: number;
  loudness_lufs?: number | null;
  true_peak_dbtp?: number | null;
  enabled: boolean;
  /** When it was added; null for a track from before 1.5. */
  added_ms?: number | null;
  /** A staff member's name, `station key` or `API token <name>`; null from before 1.5. */
  added_by?: string | null;
  /** How often the planned log uses it in the next 24 hours. */
  planned_uses?: number;
}

export type LengthFilter = '' | 'short' | 'mid' | 'long';
export type LoudnessFilter = '' | 'near' | 'quieter' | 'louder' | 'unmeasured';
export type PlayingFilter = '' | 'on' | 'off';
export type TrackSort = 'title' | 'artist' | 'category' | 'length' | 'loudness' | 'added';

export interface TrackQuery {
  q?: string;
  category?: string;
  length?: LengthFilter;
  loudness?: LoudnessFilter;
  playing?: PlayingFilter;
  sort?: TrackSort;
  offset?: number;
  limit?: number;
}

/** A page of the list, with the totals. */
export interface TrackList {
  tracks: Track[];
  /** How many match the search and filters, and their length together. */
  matching: number;
  matching_ms: number;
  /** The whole library. */
  all: number;
  all_ms: number;
  switched_off: number;
  /** The library's level (LUFS): what `near`, `quieter` and `louder` are read against. */
  library_lufs: number;
}

/** The space where the station keeps its sound, and the limits it states. */
export interface Space {
  used_bytes: number;
  tracks: number;
  free_bytes: number;
  disk_bytes: number;
  /** What an upload must leave free: the reserve. */
  min_free_bytes: number;
  /** Under this much free the studio warns (`SPACE LOW`). */
  warn_free_bytes: number;
  other_bytes: number;
  /** The largest upload and the longest track the station takes. */
  max_upload_bytes: number;
  max_seconds: number;
}

export interface Category {
  name: string;
  tracks_on: number;
  tracks: number;
  duration_ms_on: number;
  ticked: boolean;
  /** The clocks that play it, by name; empty: automation never plays it. */
  clocks: string[];
}

export interface BetweenShows {
  categories: Category[];
  /** The clock Play between shows wrote, if any. */
  clock?: string | null;
  default_clock?: string | null;
  /** A default clock was set another way (the API): changing needs `replace`. */
  default_set_elsewhere: boolean;
  default_clock_name?: string | null;
  clock_count: number;
  /** After a save: hours the new plan could not fill, in the station's words. */
  gaps?: string[];
}

export interface TrackChanged {
  track: Track;
  replanned: boolean;
  gaps: string[];
}

export type TrackPatch = Partial<{ title: string; artist: string; album: string; label: string; isrc: string | null; category: string; enabled: boolean }>;

/** A ticket for a plain audio element: a path on the station's own address, for 15 minutes. */
export interface ListenTicket {
  /** With the ticket: a path on the station's own address, or a whole `https://` address on its
   *  public one where the station sets `publishing.listen_public` (Cloudron, 1.5). */
  path: string;
  expires_ms: number;
}

/** A published file. */
export interface PodcastFile {
  file: string;
  mime: string;
  /** Its size in bytes. */
  length: number;
  duration_ms: number;
}

export type PodcastState = 'not-aired' | 'not-published' | 'published' | 'held-back' | 'taken-down' | 'cannot-publish';

export interface PodcastLimits {
  max_seconds: number;
  max_mp3_bytes: number;
  max_m4a_bytes: number;
  max_opus_bytes: number;
}

/** An aired episode's podcast state, as the station says it. */
export interface PodcastView {
  state: PodcastState;
  enclosure?: PodcastFile | null;
  opus?: PodcastFile | null;
  published_by?: string | null;
  published_ms?: number | null;
  caller_heard?: boolean | null;
  /** Callers the station saw on air: more than 0, any file counts as having a caller. */
  callers_seen: number;
  /** How long a caller's call is kept, in days: null no end, 0 nothing after the show. */
  caller_days?: number | null;
  /** When a file with a caller comes down (the published one's date, or what it would be). */
  comes_down_ms?: number | null;
  taken_down_ms?: number | null;
  taken_down_reason?: string | null;
  keyed: boolean;
  commercial_music: boolean;
  /** Whether this person may publish, replace and unpublish here. */
  may_change: boolean;
  /** Why a publish would be refused now, before any file is chosen. */
  refusal?: { kind: string; error: string } | null;
  limits: PodcastLimits;
}

async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await netFetch(`${base()}${path}`, { method, headers: headers(body !== undefined), body: body === undefined ? undefined : JSON.stringify(body) });
  if (res.status === 204) return undefined as T;
  const text = await res.text().catch(() => '');
  let data: { error?: string; field?: string } & Record<string, unknown> = {};
  try {
    data = text ? JSON.parse(text) : {};
  } catch {
    data = {};
  }
  if (!res.ok) throw new FieldError(res.status, typeof data.error === 'string' ? data.error : `${res.status} ${res.statusText}`.trim(), data.field ?? null, data);
  return data as T;
}

/** The query of the list: only what is set is sent. */
export function trackQuery(q: TrackQuery): string {
  const p = new URLSearchParams();
  if (q.q?.trim()) p.set('q', q.q.trim());
  if (q.category) p.set('category', q.category);
  if (q.length) p.set('length', q.length);
  if (q.loudness) p.set('loudness', q.loudness);
  if (q.playing) p.set('playing', q.playing);
  if (q.sort && q.sort !== 'title') p.set('sort', q.sort);
  if (q.offset) p.set('offset', String(q.offset));
  if (q.limit) p.set('limit', String(q.limit));
  const s = p.toString();
  return s ? `?${s}` : '';
}

export const listTracks = (q: TrackQuery = {}) => call<TrackList>('GET', `${ROUTES.tracks}${trackQuery(q)}`);
export const changeTrack = (track: string, patch: TrackPatch) => call<TrackChanged>('PATCH', ROUTES.track(track), patch);
export const deleteTrack = (track: string) => call<void>('DELETE', ROUTES.track(track));
export const listenTrack = (track: string) => call<ListenTicket>('POST', ROUTES.listen(track));
export const space = () => call<Space>('GET', ROUTES.space);
export const betweenShows = () => call<BetweenShows>('GET', ROUTES.between);
export const saveBetweenShows = (categories: string[], replace = false) => call<BetweenShows>('PUT', ROUTES.between, replace ? { categories, replace: true } : { categories });

/** The path a track's file is sent to, with its category and whatever words were typed (left
 *  out, the station reads them from the file's tags). */
export function uploadPath(words: { category: string; title?: string; artist?: string }): string {
  const p = new URLSearchParams();
  p.set('category', words.category);
  if (words.title?.trim()) p.set('title', words.title.trim());
  if (words.artist?.trim()) p.set('artist', words.artist.trim());
  return `${ROUTES.tracks}?${p.toString()}`;
}

export const podcast = (show: string, series: number, episode: number) => call<PodcastView>('GET', ROUTES.podcast(show, series, episode));
export const unpublish = (show: string, series: number, episode: number) => call<PodcastView>('DELETE', ROUTES.podcast(show, series, episode));
export const listenPodcast = (show: string, series: number, episode: number, file: 'enclosure' | 'opus' = 'enclosure') =>
  call<ListenTicket>('POST', `${ROUTES.podcastListen(show, series, episode)}?file=${file}`);
/** The path an episode's file is sent to; `caller` is left out where the station saw a caller. */
export const publishPath = (show: string, series: number, episode: number, caller: 'yes' | 'no' | null) =>
  `${ROUTES.podcast(show, series, episode)}${caller ? `?caller=${caller}` : ''}`;
