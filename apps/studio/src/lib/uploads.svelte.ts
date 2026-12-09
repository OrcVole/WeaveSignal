// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// The window's one upload queue (1.5; docs/reference/design/1-5-library-publishing.md, section
// 5): tracks for the library and a podcast episode's file go to the station one at a time, in
// the order chosen, and go on while another tab is open. The Library tab draws the tracks' rows
// (`library.upload`), an episode's Podcast panel draws its own file, and the frame carries the
// count on each tab.
//
// What the station does not give is not pretended: it keeps nothing of a stopped, dropped or
// refused file, so Send again and Try again send the file from its beginning; it gives no figure
// while it checks a file, so the bar then moves without one; a file that lacks a title is sent
// again with the words typed.

import { FieldError, UploadEnded, forgetFiles, sendFile, type ChosenFile } from './api.ts';
import * as lib from './library.ts';
import type { RefusalKind, RowState } from './library.ts';
import * as api from './libraryApi.ts';
import type { PodcastLimits, PodcastView, Space, Track } from './libraryApi.ts';
import { onLeave, onStationChange } from './reset.ts';
import { studio } from './studio.svelte.ts';

/** Which episode a file is for. */
export interface EpisodeRef {
  show: string;
  series: number;
  episode: number;
}
export const episodeKey = (e: EpisodeRef): string => `${e.show}/${e.series}/${e.episode}`;

export interface Job {
  id: number;
  kind: 'track' | 'episode';
  file: ChosenFile;
  name: string;
  size: number;
  state: RowState;
  /** Bytes gone, and when this sending began (for the time left). */
  sent: number;
  startedAt: number;
  /** A track's words: the category it joins; a title and an artist when typed. */
  category: string;
  title: string;
  artist: string;
  /** The fields are open on the row (Name it…). */
  naming: boolean;
  /** The title was filled from the file's name, to be checked. */
  fromName: boolean;
  /** What a file lacks, as the station said (`NEEDS DETAILS`). */
  lacks: string;
  /** A refused or lost row's line, and whether Send again is offered. */
  line: string;
  again: boolean;
  /** A note on a row that is going again. */
  note: '' | 'again' | 'restart' | 'restarted';
  /** How often the link dropped under this file. */
  drops: number;
  /** The track the station made of it. */
  track: Track | null;
  /** An episode's file: which episode, the answer about a caller, whether it replaces. */
  episode: (EpisodeRef & { caller: 'yes' | 'no' | null; replace: boolean; limits: PodcastLimits | null }) | null;
  /** The Opus copy that follows the episode's file, and what went wrong with it. */
  opus: ChosenFile | null;
  onOpus: boolean;
  opusProblem: string;
  /** The station's answer after an episode's file: its podcast state. */
  view: PodcastView | null;
  /** The reason an episode's file did not arrive, for its panel. */
  reason: string;
}

const fresh = () => ({
  jobs: [] as Job[],
  /** The queue waits for the link to the station. */
  waitingForLink: false,
  /** The tracks' rows are folded. */
  folded: false,
  /** The Library tab's panel is open (Add tracks… with nothing chosen yet, or too little space). */
  open: false as false | 'choose' | 'noroom',
  /** The batch's category. */
  category: 'music',
  /** Counted each time a track is added, so the list reads again. */
  addedTick: 0,
  /** Counted each time an episode's file ends, so its panel reads again. */
  episodeTick: 0,
  /** What the tally last said aloud. */
  spoken: '',
});

export const uploads = $state(fresh());

let nextId = 1;
let running: { id: number; abort: AbortController } | null = null;
let wake: ReturnType<typeof setTimeout> | null = null;
/** The space as the Library tab last read it, for the refusals the studio can tell beforehand. */
let knownSpace: Space | null = null;
let askSpace: (() => Promise<Space | null>) | null = null;

/** The Library store says how the space is read (it owns the footer). */
export function spaceSource(read: () => Promise<Space | null>): void {
  askSpace = read;
}
export function spaceKnown(s: Space | null): void {
  knownSpace = s;
}

function stopEverything(): void {
  if (wake) clearTimeout(wake);
  wake = null;
  running?.abort.abort();
  running = null;
}

