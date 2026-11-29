// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// Before the station's first view (1.3.4). Until 1.3.3 a start drew the desk from defaults for a
// second or two, and the defaults read as faults: FAULT on the lamp, "No desk", PLAYOUT DOWN,
// "this station's control plane is too old to count listeners" (the Windows run of 1.3.3,
// finding 2). Held here: nothing of the station is drawn until it has said it; a failure the app
// is told of is said at once and stays said while it retries; silence is said after a bounded
// wait; nothing is ever said to be well or on air; and whatever the first view reports is drawn
// as soon as it arrives.
import { render } from 'svelte/server';
import { beforeEach, describe, expect, it } from 'vitest';
import { CHIP } from '../../../packages/ui/states.ts';
import { PANELS } from '../../../packages/ui/panels.ts';
import App from './App.svelte';
import DeskB from './desk/DeskB.svelte';
import type { View } from './lib/api.ts';
import { audienceWords } from './lib/audience.ts';
import { chat } from './lib/chat.svelte.ts';
import { FIRST_VIEW_WAIT_MS, arriving, arrivingWords, drawnFromView } from './lib/firstView.ts';
import { stations } from './lib/stations.svelte.ts';
import { NO_SHOW, STEP_UNKNOWN } from './lib/steps.ts';
import { studio, takeLink, takeView } from './lib/studio.svelte.ts';

const NOW = Date.UTC(2026, 10, 28, 10, 41, 25);

/** The least of a view the surfaces read: a station with nobody in the room. */
function view(desk: Partial<View['desk']> = {}): View {
  return {
    station: 'Kettle FM',
    now_ms: NOW,
    show: { title: 'The Morning Kettle', rundown: [] },
    desk: { reachable: true, error: null, playout: { connected: true, for_ms: 14_000 }, ...desk },
    seats: { presenter: null, screener: null, presenter_name: '', screener_name: '' },
    sources: [],
    callers: [],
    desk_taking_callers: true,
    chat: { slow: false, hold_new: false, links_trusted: true, accounts_only: false, min_age_24h: false, influx: false, influx_since_ms: null, held: 0, open_reports: 0 },
    notices: [],
    carts: { version: 0, desk: true, desk_error: null, sounding: [], ducked: false, mic_open: false, missing: [], importing: null },
    listener_delay: { ms: 15_000, measured: false },
    step: NO_SHOW,
    audience: { listeners: 12, edges: false },
  } as View;
}

/** One panel's markup, from its name to the next panel's. */
function part(body: string, name: string): string {
  const at = body.indexOf(`data-panel="${name}"`);
  expect(at, name).toBeGreaterThan(-1);
  const next = body.indexOf('data-panel="', at + 1);
  return body.slice(at, next < 0 ? undefined : next);
}
const text = (html: string) => html.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ').trim();

/** What a window drew from no view until 1.3.3, and anything else that would say how the
 *  station is: none of it may be drawn before the station has said so. */
const CLAIMS = [
  'data-panel="desk.lamp"',
  'data-panel="desk.stage"',
  'data-panel="desk.playout"',
  'data-panel="desk.audience"',
  'data-panel="screener.',
  'data-panel="carts.',
  'No desk',
  'Playout down',
  'the desk is not answering',
  'too old to count',
  'listeners hear nothing',
  'Room alive',
  '#g-fault',
  '#g-playout',
  'hollow-critical',
  'hollow-serious',
  'fill-onair',
  'lamp-on-air',
  'All good',
  'Hearing the desk',
  'Nothing scheduled',
  'No show on air',
];

beforeEach(() => {
  Object.assign(studio, { view: null, link: 'connecting', linkWhy: '', linkFailed: null, askedAt: null, now: NOW, skew: 0, tab: 'desk', deskStudio: 'live', settings: false, showAll: false, stepMenu: false, note: null });
  chat.link = 'off';
  chat.why = '';
  stations.busy = false;
});

