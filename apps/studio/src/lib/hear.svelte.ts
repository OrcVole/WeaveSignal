// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// Listening to a file the station keeps (1.5; docs/reference/design/1-5-library-publishing.md,
// section 3.2): a library track or a published episode, on this computer only. The station
// gives a ticket for a plain audio element (it cannot send the window's sign-in); the sound
// comes from the station and goes to this computer's own sound output, as a web page plays a
// file. It never enters the desk, a mix, a return or the stream.
//
// One thing sounds at a time in a window: starting another stops the first. It stops when its
// page closes, when the tab is left and when the station is switched. A ticket lasts 15 minutes
// and dies with the station's restart: a refusal asks for another, once. The ticket's path is
// never shown and never logged.

import { base } from './api.ts';
import type { ListenTicket } from './libraryApi.ts';
import { onLeave, onStationChange } from './reset.ts';

/** Where the audio element finds a ticket's `path`: a whole address (the station's public one,
 *  where its own is behind a login an audio element cannot pass: Cloudron) as it is; a path on
 *  the station's own address. */
export const audioSrc = (station: string, path: string): string => (/^https?:\/\//.test(path) ? path : `${station}${path}`);

const fresh = () => ({
  /** What is loaded: `track:<id>`, or `episode:<show>/<series>/<episode>`. */
  key: null as string | null,
  sounding: false,
  /** Asked for, and not sounding yet. */
  starting: false,
  atMs: 0,
  ofMs: 0,
  problem: '',
  /** Whose problem it is, so the line is drawn in its place. */
  problemKey: null as string | null,
});

export const hear = $state(fresh());

let el: HTMLAudioElement | null = null;
let ask: (() => Promise<ListenTicket>) | null = null;
let asked = 0;
let retried = false;

const WORDS = {
  refused: 'The station would not give the sound. Try again.',
  link: 'The sound did not come. Check the connection and try again.',
} as const;

function drop(): void {
  asked += 1;
  if (el) {
    el.pause();
    el.removeAttribute('src');
    el.load();
  }
  el = null;
  ask = null;
}

/** Stop whatever sounds, and forget it. */
export function stopHearing(): void {
  drop();
  Object.assign(hear, fresh());
}

/** Stop if this is what sounds (a page that closes stops its own sound only). */
export function stopIf(prefix: string): void {
  if (hear.key?.startsWith(prefix)) stopHearing();
}

onLeave('hear', drop);
onStationChange('hear', stopHearing);

async function load(key: string, from: number): Promise<void> {
  const mine = ++asked;
  hear.starting = true;
  try {
    const t = await ask!();
    if (mine !== asked) return;
    const a = new Audio();
    a.preload = 'auto';
    a.addEventListener('timeupdate', () => {
      if (el === a) hear.atMs = a.currentTime * 1000;
    });
    a.addEventListener('durationchange', () => {
      if (el === a && Number.isFinite(a.duration) && a.duration > 0) hear.ofMs = a.duration * 1000;
    });
    a.addEventListener('playing', () => {
      if (el !== a) return;
      hear.sounding = true;
      hear.starting = false;
      retried = false;
    });
    a.addEventListener('pause', () => {
      if (el === a) hear.sounding = false;
    });
    a.addEventListener('ended', () => {
      if (el !== a) return;
      hear.sounding = false;
      hear.atMs = 0;
      a.currentTime = 0;
    });
    a.addEventListener('error', () => {
      if (el !== a) return;
      // The ticket ended (15 minutes, or the station restarted): ask for another, once.
      if (!retried && ask) {
        retried = true;
        void load(key, hear.atMs);
        return;
      }
      failed(key, WORDS.link);
    });
    el?.pause();
    el = a;
    a.src = audioSrc(base(), t.path);
    if (from > 0) a.currentTime = from / 1000;
    await a.play();
  } catch (e) {
    if (mine !== asked) return;
    // A play() that a newer pause interrupted is not a failure.
    if (e instanceof DOMException && e.name === 'AbortError') return;
    failed(key, e instanceof Error && !(e instanceof DOMException) && !(e instanceof TypeError) && e.message && !/^\d{3}\b/.test(e.message) ? e.message : e instanceof TypeError ? WORDS.link : WORDS.refused);
  }
}

function failed(key: string, words: string): void {
  drop();
  Object.assign(hear, fresh(), { problem: words, problemKey: key });
}

/** Listen, or pause: `key` names the file, `ticket` asks the station for it, `ofMs` is its
 *  length as the station states it (shown before the sound has said its own). */
export function toggle(key: string, ticket: () => Promise<ListenTicket>, ofMs: number): void {
  if (hear.key === key && el) {
    if (el.paused) void el.play().catch(() => {});
    else el.pause();
    return;
  }
  if (hear.key === key && hear.starting) return;
  drop();
  Object.assign(hear, fresh(), { key, ofMs });
  ask = ticket;
  retried = false;
  void load(key, 0);
}

/** Move the position, in milliseconds. */
export function seek(key: string, ms: number): void {
  if (hear.key !== key || !el) return;
  const to = Math.max(0, Math.min(ms, hear.ofMs || ms));
  el.currentTime = to / 1000;
  hear.atMs = to;
}

export const soundingKey = (key: string): boolean => hear.key === key && (hear.sounding || hear.starting);