onLeave('uploads', stopEverything);
onStationChange('uploads', () => {
  stopEverything();
  void forgetFiles(uploads.jobs.map((j) => j.file));
  Object.assign(uploads, fresh());
  knownSpace = null;
});

// ---- what the tabs read ----

export const trackJobs = (): Job[] => uploads.jobs.filter((j) => j.kind === 'track');
export const goingTracks = (): number => trackJobs().filter((j) => lib.going(j.state)).length;
export const goingEpisodes = (): number => uploads.jobs.filter((j) => j.kind === 'episode' && lib.going(j.state)).length;
export const goingAll = (): number => uploads.jobs.filter((j) => lib.going(j.state)).length;

/** The newest job for an episode, if this window sent one. */
export function episodeJob(e: EpisodeRef): Job | null {
  const key = episodeKey(e);
  for (let i = uploads.jobs.length - 1; i >= 0; i -= 1) {
    const j = uploads.jobs[i];
    if (j.kind === 'episode' && j.episode && episodeKey(j.episode) === key) return j;
  }
  return null;
}

/** How many files go before this one. */
export function ahead(job: Job): number {
  const i = uploads.jobs.indexOf(job);
  return uploads.jobs.slice(0, i < 0 ? 0 : i).filter((j) => lib.going(j.state)).length;
}

/** How long the queue's tracks still take, in words; empty when it cannot be said. */
export function leftAll(now: number): string {
  const cur = uploads.jobs.find((j) => j.state === 'sending');
  if (!cur) return '';
  const own = lib.secondsLeft(cur.sent, cur.size, now - cur.startedAt);
  if (own === null) return '';
  const rate = cur.sent / ((now - cur.startedAt) / 1000);
  const rest = uploads.jobs.filter((j) => j.state === 'waiting').reduce((n, j) => n + j.size, 0);
  return lib.leftWords(own + (rate > 0 ? rest / rate : 0));
}

// ---- adding and removing ----

function blank(kind: Job['kind'], file: ChosenFile): Job {
  return {
    id: nextId++,
    kind,
    file,
    name: file.name,
    size: file.size,
    state: 'waiting',
    sent: 0,
    startedAt: 0,
    category: uploads.category,
    title: '',
    artist: '',
    naming: false,
    fromName: false,
    lacks: '',
    line: '',
    again: false,
    note: '',
    drops: 0,
    track: null,
    episode: null,
    opus: null,
    onOpus: false,
    opusProblem: '',
    view: null,
    reason: '',
  };
}

/** Files chosen for the library: one row each, at the queue's end. */
export function addTracks(files: readonly ChosenFile[]): void {
  if (!files.length) return;
  uploads.open = false;
  uploads.folded = false;
  for (const f of files) uploads.jobs.push(blank('track', f));
  pump();
}

/** An episode's file, with its Opus copy if one was chosen. An earlier file of this window for
 *  the same episode that has ended is forgotten. */
export function addEpisode(e: EpisodeRef, file: ChosenFile, opus: ChosenFile | null, caller: 'yes' | 'no' | null, replace: boolean, limits: PodcastLimits | null): void {
  const key = episodeKey(e);
  const old = uploads.jobs.filter((j) => j.kind === 'episode' && j.episode && episodeKey(j.episode) === key && !lib.going(j.state));
  void forgetFiles(old.flatMap((j) => (j.opus ? [j.file, j.opus] : [j.file])));
  uploads.jobs = uploads.jobs.filter((j) => !old.includes(j));
  const job = blank('episode', file);
  job.episode = { ...e, caller, replace, limits };
  job.opus = opus;
  uploads.jobs.push(job);
  pump();
}

const find = (id: number): Job | undefined => uploads.jobs.find((j) => j.id === id);

/** Take a row away. A file that is going is stopped first. */
export function remove(id: number): void {
  const job = find(id);
  if (!job) return;
  if (running?.id === id) running.abort.abort();
  void forgetFiles(job.opus ? [job.file, job.opus] : [job.file]);
  uploads.jobs = uploads.jobs.filter((j) => j.id !== id);
  pump();
}