describe('where a window stands before the first view', () => {
  const facts = { view: null, live: false, failed: null, askedAt: NOW, now: NOW };

  it('is connecting while nothing is known to be wrong, for a bounded wait', () => {
    expect(arriving(facts)).toEqual({ kind: 'connecting' });
    // Not asked at all yet (the page has only just loaded).
    expect(arriving({ ...facts, askedAt: null })).toEqual({ kind: 'connecting' });
    expect(arriving({ ...facts, now: NOW + FIRST_VIEW_WAIT_MS - 1 })).toEqual({ kind: 'connecting' });
    // Silence is said to be silence once the wait is over, and no sooner.
    expect(arriving({ ...facts, now: NOW + FIRST_VIEW_WAIT_MS })).toEqual({ kind: 'no-answer' });
    // A start through a VPN took one to two seconds: the wait is longer than that, and short
    // enough that a station that is away is said to be so promptly.
    expect(FIRST_VIEW_WAIT_MS).toBeGreaterThanOrEqual(3000);
    expect(FIRST_VIEW_WAIT_MS).toBeLessThanOrEqual(10_000);
  });

  it('says a failure at once, in the words it was reported in, without waiting', () => {
    expect(arriving({ ...facts, failed: '502 Bad Gateway' })).toEqual({ kind: 'not-connected', why: '502 Bad Gateway' });
    // Even one with no words of its own.
    expect(arriving({ ...facts, failed: '' })).toEqual({ kind: 'not-connected', why: '' });
  });

  it('keeps a failure said while the app tries again, so the panel does not change its mind every second', () => {
    // The loop: lost, a second's pause, connecting, lost again. And at last the station takes
    // the request (live) a moment before its view.
    const failed = '502 Bad Gateway';
    expect(arriving({ ...facts, failed, now: NOW + 1000 }).kind).toBe('not-connected');
    expect(arriving({ ...facts, failed, now: NOW + 60_000 }).kind).toBe('not-connected');
    expect(arriving({ ...facts, failed, live: true, askedAt: NOW + 61_000, now: NOW + 61_050 }).kind).toBe('not-connected');
  });

  it('says so when the station takes the request and then sends nothing', () => {
    expect(arriving({ ...facts, live: true, now: NOW + FIRST_VIEW_WAIT_MS - 1 })).toEqual({ kind: 'connecting' });
    expect(arriving({ ...facts, live: true, now: NOW + FIRST_VIEW_WAIT_MS })).toEqual({ kind: 'no-answer' });
    // After an earlier failure too: the silence is the news by then, not the old failure.
    expect(arriving({ ...facts, live: true, failed: '502 Bad Gateway', now: NOW + FIRST_VIEW_WAIT_MS })).toEqual({ kind: 'no-answer' });
  });

  it('is out of the way the moment a view has arrived, whatever else is so', () => {
    expect(arriving({ ...facts, view: view() })).toEqual({ kind: 'known' });
    expect(arriving({ ...facts, view: view(), failed: 'the control plane closed the stream', now: NOW + 60_000 })).toEqual({ kind: 'known' });
  });
});

describe('what the store keeps of the link', () => {
  it('times the wait from the first ask, and again from when the station takes the request', () => {
    takeLink('connecting', undefined, NOW);
    expect(studio.askedAt).toBe(NOW);
    // The loop says connecting again each second: the wait is not started over by that.
    takeLink('connecting', undefined, NOW + 2000);
    expect(studio.askedAt).toBe(NOW);
    takeLink('live', undefined, NOW + 2500);
    expect(studio.askedAt).toBe(NOW + 2500);
    expect(studio.link).toBe('live');
  });

  it('keeps why a try failed until a view arrives, through every retry', () => {
    takeLink('connecting', undefined, NOW);
    expect(studio.linkFailed).toBeNull();
    takeLink('lost', '502 Bad Gateway', NOW + 300);
    expect([studio.link, studio.linkWhy, studio.linkFailed]).toEqual(['lost', '502 Bad Gateway', '502 Bad Gateway']);
    // A second later the loop tries again: the frame's word is connecting, the failure is kept.
    takeLink('connecting', undefined, NOW + 1300);
    expect([studio.link, studio.linkWhy, studio.linkFailed]).toEqual(['connecting', '', '502 Bad Gateway']);
    takeLink('live', undefined, NOW + 1400);
    expect(studio.linkFailed).toBe('502 Bad Gateway');
    takeView(view());
    expect(studio.linkFailed).toBeNull();
    expect(studio.view?.station).toBe('Kettle FM');
  });

  it('starts with nothing asked and nothing failed, as a change of station leaves it', () => {
    expect(studio.askedAt).toBeNull();
    expect(studio.linkFailed).toBeNull();
  });
});

