// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// A network that goes silent (1.4; the Windows run of 1.3.4, finding 1). With the machine's link
// cut and no reset reaching the app, the event stream stayed open and the frame read Connected
// over a stale desk for minutes: the follow loop waited on a read that could never end. Held
// here, in the browser's path and the packaged app's alike: a stream that says nothing for
// longer than the station ever leaves one quiet is closed, said to be lost for silence, and
// tried again; the station's keep-alives alone keep a quiet stream open; and the limit is the
// station's own, read from its code.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { LinkState } from './lib/api.ts';

const calls: { cmd: string; args: unknown; opts?: { headers: Record<string, string> } }[] = [];
let channels: FakeChannel[] = [];
let answer: (cmd: string, args: unknown) => unknown = () => null;

class FakeChannel {
  id = channels.length + 1;
  onmessage: (m: unknown) => void = () => {};
  constructor() {
    channels.push(this);
  }
}

vi.mock('@tauri-apps/api/core', () => ({
  Channel: FakeChannel,
  invoke: async (cmd: string, args: unknown, opts?: { headers: Record<string, string> }) => {
    calls.push({ cmd, args, opts });
    return answer(cmd, args);
  },
}));

// The station's code is read from the repository; the studio's type check has no Node types.
const fsModule = 'node:fs';
const { readFileSync } = (await import(/* @vite-ignore */ fsModule)) as { readFileSync(path: URL, encoding: 'utf8'): string };

const enc = new TextEncoder();
const VIEW = { station: 'Kettle FM', now_ms: 1 };
const event = (v: unknown) => enc.encode(`event: state\ndata: ${JSON.stringify(v)}\n\n`);
/** The station's keep-alive: a comment, no event. */
const KEEP = enc.encode(':\n\n');