/** Stop one file: the upload ends and the station keeps nothing. The row stays, with Send again. */
export function stop(id: number): void {
  const job = find(id);
  if (!job || !lib.going(job.state)) return;
  if (running?.id === id) {
    running.abort.abort();
    return;
  }
  job.state = 'stopped';
  job.line = lib.ROW_LINE.stopped;
  job.note = '';
  if (job.kind === 'episode') uploads.episodeTick += 1;
}

/** Stop every file still to go. What was added stays. */
export function stopAll(): void {
  for (const j of uploads.jobs) if (j.kind === 'track' && j.state === 'waiting') stop(j.id);
  const cur = running && find(running.id);
  if (cur?.kind === 'track') stop(cur.id);
}

/** Send a stopped, lost or refused file again, from its beginning, in its turn. */
export function again(id: number): void {
  const job = find(id);
  if (!job || lib.going(job.state) || job.state === 'added') return;
  job.state = 'waiting';
  job.sent = 0;
  job.drops = 0;
  job.line = '';
  job.again = false;
  job.note = '';
  pump();
}

/** Needs details: send the file again with the words typed. */
export function addWithWords(id: number): string | null {
  const job = find(id);
  if (!job || job.state !== 'details') return null;
  if (!job.title.trim()) return 'A track needs a title.';
  if (!job.artist.trim()) return 'A track needs an artist.';
  job.state = 'waiting';
  job.sent = 0;
  job.drops = 0;
  job.note = 'again';
  pump();
  return null;
}

/** Done: the rows that have ended are cleared, and the panel with them. */
export function done(): void {
  const gone = trackJobs().filter((j) => !lib.going(j.state));
  void forgetFiles(gone.map((j) => j.file));
  uploads.jobs = uploads.jobs.filter((j) => !gone.includes(j));
  uploads.open = false;
  uploads.folded = false;
}

/** An episode's ended file is put away (its panel has said what it had to). */
export function forgetEpisode(e: EpisodeRef): void {
  const key = episodeKey(e);
  const gone = uploads.jobs.filter((j) => j.kind === 'episode' && j.episode && episodeKey(j.episode) === key && !lib.going(j.state));
  if (!gone.length) return;
  void forgetFiles(gone.flatMap((j) => (j.opus ? [j.file, j.opus] : [j.file])));
  uploads.jobs = uploads.jobs.filter((j) => !gone.includes(j));
}

// ---- the runner: one file at a time ----

const linkGood = (): boolean => studio.link === 'live';

function later(ms: number): void {
  if (wake) clearTimeout(wake);
  wake = setTimeout(() => {
    wake = null;
    pump();
  }, ms);
}

/** Start the next waiting file, if nothing is going and the link is there. */
export function pump(): void {
  if (running) return;
  const next = uploads.jobs.find((j) => j.state === 'waiting');
  if (!next) {
    uploads.waitingForLink = false;
    return;
  }
  if (!linkGood()) {
    uploads.waitingForLink = true;
    later(1500);
    return;
  }
  uploads.waitingForLink = false;
  void run(next);
}

function refuse(job: Job, kind: RefusalKind, said = ''): void {
  job.state = 'refused';
  job.note = '';
  const l = job.episode?.limits ?? null;
  if (job.kind === 'episode') {
    job.reason = lib.episodeRefusal(new FieldError(0, said, null, { kind }), job.size, job.name, l);
  } else {
    job.line = lib.refusedLine(kind, { size: job.size, space: knownSpace, said });
    job.again = kind === 'other' || kind === 'broken';
  }
}

async function send(job: Job, file: ChosenFile, path: string, signal: AbortSignal): Promise<unknown> {
  job.state = 'sending';
  job.sent = 0;
  job.size = file.size;
  job.name = file.name;
  job.startedAt = Date.now();
  return sendFile<unknown>(
    file,
    'PUT',
    path,
    (p) => {
      job.sent = p.sent;
      // All of it has gone: what is left is the station's check, which gives no figure.
      if (p.total > 0 && p.sent >= p.total && job.state === 'sending') job.state = 'checking';
    },
    signal,
  );
}