describe('the words', () => {
  it('says connecting calmly, and what the empty place means', () => {
    const w = arrivingWords({ kind: 'connecting' }, 'Kettle FM');
    expect(w.chip).toBe(CHIP.connecting);
    expect(w.title).toBe('Connecting to Kettle FM');
    expect(w.problem).toBe('');
    expect(w.rest).toBe('The desk is drawn as soon as the station answers. Nothing here says what is on air until the station has answered.');
  });

  it('says what a failed try reported, as a sentence, and that the app goes on trying', () => {
    const w = arrivingWords({ kind: 'not-connected', why: '502 Bad Gateway' }, 'Kettle FM');
    expect(w.chip).toBe(CHIP.notConnected);
    expect(w.title).toBe('Not connected to Kettle FM');
    expect(w.problem).toBe('The last try failed: 502 Bad Gateway.');
    expect(w.rest).toContain('The app tries again every second');
    expect(w.rest).toContain('Nothing here says what is on air until the station has answered.');
    // The station's own refusals are sentences already.
    expect(arrivingWords({ kind: 'not-connected', why: 'Sign in first.' }, 'Kettle FM').problem).toBe('The last try failed: Sign in first.');
    expect(arrivingWords({ kind: 'not-connected', why: '' }, 'Kettle FM').problem).toBe('The last try failed: The try gave no reason.');
    // An ended sign-in stops the loop (lib/api.ts): the panel does not say it is trying.
    const ended = arrivingWords({ kind: 'not-connected', why: 'Sign in first.' }, 'Kettle FM', true);
    expect(ended.rest).toContain('Sign in again to carry on.');
    expect(ended.rest).not.toContain('tries again');
  });

  it('says silence is silence, without a running count', () => {
    const w = arrivingWords({ kind: 'no-answer' }, 'the station');
    expect(w.chip).toBe(CHIP.notConnected);
    expect(w.title).toBe('No answer from the station yet');
    expect(w.problem).toBe(`It was asked more than ${FIRST_VIEW_WAIT_MS / 1000} seconds ago and has sent nothing.`);
  });

  it('never borrows a state it does not know: no fault, no colour, nothing well or on air', () => {
    for (const a of [{ kind: 'connecting' }, { kind: 'not-connected', why: 'x' }, { kind: 'no-answer' }] as const) {
      const w = arrivingWords(a, 'Kettle FM');
      // STANDBY's lamp, dashed: the shape NOT CONNECTED borrows, and no state's colour.
      expect(w.chip.cls).toBe('hollow hollow-standby dashed');
      expect(w.chip.glyph).toBe('g-standby');
      // Nothing about the station's state: only that it has not said.
      expect(`${w.title} ${w.problem}`).not.toMatch(/fault|playout|all good|on air|standby|listeners/i);
      expect(w.rest).toMatch(/Nothing here says what is on air until the station has answered\.$/);
      expect(w.rest.replace('Nothing here says what is on air until the station has answered.', '')).not.toMatch(/fault|playout|all good|on air|standby|listeners/i);
    }
    expect(CHIP.connecting.word).toBe('Connecting');
    expect(PANELS['studio.connecting']).toBeTruthy();
  });
});

describe('which surfaces wait for the first view', () => {
  it('is the live desk, the screener and the cart wall, and no other', () => {
    expect(drawnFromView('desk', 'live')).toBe(true);
    expect(drawnFromView('screener', 'live')).toBe(true);
    expect(drawnFromView('chat', 'live')).toBe(true);
    expect(drawnFromView('carts', 'live')).toBe(true);
    // The rehearsal desk follows its own view and says "Reading the rehearsal studio…"; the
    // Schedule and the Keys read what they show themselves.
    expect(drawnFromView('desk', 'rehearsal')).toBe(false);
    expect(drawnFromView('schedule', 'live')).toBe(false);
    expect(drawnFromView('keys', 'live')).toBe(false);
  });
});

