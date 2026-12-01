// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
//
// A network that goes silent, and a station that takes the request and says nothing, in the
// built studio app in a real browser (1.4; the Windows run of 1.3.4, finding 1, and the
// Connecting panel's green tick over NOT CONNECTED).
//
// The stand-in station is a process of its own (this file run with `serve`), so it can be
// stopped as a silent network stops a station: SIGSTOP. The kernel keeps its sockets open and
// acknowledges what it is sent, no byte comes back and nothing is reset: what the app saw when
// the Windows VM's link was cut. The stand-in sends as a quiet station does: its view once,
// then a keep-alive comment every 10 seconds (crates/control `studio_events`).
//
// Held:
//   1. a quiet station is Connected for as long as its keep-alives come (40 s watched);
//   2. the station stopped: the frame still says Connected at 12 s, says "Control plane not
//      connected" within 27 s, with the reason; the desk stays drawn; and the frame does not
//      change its word while the app tries again against the silence (30 s watched);
//   3. the station going on: Connected again;
//   4. a station that takes the request and sends nothing: the frame never says Connected; the
//      panel and the frame say CONNECTING / connecting, then NOT CONNECTED / not connected
//      together after 5 s, then the silence by name after 25 s; and the desk once it answers.
//
//   cd apps/studio && pnpm build
//   PLAYWRIGHT_CORE=/path/to/node_modules/playwright-core OUT=/some/dir node tests/screens/silent.mjs
//
// About two and a half minutes. Playwright is not a dependency of the repository (see
// tests/m2/drive.mjs). Screenshots go to OUT (target/shots-silent unless told). `just
// test-silent`. Not in `ci`.
import { createRequire } from 'node:module';
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { dirname, extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Station12 } from '../hosts/station-12.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const DIST = process.env.DIST ?? join(here, '..', '..', 'apps', 'studio', 'dist');
const OUT = process.env.OUT ?? join(here, '..', '..', 'target', 'shots-silent');
const PORT = Number(process.env.PORT ?? 28131);
/** As the station sends, and as the app allows (apps/studio/src/lib/api.ts). */
const KEEP_ALIVE_MS = 10_000;
const SILENCE_MS = 25_000;
const FIRST_VIEW_WAIT_MS = 5000;