async function run(job: Job): Promise<void> {
  const abort = new AbortController();
  running = { id: job.id, abort };
  try {
    if (job.kind === 'track') {
      if (!knownSpace && askSpace) knownSpace = await askSpace().catch(() => null);
      const before = lib.refusedBefore(job.size, knownSpace);
      if (before) {
        refuse(job, before);
        return;
      }
      const t = (await send(job, job.file, api.uploadPath({ category: job.category, title: job.title, artist: job.artist }), abort.signal)) as Track;
      job.track = t;
      job.state = 'added';
      job.note = '';
      uploads.addedTick += 1;
    } else if (job.episode) {
      const e = job.episode;
      job.onOpus = false;
      job.view = (await send(job, job.file, api.publishPath(e.show, e.series, e.episode, e.caller), abort.signal)) as PodcastView;
      uploads.episodeTick += 1;
      if (job.opus) {
        job.onOpus = true;
        try {
          job.view = (await send(job, job.opus, api.ROUTES.podcastOpus(e.show, e.series, e.episode), abort.signal)) as PodcastView;
        } catch (err) {
          job.opusProblem = err instanceof UploadEnded ? (err.why === 'stopped' ? 'it was stopped' : lib.lostLine(err.sent).replace(/^The link/, 'the link').replace(/\. Nothing of it was kept\.$/, '')) : lib.episodeRefusal(err, job.opus.size, job.opus.name, null).replace(/\.$/, '');
        }
      }
      job.state = 'added';
      job.note = '';
    }
  } catch (e) {
    ended(job, e);
  } finally {
    if (running?.id === job.id) running = null;
    if (job.kind === 'episode' && !lib.going(job.state)) uploads.episodeTick += 1;
    if (job.kind === 'track' && askSpace && (job.state === 'added' || job.state === 'refused')) knownSpace = await askSpace().catch(() => knownSpace);
    pump();
  }
}

function ended(job: Job, e: unknown): void {
  if (e instanceof UploadEnded && e.why === 'stopped') {
    job.state = 'stopped';
    job.line = lib.ROW_LINE.stopped;
    job.reason = 'it was stopped.';
    job.note = '';
    return;
  }
  if (e instanceof UploadEnded) {
    job.drops += 1;
    if (job.drops >= 3) {
      job.state = 'lost';
      job.line = lib.lostLine(e.sent);
      job.reason = `${lib.lostLine(e.sent).replace(/^The link/, 'the link').replace(/ Nothing of it was kept\.$/, '')}`;
      job.note = '';
      return;
    }
    // It goes again from its beginning, by itself, once the link is back.
    job.state = 'waiting';
    job.sent = 0;
    job.note = 'restart';
    return;
  }
  const kind = lib.refusalKind(e);
  if (job.kind === 'track' && kind === 'needs-details') {
    const tags = lib.tagsOf(e);
    job.state = 'details';
    job.lacks = lib.lacksLine(tags);
    job.note = '';
    if (!job.title.trim()) {
      job.title = tags.title || lib.titleFromName(job.name);
      job.fromName = !tags.title;
    }
    if (!job.artist.trim()) job.artist = tags.artist;
    return;
  }
  if (job.kind === 'episode') {
    job.state = 'refused';
    job.note = '';
    job.reason = e instanceof FieldError || e instanceof UploadEnded ? lib.episodeRefusal(e, job.size, job.name, job.episode?.limits ?? null) : `${e instanceof Error && e.message ? e.message.replace(/[.\s]+$/, '') : 'the file could not be sent'}.`;
    return;
  }
  if (e instanceof FieldError) refuse(job, kind, /^\d{3}\b/.test(e.message) ? '' : e.message);
  else {
    job.state = 'refused';
    job.note = '';
    job.again = true;
    job.line = e instanceof Error && e.message ? `${e.message[0].toUpperCase()}${e.message.slice(1).replace(/[.\s]+$/, '')}.` : 'The file could not be sent.';
  }
}

/** A restarted file's note changes once it is going again. */
export function rowNote(job: Job): string {
  if (job.note === 'again') return lib.ROW_LINE.again;
  if (job.note === 'restart') return job.state === 'waiting' ? lib.ROW_LINE.restart : lib.ROW_LINE.restarted;
  return '';
}

// A browser asks before the page is left while files go. (The packaged window's own close
// question is the Rust side's, and is not asked for uploads yet.)
if (typeof window !== 'undefined')
  window.addEventListener('beforeunload', (e) => {
    if (goingAll() > 0) e.preventDefault();
  });