describe('the window before the first view', () => {
  it('draws the Connecting panel in place of the desk, the screener and the carts, and no claim about the station', () => {
    for (const tab of ['desk', 'screener', 'carts'] as const) {
      studio.tab = tab;
      const body = render(App).body;
      const panel = part(body, 'studio.connecting');
      expect(panel, tab).toContain('data-standing="connecting"');
      expect(text(panel), tab).toContain('Connecting Connecting to the station The desk is drawn as soon as the station answers.');
      for (const claim of CLAIMS) expect(body, `${tab}: ${claim}`).not.toContain(claim);
    }
  });

  it('claims no step in the frame, and says the link is connecting', () => {
    const body = render(App).body;
    const step = part(body, 'studio.step');
    expect(step).toContain(`>${STEP_UNKNOWN.word}</span>`);
    expect(step).toContain(`aria-label="${STEP_UNKNOWN.label}"`);
    expect(step).toMatch(/<button[^>]*\bdisabled\b/);
    expect(step).not.toContain('Full');
    expect(step).not.toMatch(/<rect[^>]*class="[^"]*\bon\b/); // no pip is filled
    expect(body).toMatch(/Control plane <b[^>]*>connecting<\/b>/);
    // A first try with nothing gone wrong is no warning: the frame's glyph is the quiet one.
    const link = body.match(/<span class="link[^"]*"[\s\S]*?<\/span>/)![0];
    expect(link).toContain('#g-standby');
    expect(link).not.toContain('#g-degraded');
  });

  it('says a failure at once, with the reason, and still draws nothing of the station', () => {
    takeLink('connecting', undefined, NOW);
    takeLink('lost', '502 Bad Gateway', NOW + 200);
    studio.now = NOW + 200;
    let body = render(App).body;
    let panel = part(body, 'studio.connecting');
    expect(panel).toContain('data-standing="not-connected"');
    expect(text(panel)).toContain('Not connected Not connected to the station The last try failed: 502 Bad Gateway.');
    for (const claim of CLAIMS) expect(body, claim).not.toContain(claim);
    // The loop tries again: the panel says the same.
    takeLink('connecting', undefined, NOW + 1200);
    studio.now = NOW + 1200;
    body = render(App).body;
    panel = part(body, 'studio.connecting');
    expect(panel).toContain('data-standing="not-connected"');
    expect(text(panel)).toContain('The last try failed: 502 Bad Gateway.');
    // And the frame keeps its warning while it says connecting again.
    const link = body.match(/<span class="link[^"]*"[\s\S]*?<\/span>/)![0];
    expect(link).toMatch(/Control plane <b[^>]*>connecting<\/b>/);
    expect(link).toContain('#g-degraded');
  });

  it('says there is no answer once the wait is over', () => {
    takeLink('connecting', undefined, NOW);
    studio.now = NOW + FIRST_VIEW_WAIT_MS - 100;
    expect(part(render(App).body, 'studio.connecting')).toContain('data-standing="connecting"');
    studio.now = NOW + FIRST_VIEW_WAIT_MS;
    const panel = part(render(App).body, 'studio.connecting');
    expect(panel).toContain('data-standing="no-answer"');
    expect(text(panel)).toContain('No answer from the station yet');
  });

  it('draws the desk the moment a view arrives, and a fault the station reports is shown at once', () => {
    takeLink('connecting', undefined, NOW);
    takeLink('live', undefined, NOW + 900);
    takeView(view());
    studio.skew = 0; // `takeView` reads the real clock for it
    let body = render(App).body;
    expect(body).not.toContain('data-panel="studio.connecting"');
    expect(part(body, 'desk.lamp')).toContain('data-state="standby"');
    expect(part(body, 'studio.step')).not.toMatch(/<button[^>]*\bdisabled\b/);
    // The first view may itself say the desk is down: that is the station's word, and it is
    // drawn as it always was.
    takeView(view({ reachable: false, error: 'connection refused' }));
    body = render(App).body;
    expect(body).not.toContain('data-panel="studio.connecting"');
    expect(part(body, 'desk.lamp')).toContain('data-state="fault"');
    expect(body).toContain('connection refused');
  });

  it('keeps a view that has arrived when the link is lost: the frame says so, the desk stays', () => {
    takeView(view());
    takeLink('lost', 'the control plane closed the stream', NOW + 5000);
    studio.now = NOW + 60_000;
    const body = render(App).body;
    expect(body).not.toContain('data-panel="studio.connecting"');
    expect(body).toContain('data-panel="desk.lamp"');
    expect(body).toMatch(/Control plane <b[^>]*>not connected<\/b>/);
  });

  it('says it is leaving, not connecting, while the window leaves a station', () => {
    // A switch empties the stores a moment before the page loads again (ADR-0285): until 1.3.3
    // that moment drew the faults too.
    stations.busy = true;
    const body = render(App).body;
    const panel = part(body, 'studio.connecting');
    expect(panel).toContain('data-standing="leaving"');
    expect(text(panel)).toContain('Leaving the station One moment…');
    expect(text(panel)).not.toContain('Connecting');
    for (const claim of CLAIMS) expect(body, claim).not.toContain(claim);
  });

  it('leaves Settings alone', () => {
    studio.settings = true;
    expect(render(App).body).not.toContain('data-panel="studio.connecting"');
  });
});

describe('the Listeners panel', () => {
  it('says it is waiting with no view, and keeps "too old" for a station that sends no count', () => {
    expect(audienceWords(null)).toEqual({ count: null, detail: 'Waiting for the station’s first answer.', edges: '' });
    expect(audienceWords(undefined).detail).not.toContain('too old');
    const old = { ...view(), audience: undefined } as View;
    expect(audienceWords(old).detail).toContain('too old to count');
    // Drawn on its own with no view (the app itself no longer does): still no "too old".
    studio.view = null;
    expect(render(DeskB).body).not.toContain('too old to count');
  });
});
