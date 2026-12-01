// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// Before the station's first answer (1.3.4). The desk, the screener and the cart wall are drawn
// from the station's view, and until 1.3.3 a window with no view yet drew one anyway, from
// defaults that read as faults: FAULT on the lamp, "No desk", PLAYOUT DOWN, "this station's
// control plane is too old to count listeners". Each was false for the one to two seconds a
// healthy start takes, on every start, switch of station and sign-in.
//
// The rule now: nothing of the station is drawn until the station has said it. What stands in
// the surfaces' place meanwhile (lib/Connecting.svelte, `studio.connecting`) is worked out
// here, from four facts the store keeps (lib/studio.svelte.ts):
//   - a view has arrived, or not;
//   - the station has taken the request for it, or not;
//   - the last try to follow the station failed, and why, kept until a view arrives;
//   - when the wait began.
//
// A real fault is still said promptly, and never as anything else:
//   - what the station or the network reports (a refusal, an address nothing answers at, a
//     stream that closes) is shown at once, in its own words;
//   - silence is given `FIRST_VIEW_WAIT_MS`, then said to be silence;
//   - once a view has arrived, whatever it says is drawn at once, faults included: this module
//     is then out of the way (`known`).
// It never says the station is well, or on air: only a view can.

import type { Tab } from '../../../../packages/ui/keymap.ts';
import { CHIP, type Chip } from '../../../../packages/ui/states.ts';

/**
 * Whether a tab's surface is drawn from the station's view, and so is not drawn before one has
 * arrived: the live desk, the screener (and its Room lane, `chat`) and the cart wall, whose
 * carts come with the view too. The rehearsal desk follows a view of its own and says "Reading
 * the rehearsal studio…" meanwhile; the Schedule and the Keys read what they show themselves;
 * Settings is not a tab.
 */
export function drawnFromView(tab: Tab, deskStudio: 'live' | 'rehearsal'): boolean {
  if (tab === 'desk') return deskStudio === 'live';
  return tab === 'screener' || tab === 'chat' || tab === 'carts';
}

/** How long a window waits calmly for the station's first answer before it says none has come.
 *  A healthy start takes one to two seconds through a VPN (the Windows run of 1.3.3); longer
 *  than that is worth saying, and a failure the app is told of is never waited on at all. */
export const FIRST_VIEW_WAIT_MS = 5000;

/** Where the window stands with the station's first answer. */
export type Arriving =
  /** A view has arrived: the surfaces draw it, whatever it says. */
  | { kind: 'known' }
  /** Asked, nothing wrong known, and not long enough to say so. */
  | { kind: 'connecting' }
  /** The last try failed, with what it reported. */
  | { kind: 'not-connected'; why: string }
  /** Asked `FIRST_VIEW_WAIT_MS` ago or more and nothing has come: no view, and no failure to
   *  report (or none since the station last took the request). */
  | { kind: 'no-answer' };

export interface ArrivingFacts {
  /** The station's view; only whether there is one is read. */
  view: unknown;
  /** The station has taken the request for its view (the link is `live`) and the view is due. */
  live: boolean;
  /** Why the last try to follow the station failed; null when none has since the last view. */
  failed: string | null;
  /** When the wait began, by this machine's clock: when the window first asked, or when the
   *  station last took the request. Null before the app has asked at all. */
  askedAt: number | null;
  /** This machine's clock now. */
  now: number;
}

export function arriving(f: ArrivingFacts): Arriving {
  if (f.view) return { kind: 'known' };
  const long = f.askedAt !== null && f.now - f.askedAt >= FIRST_VIEW_WAIT_MS;
  // The station took the request and has sent nothing for the whole wait: that is the news
  // now, whatever an earlier try reported.
  if (f.live && long) return { kind: 'no-answer' };
  // What was reported is said at once, and is checked before the clock, so a failure is never
  // dressed as a wait. It stays said while the app tries again (the link reads `connecting`
  // for a moment each second) and for the moment between the station taking the request and
  // its view: the place of the desk does not change its mind every second.
  if (f.failed !== null) return { kind: 'not-connected', why: f.failed };
  return long ? { kind: 'no-answer' } : { kind: 'connecting' };
}

/** How the link to the station stands, for the frame's mark: connected, or one of the three
 *  things the place of the desk says. */
export type LinkStanding = { kind: 'connected' } | Exclude<Arriving, { kind: 'known' }>;

export interface LinkFacts extends ArrivingFacts {
  /** The station has sent a view since it last took the request for one: what is drawn is its
   *  word on this connection, not what was left from the one before. */
  heard: boolean;
}