if (process.argv[2] === 'serve') {
  // ---- the stand-in station, a process of its own ----
  const st = new Station12();
  st.join('eilidh', 'Eilidh Fraser-MacLeod', 'presenter');
  /** `mute`: take the request for the events and send nothing at all, as a proxy that holds
   *  the answer back does. */
  let mute = false;
  const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2', '.json': 'application/json' };
  const server = createServer((req, res) => {
    const url = new URL(req.url, 'http://x');
    const path = decodeURIComponent(url.pathname);
    if (path === '/__mute') {
      mute = url.searchParams.get('on') === '1';
      return void res.writeHead(204).end();
    }
    if (/^\/(api\/|health)/.test(path)) {
      if (path === '/api/v1/studio/events') {
        res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store' });
        res.flushHeaders();
        if (mute) return;
        res.write(`event: state\ndata: ${JSON.stringify({ ...st.studioView(), now_ms: Date.now() })}\n\n`);
        const keep = setInterval(() => res.write(':\n\n'), KEEP_ALIVE_MS);
        return void req.on('close', () => clearInterval(keep));
      }
      if (path.startsWith('/api/v1/carts') || path.startsWith('/api/v1/chat')) return void res.writeHead(503, { 'content-type': 'application/json' }).end('{"error":"not in the stand-in"}');
      const chunks = [];
      req.on('data', (c) => chunks.push(c));
      return void req.on('end', () => {
        let body;
        try {
          body = chunks.length ? JSON.parse(Buffer.concat(chunks).toString('utf8')) : undefined;
        } catch {
          body = undefined;
        }
        const [status, out] = st.handle(req.method, path + url.search, body);
        if (status === 204) return void res.writeHead(204).end();
        res.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(out));
      });
    }
    const file = join(DIST, path === '/' ? 'index.html' : path);
    if (!file.startsWith(DIST) || !existsSync(file)) return void res.writeHead(404).end();
    res.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' }).end(readFileSync(file));
  });
  server.listen(PORT, '127.0.0.1', () => console.log('listening'));
} else {
  // ---- the driver ----
  const require = createRequire(import.meta.url);
  const { chromium } = require(process.env.PLAYWRIGHT_CORE ?? 'playwright-core');
  mkdirSync(OUT, { recursive: true });
  if (!existsSync(join(DIST, 'index.html'))) throw new Error(`no build at ${DIST}: run \`pnpm build\` in apps/studio first`);

  const results = [];
  function check(name, ok, detail = '') {
    results.push({ name, ok: !!ok, detail });
    console.log(ok ? 'PASS' : 'FAIL', name, detail);
  }
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

  const station = spawn(process.execPath, [fileURLToPath(import.meta.url), 'serve'], { stdio: ['ignore', 'pipe', 'inherit'], env: process.env });
  await new Promise((resolve, reject) => {
    station.stdout.on('data', (d) => String(d).includes('listening') && resolve());
    station.on('exit', (code) => reject(new Error(`the stand-in station ended (${code})`)));
    setTimeout(() => reject(new Error('the stand-in station did not start')), 10_000);
  });
  const URL_ = `http://127.0.0.1:${PORT}/`;
  const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROMIUM });
  let failed = null;
  try {
    const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, timezoneId: 'Europe/London' });
    const page = await ctx.newPage();
    page.on('pageerror', (e) => check('no page errors', false, e.message));
    /** What the window says of the link: the frame's mark, the place of the desk, the desk. */
    const said = () =>
      page.evaluate(() => {
        const mark = document.querySelector('[data-panel="studio.frame"] .link');
        const panel = document.querySelector('[data-panel="studio.connecting"]');
        return {
          link: mark?.getAttribute('data-link') ?? null,
          frame: (mark?.textContent ?? '').replace(/\s+/g, ' ').trim(),
          title: mark?.getAttribute('title') ?? '',
          glyph: mark?.querySelector('use')?.getAttribute('href') ?? '',
          panel: panel?.getAttribute('data-standing') ?? null,
          chip: (panel?.querySelector('.state, .chip, [class*="hollow"]')?.textContent ?? '').replace(/\s+/g, ' ').trim() || null,
          words: (panel?.textContent ?? '').replace(/\s+/g, ' ').trim(),
          desk: !!document.querySelector('[data-panel="desk.lamp"]'),
        };
      });
    /** Watch for `ms`, four times a second: every distinct thing the frame said, with when. */
    async function watch(ms, until = null) {
      const seen = [];
      const from = Date.now();
      while (Date.now() - from < ms) {
        const s = await said();
        if (seen.at(-1)?.frame !== s.frame) seen.push({ at: Date.now() - from, ...s });
        if (until?.(s)) break;
        await sleep(250);
      }
      return seen;
    }
    const line = (seen) => seen.map((s) => `${(s.at / 1000).toFixed(1)} s ${s.frame}`).join(' · ');
    const shot = (name) => page.screenshot({ path: join(OUT, `${name}.png`) });

    // ---- 1. a quiet station ----
    await page.goto(URL_);
    await page.locator('[data-panel="studio.frame"] .link[data-link="live"]').waitFor({ timeout: 15_000 });
    await page.locator('[data-panel="desk.lamp"]').waitFor({ timeout: 15_000 });
    let seen = await watch(SILENCE_MS + 15_000);
    check('a quiet station stays Connected on its keep-alives alone (40 s, longer than the limit)', seen.length === 1 && seen[0].frame === 'Connected' && seen[0].glyph === '#g-good', line(seen));
    await shot('01-connected');

    // ---- 2. the network goes silent ----
    station.kill('SIGSTOP');
    seen = await watch(SILENCE_MS + 2000, (s) => s.link === 'lost');
    const lost = seen.find((s) => s.link === 'lost');
    // The limit runs from the last byte, which came up to one keep-alive before the stop.
    check('the frame still says Connected 12 s after the station stops: one keep-alive missed is not silence', !!lost && lost.at >= 12_000, line(seen));
    check('and says the link is not connected within 27 s', !!lost && lost.at <= SILENCE_MS + 2000 && lost.frame === 'Control plane not connected' && lost.glyph === '#g-degraded', line(seen));
    check('with the reason in its tooltip', lost?.title === 'The last try failed: The station has sent nothing for 25 seconds. The app tries again every second.', lost?.title);
    check('the desk stays drawn, and no Connecting panel takes its place', lost?.desk === true && lost?.panel === null);
    await shot('02-silent-not-connected');
    seen = await watch(30_000);
    check('while the app tries again against the silence the frame keeps its word (30 s)', seen.length === 1 && seen[0].frame === 'Control plane not connected', line(seen));

    // ---- 3. the network comes back ----
    station.kill('SIGCONT');
    seen = await watch(SILENCE_MS + 5000, (s) => s.link === 'live');
    check('the station going on, the frame says Connected again', seen.at(-1)?.frame === 'Connected', line(seen));

    // ---- 4. a station that takes the request and sends nothing ----
    await fetch(`${URL_}__mute?on=1`);
    await page.goto(URL_);
    await page.locator('[data-panel="studio.connecting"]').waitFor({ timeout: 15_000 });
    const t0 = Date.now();
    const steps = [];
    let everConnected = false;
    while (Date.now() - t0 < SILENCE_MS + 4000) {
      const s = await said();
      if (s.link === 'live' || /Connected$/.test(s.frame)) everConnected = true;
      const key = `${s.frame} | ${s.panel}`;
      if (steps.at(-1)?.key !== key) steps.push({ key, at: Date.now() - t0, ...s });
      if (s.panel === 'no-answer' && !steps.shot) {
        steps.shot = true;
        await shot('03-no-answer-both-not-connected');
      }
      await sleep(200);
    }
    const story = steps.map((s) => `${(s.at / 1000).toFixed(1)} s ${s.key}`).join(' · ');
    check('the frame never says Connected over a panel that has no answer', !everConnected, story);
    check('first both say connecting', steps[0]?.key === 'Control plane connecting | connecting' && steps[0].glyph === '#g-standby', story);
    const quiet = steps.find((s) => s.panel === 'no-answer');
    check('after 5 s of nothing both say not connected', !!quiet && quiet.frame === 'Control plane not connected' && quiet.glyph === '#g-degraded' && quiet.at >= FIRST_VIEW_WAIT_MS - 1500 && quiet.at <= FIRST_VIEW_WAIT_MS + 2500 && /^Not connected/i.test(quiet.words), `${story} · ${quiet?.words}`);
    const named = steps.find((s) => s.panel === 'not-connected');
    check('and after 25 s the silence is said by name, in both', !!named && named.frame === 'Control plane not connected' && named.words.includes('The last try failed: The station has sent nothing for 25 seconds.') && named.title.includes('The station has sent nothing for 25 seconds.'), `${story} · ${named?.words}`);
    check('the frame and the panel never said different words', steps.every((s) => (s.panel === 'connecting') === (s.frame === 'Control plane connecting')), story);
    await shot('04-silence-by-name');
    await fetch(`${URL_}__mute?on=0`);
    await page.locator('[data-panel="desk.lamp"]').waitFor({ timeout: SILENCE_MS + 10_000 });
    await sleep(300);
    const back = await said();
    check('once the station answers, the desk is drawn and the frame says Connected', back.frame === 'Connected' && back.panel === null && back.desk, JSON.stringify(back));
    await ctx.close();
  } catch (e) {
    failed = e;
  } finally {
    await browser.close().catch(() => {});
    station.kill('SIGCONT');
    station.kill('SIGTERM');
  }
  if (failed) check('the run finished', false, String(failed?.stack ?? failed));
  const bad = results.filter((r) => !r.ok);
  console.log(`\n${results.length - bad.length} of ${results.length} passed`);
  for (const r of bad) console.log('FAILED', r.name, r.detail);
  process.exit(bad.length ? 1 : 0);
}