beforeEach(() => {
  calls.length = 0;
  channels = [];
  vi.resetModules();
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** What a follow loop said, in order. */
function heard() {
  const links: [LinkState, string?][] = [];
  const views: unknown[] = [];
  return { links, views, onLink: (s: LinkState, why?: string) => void links.push(why === undefined ? [s] : [s, why]), onView: (v: unknown) => void views.push(v) };
}

describe('the limit is the station’s own', () => {
  it('the station sends a keep-alive every 10 seconds on both streams, and the app allows two to be missed', async () => {
    const api = await import('./lib/api.ts');
    const root = new URL('../../../crates/control/src/', import.meta.url);
    for (const file of ['app.rs', 'rehearsal.rs']) {
      const src = readFileSync(new URL(file, root), 'utf8');
      const secs = [...src.matchAll(/KeepAlive::new\(\)\s*\.interval\(Duration::from_secs\((\d+)\)\)/g)].map((m) => Number(m[1]) * 1000);
      expect(secs.length, file).toBeGreaterThan(0);
      for (const ms of secs) expect(ms, file).toBe(api.KEEP_ALIVE_MS);
    }
    expect(api.SILENCE_MS).toBeGreaterThan(2 * api.KEEP_ALIVE_MS);
    // Noticed within half a minute, not minutes.
    expect(api.SILENCE_MS).toBeLessThanOrEqual(30_000);
    expect(api.SILENT_WHY).toBe('The station has sent nothing for 25 seconds.');
  });
});

describe('a stream that goes silent, in a browser', () => {
  /** A stand-in for the browser's fetch: each ask for the stream is kept with a way to send on
   *  it. The body does not end when the request is stopped: the worst a network does. */
  function station() {
    const asks: { signal: AbortSignal | null; send: (b: Uint8Array) => void; cancelled: boolean }[] = [];
    let hold = false;
    vi.stubGlobal('fetch', (_url: string, init?: RequestInit) => {
      const ask = { signal: init?.signal ?? null, send: (_b: Uint8Array) => {}, cancelled: false };
      asks.push(ask);
      if (hold) return new Promise<Response>(() => {});
      const body = new ReadableStream<Uint8Array>({
        start(c) {
          ask.send = (b) => c.enqueue(b);
        },
        cancel() {
          ask.cancelled = true;
        },
      });
      return Promise.resolve(new Response(body, { status: 200, headers: { 'content-type': 'text/event-stream' } }));
    });
    return { asks, holdTheAnswer: (on: boolean) => (hold = on) };
  }

  it('is closed after the limit, said to be lost for silence, and asked for again', async () => {
    const api = await import('./lib/api.ts');
    const st = station();
    const h = heard();
    const stop = api.follow(h.onView, h.onLink);
    await vi.advanceTimersByTimeAsync(0);
    st.asks[0].send(event(VIEW));
    await vi.advanceTimersByTimeAsync(0);
    expect(h.links).toEqual([['connecting'], ['live']]);
    expect(h.views).toEqual([VIEW]);

    // Nothing more comes, and nothing ends the stream: the network has gone silent.
    await vi.advanceTimersByTimeAsync(api.SILENCE_MS - 1);
    expect(h.links.at(-1)).toEqual(['live']);
    await vi.advanceTimersByTimeAsync(1);
    expect(h.links.at(-1)).toEqual(['lost', api.SILENT_WHY]);
    // The stream given up on is closed, not left open behind the next one.
    expect(st.asks[0].signal?.aborted).toBe(true);
    expect(st.asks[0].cancelled).toBe(true);
    // And it is tried again a second later, as after any other loss.
    await vi.advanceTimersByTimeAsync(1000);
    expect(st.asks).toHaveLength(2);
    expect(h.links.at(-1)).toEqual(['live']);
    stop();
  });

  it('stays open on the station’s keep-alives alone, for as long as they come', async () => {
    const api = await import('./lib/api.ts');
    const st = station();
    const h = heard();
    const stop = api.follow(h.onView, h.onLink);
    await vi.advanceTimersByTimeAsync(0);
    st.asks[0].send(event(VIEW));
    // Ten minutes of a quiet station: a comment every 10 seconds and no view.
    for (let i = 0; i < 60; i++) {
      await vi.advanceTimersByTimeAsync(api.KEEP_ALIVE_MS);
      st.asks[0].send(KEEP);
    }
    await vi.advanceTimersByTimeAsync(0);
    expect(h.links).toEqual([['connecting'], ['live']]);
    expect(h.views).toEqual([VIEW]);
    expect(st.asks).toHaveLength(1);
    // One keep-alive lost on the way is not silence yet; two are.
    await vi.advanceTimersByTimeAsync(2 * api.KEEP_ALIVE_MS);
    expect(h.links.at(-1)).toEqual(['live']);
    await vi.advanceTimersByTimeAsync(api.SILENCE_MS - 2 * api.KEEP_ALIVE_MS);
    expect(h.links.at(-1)).toEqual(['lost', api.SILENT_WHY]);
    stop();
  });

  it('gives up on an answer that never begins, and asks again', async () => {
    const api = await import('./lib/api.ts');
    const st = station();
    st.holdTheAnswer(true);
    const h = heard();
    const stop = api.follow(h.onView, h.onLink);
    await vi.advanceTimersByTimeAsync(api.SILENCE_MS - 1);
    expect(h.links).toEqual([['connecting']]);
    await vi.advanceTimersByTimeAsync(1);
    expect(h.links).toEqual([['connecting'], ['lost', api.SILENT_WHY]]);
    expect(st.asks[0].signal?.aborted).toBe(true);
    st.holdTheAnswer(false);
    await vi.advanceTimersByTimeAsync(1000);
    expect(st.asks).toHaveLength(2);
    expect(h.links.at(-1)).toEqual(['live']);
    stop();
  });

  it('does not wait for ever on a refusal whose body never comes', async () => {
    const api = await import('./lib/api.ts');
    const signals: (AbortSignal | null)[] = [];
    // A proxy answers 502 and then holds the body: the first line arrives, the reason never does.
    vi.stubGlobal('fetch', (_url: string, init?: RequestInit) => {
      signals.push(init?.signal ?? null);
      return Promise.resolve(new Response(new ReadableStream<Uint8Array>({ start() {} }), { status: 502, statusText: 'Bad Gateway' }));
    });
    const h = heard();
    const stop = api.follow(h.onView, h.onLink);
    await vi.advanceTimersByTimeAsync(api.SILENCE_MS - 1);
    expect(h.links).toEqual([['connecting']]);
    await vi.advanceTimersByTimeAsync(1);
    expect(h.links).toEqual([['connecting'], ['lost', api.SILENT_WHY]]);
    expect(signals[0]?.aborted).toBe(true);
    await vi.advanceTimersByTimeAsync(1000);
    expect(signals).toHaveLength(2);
    stop();
  });

  it('says nothing more once it is stopped', async () => {
    const api = await import('./lib/api.ts');
    const st = station();
    const h = heard();
    const stop = api.follow(h.onView, h.onLink);
    await vi.advanceTimersByTimeAsync(0);
    stop();
    await vi.advanceTimersByTimeAsync(10 * api.SILENCE_MS);
    expect(h.links).toEqual([['connecting'], ['live']]);
    expect(st.asks).toHaveLength(1);
  });
});

describe('a stream that goes silent, in the packaged app', () => {
  const STATION = { id: 'st-1', url: 'https://radio.example.org', kept: 'keychain' };
  const fetches = () => calls.filter((c) => c.cmd === 'station_fetch');
  const stops = () => calls.filter((c) => c.cmd === 'station_stop').map((c) => (c.args as { id: number }).id);

  beforeEach(() => {
    vi.stubGlobal('location', { protocol: 'tauri:', hostname: 'localhost', search: '' });
    vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {}, removeItem: () => {} });
  });

  it('asks the Rust side to stop reading it, says it is lost for silence, and asks again', async () => {
    let id = 40;
    answer = (cmd) => (cmd === 'station_info' ? STATION : cmd === 'station_fetch' ? { id: ++id, status: 200, status_text: 'OK', content_type: 'text/event-stream' } : null);
    const api = await import('./lib/api.ts');
    await api.loadStation();
    const h = heard();
    const stop = api.follow(h.onView, h.onLink);
    await vi.advanceTimersByTimeAsync(0);
    expect(fetches()).toHaveLength(1);
    // The body comes over the channel as it arrives: a view, then keep-alives, then nothing.
    channels[0].onmessage(event(VIEW).buffer);
    await vi.advanceTimersByTimeAsync(api.KEEP_ALIVE_MS);
    channels[0].onmessage(KEEP.buffer);
    await vi.advanceTimersByTimeAsync(api.KEEP_ALIVE_MS);
    channels[0].onmessage(Array.from(KEEP));
    await vi.advanceTimersByTimeAsync(api.SILENCE_MS - 1);
    expect(h.links).toEqual([['connecting'], ['live']]);
    expect(h.views).toEqual([VIEW]);
    expect(stops()).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(h.links.at(-1)).toEqual(['lost', api.SILENT_WHY]);
    expect(stops()).toEqual([41]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(fetches()).toHaveLength(2);
    expect(h.links.at(-1)).toEqual(['live']);
    stop();
    await vi.advanceTimersByTimeAsync(0);
    expect(stops()).toEqual([41, 42]);
  });

  it('gives up on an answer that never begins, and stops it should it begin after all', async () => {
    let late!: (head: unknown) => void;
    let n = 0;
    answer = (cmd) => {
      if (cmd === 'station_info') return STATION;
      if (cmd !== 'station_fetch') return null;
      n += 1;
      // The first ask hangs (a network that passes nothing); the next is answered.
      return n === 1 ? new Promise((r) => (late = r)) : { id: 70 + n, status: 200, status_text: 'OK', content_type: 'text/event-stream' };
    };
    const api = await import('./lib/api.ts');
    await api.loadStation();
    const h = heard();
    const stop = api.follow(h.onView, h.onLink);
    await vi.advanceTimersByTimeAsync(api.SILENCE_MS - 1);
    expect(h.links).toEqual([['connecting']]);
    await vi.advanceTimersByTimeAsync(1);
    expect(h.links).toEqual([['connecting'], ['lost', api.SILENT_WHY]]);
    // No id to stop yet: the Rust side has not answered.
    expect(stops()).toEqual([]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(fetches()).toHaveLength(2);
    expect(h.links.at(-1)).toEqual(['live']);
    // The first answer arrives after all: nobody reads it, so it is stopped at once.
    late({ id: 71, status: 200, status_text: 'OK', content_type: 'text/event-stream' });
    await vi.advanceTimersByTimeAsync(0);
    expect(stops()).toEqual([71]);
    // What it then sends reaches nobody.
    channels[0].onmessage(event({ ...VIEW, now_ms: 2 }).buffer);
    await vi.advanceTimersByTimeAsync(0);
    expect(h.views).toEqual([]);
    stop();
  });
});