/**
 * The frame's mark and the place of the desk read one rule (1.4). Until 1.3.4 the frame said
 * Connected as soon as the station took the request, so a station that took it and then sent
 * nothing (a proxy that holds the answer back, say) had the green tick in the frame over a
 * panel that read NOT CONNECTED; and while the app tried again after a failure the frame said
 * "connecting" each second over a panel that said NOT CONNECTED throughout.
 *
 * Connected is said only when the station has answered on this connection: the request is
 * taken and a view has come since. Anything else is what `arriving` says of a window with no
 * view, whether or not an older view is still drawn: connecting for a bounded wait, a failure
 * at once and for as long as the app tries again, silence after `FIRST_VIEW_WAIT_MS`.
 */
export function linkStanding(f: LinkFacts): LinkStanding {
  if (f.live && f.heard && f.view) return { kind: 'connected' };
  return arriving({ ...f, view: null }) as LinkStanding;
}

/** What the frame's mark says of the link. */
export interface LinkMark {
  /** `data-link` on the mark: `live` only while the frame says Connected. */
  link: 'live' | 'connecting' | 'lost';
  /** After "Control plane"; '' while connected, when the frame says the one word Connected. */
  word: '' | 'connecting' | 'not connected';
  /** The glyph: the tick, STANDBY's quiet ring while nothing is wrong, the warning otherwise. */
  glyph: 'g-good' | 'g-standby' | 'g-degraded';
  /** The tooltip: the reason, in the words the place of the desk gives it. */
  title: string;
}

/**
 * The frame's words for a standing: the same word as the chip in the place of the desk
 * (CONNECTING, NOT CONNECTED), so the two cannot disagree. `ended` as in `arrivingWords`.
 */
export function linkMark(s: LinkStanding, ended = false): LinkMark {
  if (s.kind === 'connected') return { link: 'live', word: '', glyph: 'g-good', title: 'Control plane connected' };
  const w = arrivingWords(s, 'the station', ended);
  if (s.kind === 'connecting') return { link: 'connecting', word: 'connecting', glyph: 'g-standby', title: w.title };
  const again = ended ? 'Sign in again to carry on.' : s.kind === 'no-answer' ? 'The app keeps waiting.' : 'The app tries again every second.';
  return { link: 'lost', word: 'not connected', glyph: 'g-degraded', title: `${s.kind === 'no-answer' ? `No answer from the station yet. ${w.problem}` : w.problem} ${again}` };
}

/** What the place of the surfaces says. */
export interface ArrivingWords {
  /** The state word, on STANDBY's lamp, dashed: nothing is known, so no state's colour. */
  chip: Chip;
  title: string;
  /** What is known to be wrong, in the words it was reported in; '' when nothing is. */
  problem: string;
  /** What happens next, and what the empty screen means. */
  rest: string;
}

/** While the window leaves a station (a switch, a sign-out, a removal; lib/stations.svelte.ts):
 *  its links are closed and its stores emptied a moment before the page loads again, so there
 *  is no view, and "Connecting to" the station being left would be untrue. */
export const LEAVING = {
  title: (name: string) => `Leaving ${name}`,
  rest: 'One moment…',
} as const;

/** A reason as a sentence of its own: the station's refusals are sentences already, a network
 *  error is not. */
function sentence(why: string): string {
  const w = why.trim();
  if (!w) return 'The try gave no reason.';
  return /[.!?…]$/.test(w) ? w : `${w}.`;
}

/** What nothing here says, and when the desk comes. The same in every case, because it is the
 *  point: an empty place is not a quiet station. */
const NOTHING_YET = 'Nothing here says what is on air until the station has answered.';

/**
 * The words for a window that has no view yet. `name` is the station as the frame calls it, or
 * "the station"; `ended` is whether the sign-in has ended, when the app has stopped trying and
 * the sign-in dialog is the way on.
 */
export function arrivingWords(a: Exclude<Arriving, { kind: 'known' }>, name: string, ended = false): ArrivingWords {
  const trying = ended ? 'Sign in again to carry on.' : 'The app tries again every second, and the desk is drawn as soon as the station answers.';
  switch (a.kind) {
    case 'connecting':
      return {
        chip: CHIP.connecting,
        title: `Connecting to ${name}`,
        problem: '',
        rest: `The desk is drawn as soon as the station answers. ${NOTHING_YET}`,
      };
    case 'not-connected':
      return {
        chip: CHIP.notConnected,
        title: `Not connected to ${name}`,
        problem: `The last try failed: ${sentence(a.why)}`,
        rest: `${trying} ${NOTHING_YET}`,
      };
    case 'no-answer':
      return {
        chip: CHIP.notConnected,
        title: `No answer from ${name} yet`,
        // No running count: the words are a status a screen reader hears, once.
        problem: `It was asked more than ${FIRST_VIEW_WAIT_MS / 1000} seconds ago and has sent nothing.`,
        rest: `The app keeps waiting, and the desk is drawn as soon as the station answers. ${NOTHING_YET}`,
      };
  }
}
