// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
//
// The DJ's playlist in the studio app (1.4; ADR-0304), in a real browser against the stand-in
// station (station.mjs): the column on the Carts tab (`carts.playlist`), the two dialogs
// (`carts.playlist-choose`, `carts.playlist-add`), the two lines on the Desk (`desk.playlist`)
// and the status bar's item on the one-column desk, the keys F8, F9 and ⇧F8 on every tab, and
// what a preparing window, a station older than 1.4 and a list changed by someone else do.
//
// It checks the screens, not the station: the stand-in answers as the control plane's
// documentation says it does. Each scene is drawn in Dark, Light and Night, at 1,440 by 900
// (100 % and 120 % text), 1,280 by 600 (the smallest window, at both text sizes) and 2,560 by
// 1,440, and photographed.
//
//   cd apps/studio && pnpm build
//   PLAYWRIGHT_CORE=/path/to/node_modules/playwright-core OUT=/some/dir node tests/playlist/shoot.mjs
//   ONLY=looks,keys … node tests/playlist/shoot.mjs      # some sections only
//
// Playwright is not a dependency of the repository (see tests/m2/drive.mjs). Screenshots go to
// OUT (target/shots-playlist unless told). `just test-playlist-screens`. Not in `ci`.
import { createRequire } from 'node:module';
import { createServer } from 'node:http';
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { dirname, extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { PlaylistStation } from './station.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_CORE ?? 'playwright-core');
const here = dirname(fileURLToPath(import.meta.url));
const DIST = process.env.DIST ?? join(here, '..', '..', 'apps', 'studio', 'dist');
const OUT = process.env.OUT ?? join(here, '..', '..', 'target', 'shots-playlist');
const PORT = Number(process.env.PORT ?? 28141);
const ONLY = process.env.ONLY ? process.env.ONLY.split(',') : null;
const run = (name) => !ONLY || ONLY.includes(name);
mkdirSync(OUT, { recursive: true });
if (!existsSync(join(DIST, 'index.html'))) throw new Error(`no build at ${DIST}: run \`pnpm build\` in apps/studio first`);

const results = [];
function check(name, ok, detail = '') {
  results.push({ name, ok: !!ok, detail });
  console.log(ok ? 'PASS' : 'FAIL', name, ok ? '' : detail);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---- the studio's build and the stand-in on one loopback port ----
let station = null;
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2', '.json': 'application/json' };
const server = createServer((req, res) => {
  const url = new URL(req.url, 'http://x');
  const path = decodeURIComponent(url.pathname);
  if (/^\/(api\/|health)/.test(path)) {
    if (!station) return void res.writeHead(503).end();
    if (path === '/api/v1/studio/events') {
      res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store' });
      const send = () => station && res.write(`event: state\ndata: ${JSON.stringify(station.studioView())}\n\n`);
      send();
      const every = setInterval(send, 500);
      return void req.on('close', () => clearInterval(every));
    }
    if (path === '/api/v1/rehearsal/events' && station.rehearsalOn) {
      res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store' });
      const send = () => station && res.write(`event: state\ndata: ${JSON.stringify(station.rehearsalView())}\n\n`);
      send();
      const every = setInterval(send, 500);
      return void req.on('close', () => clearInterval(every));
    }
    if (path.startsWith('/api/v1/chat')) return void res.writeHead(503, { 'content-type': 'application/json' }).end('{"error":"not in the stand-in"}');
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    return void req.on('end', () => {
      let body;
      try {
        body = chunks.length ? JSON.parse(Buffer.concat(chunks).toString('utf8')) : undefined;
      } catch {
        body = undefined;
      }
      const [status, out] = station.handle(req.method, path + url.search, body);
      if (status === 204) return void res.writeHead(204).end();
      res.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(out));
    });
  }
  const file = join(DIST, path === '/' ? 'index.html' : path);
  if (!file.startsWith(DIST) || !existsSync(file)) return void res.writeHead(404).end();
  res.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' }).end(readFileSync(file));
});
await new Promise((r) => server.listen(PORT, '127.0.0.1', r));
const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROMIUM });

const TAB_KEY = { desk: 'Control+1', carts: 'Control+3', schedule: 'Control+5' };
/** A window on a station, on a tab. */
async function open(st, { size = [1440, 900], theme = 'dark', text = 1, tab = 'carts' } = {}) {
  station = st;
  const ctx = await browser.newContext({ viewport: { width: size[0], height: size[1] }, deviceScaleFactor: 1, timezoneId: 'Europe/London' });
  await ctx.addInitScript(([t, z]) => {
    try {
      localStorage.setItem('weavesignal.theme', t);
      localStorage.setItem('weavesignal.zoom', String(z));
    } catch {}
  }, [theme, text]);
  const page = await ctx.newPage();
  page.on('pageerror', (e) => check('no page errors', false, e.message));
  await page.goto(`http://127.0.0.1:${PORT}/`);
  await page.locator('[data-panel="studio.frame"] .link[data-link="live"]').waitFor({ timeout: 15_000 });
  if (st.me().role === 'presenter') await page.getByRole('button', { name: 'Skip for now' }).click({ timeout: 1500 }).catch(() => {});
  await page.keyboard.press(TAB_KEY[tab]);
  await page.locator(tab === 'carts' ? '[data-panel="carts.wall"]' : tab === 'desk' ? '[data-panel="desk.carts"]' : '[data-panel="calendar.toolbar"]').waitFor({ timeout: 15_000 });
  await sleep(700);
  return { ctx, page };
}
const tag = ({ size = [1440, 900], theme = 'dark', text = 1 }) => `${theme}-${size[0]}x${size[1]}${text === 1 ? '' : `-text${Math.round(text * 100)}`}`;
const shot = async (page, name) => {
  await sleep(200);
  await page.screenshot({ path: join(OUT, `${name}.png`) });
};
const column = (page) => page.locator('[data-panel="carts.playlist"]');
const sentSince = (st, n) => st.sent.slice(n);
/** What the playlist's panels say, for the words that must never be there. */
const words = (page) => page.evaluate(() => [...document.querySelectorAll('[data-panel="carts.playlist"], [data-panel="desk.playlist"], [data-panel="carts.playlist-choose"][open], [data-panel="carts.playlist-add"][open], .statusbar .plbar')].map((e) => `${e.textContent} ${[...e.querySelectorAll('[title],[aria-label]')].map((x) => `${x.getAttribute('title') ?? ''} ${x.getAttribute('aria-label') ?? ''}`).join(' ')}`).join(' '));
const NEVER = /\bauto\b|automatic|auto-advance|autoplay/i;
/** One part of the run: a failure in it is one FAIL, and the run goes on (a timeout in the
 *  second run of this suite ended it four sections early). */
async function part(name, fn) {
  try {
    await fn();
  } catch (e) {
    check(`${name}: ran to its end`, false, String(e?.message ?? e).split('\n')[0]);
    for (const c of browser.contexts()) await c.close().catch(() => {});
  }
}

// ---- the scenes ----
/** Friday set plays through: four played, Salt Road playing with 1:12 left, Haul Away NEXT, a
 *  FILE MISSING row and a REMOVED row ahead. The design note's own picture. */
function through(o = {}) {
  const st = new PlaylistStation(o);
  st.friday.play_through = true;
  st.putOnDesk(st.friday, 6);
  st.markPlayed(st.friday, [1, 2, 3, 4], [26, 25, 10, 5]);
  st.playRow(st.friday, 5, 72, { through: true });
  return st;
}
function waits(o = {}) {
  const st = new PlaylistStation(o);
  st.putOnDesk(st.friday, 1);
  return st;
}
function held(o = {}) {
  const st = new PlaylistStation(o);
  st.friday.play_through = true;
  st.putOnDesk(st.friday, 6);
  st.markPlayed(st.friday, [1, 2, 3, 4, 5], [26, 25, 10, 5, 2]);
  st.held.set('steeped', 'HELD: the desk restarted. Salt Road was cut off.');
  return st;
}
function ended(o = {}) {
  const st = new PlaylistStation(o);
  st.putOnDesk(st.friday, 0);
  st.markPlayed(st.friday, [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 14], [50, 49, 45, 41, 40, 36, 32, 31, 28, 22, 21, 15]);
  return st;
}
const SCENES = { through, waits, held, ended };

/** A panel is whole inside the window, and nothing makes the page scroll sideways. */
async function inside(page, sel, what) {
  const r = await page.evaluate((s) => {
    const e = document.querySelector(s);
    if (!e) return null;
    const b = e.getBoundingClientRect();
    return { l: b.left, t: b.top, r: b.right, b: b.bottom, w: innerWidth, h: innerHeight, over: document.documentElement.scrollWidth - innerWidth };
  }, sel);
  check(`${what}: inside the window, and the page does not scroll sideways`, !!r && r.l >= -0.5 && r.t >= -0.5 && r.r <= r.w + 0.5 && r.b <= r.h + 0.5 && r.over <= 1, JSON.stringify(r));
}

// ---- 1. how it looks: every list state, theme, window and text size ----
const bare = {};
if (run('looks') || run('foot')) {
  const LOOKS = [
    { size: [1440, 900], theme: 'dark' },
    { size: [1440, 900], theme: 'light' },
    { size: [1440, 900], theme: 'night' },
    { size: [1440, 900], theme: 'dark', text: 1.2 },
    { size: [1280, 600], theme: 'dark' },
    { size: [1280, 600], theme: 'light', text: 1.2 },
    { size: [2560, 1440], theme: 'night' },
    // A text size at which the wall itself goes to three columns (the window is 960 px to it).
    { size: [1440, 900], theme: 'dark', text: 1.5 },
  ];
  /** A pad's height with no playlist on the desk, by look: the column must cost the wall none. */
  for (const look of LOOKS) await part(`carts-none-${tag(look)}`, async () => {
    const { ctx, page } = await open(new PlaylistStation(), look);
    bare[tag(look)] = await page.evaluate(() => Math.round(document.querySelector('[data-panel="carts.wall"] .pad').getBoundingClientRect().height));
    const foot = await page.evaluate(() => {
      const f = document.querySelector('[data-panel="carts.sounding"]').getBoundingClientRect();
      const k = document.querySelector('[data-panel="carts.sounding"] .keys').getBoundingClientRect();
      // Rects are in the window's pixels in Chromium, whatever the text size: a rem is 16 px times the zoom.
      return { h: Math.round(f.height), keysW: Math.round(k.width), keysRight: Math.round(k.right), w: innerWidth, rem: parseFloat(getComputedStyle(document.documentElement).fontSize) * (Number(getComputedStyle(document.documentElement).zoom) || 1) };
    });
    // From 1.3.2 to 1.3.4 the Keys tab's stylesheet reached these hints: zero wide, seven lines tall.
    check(`carts-none-${tag(look)}: the foot's key hints have their width, inside the window, in three lines at most`, foot.keysW > 200 && foot.keysRight <= foot.w + 0.5 && foot.h <= 7.5 * foot.rem, JSON.stringify(foot));
    if (look.theme === 'dark' && !look.text) await shot(page, `carts-none-${tag(look)}`);
    await ctx.close();
  });
  if (run('looks')) await part('looks', async () => {
  for (const look of LOOKS) {
    for (const [scene, make] of Object.entries(SCENES)) await part(`carts-${scene}-${tag(look)}`, async () => {
      // Every state at the two worst windows; the picture of the design note everywhere.
      if (scene !== 'through' && !(look.theme === 'dark' && look.text === undefined)) return;
      const st = make();
      const { ctx, page } = await open(st, look);
      const name = `carts-${scene}-${tag(look)}`;
      const stacked = look.text && look.size[0] / look.text < 1000;
      // Beside the wall the column is whole in the window. Under the wall (a narrow window) the
      // tab scrolls: the list is as wide as the wall and nothing scrolls sideways.
      if (!stacked) await inside(page, '[data-panel="carts.playlist"]', name);
      else {
        const s2 = await page.evaluate(() => {
          const w = document.querySelector('[data-panel="carts.wall"]').getBoundingClientRect();
          const p = document.querySelector('[data-panel="carts.playlist"]').getBoundingClientRect();
          return { wallTop: Math.round(w.top), wallH: Math.round(w.height), listTop: Math.round(p.top), listH: Math.round(p.height), over: document.documentElement.scrollWidth - innerWidth, right: p.right, w: innerWidth };
        });
        check(`${name}: the list stands under the wall, each with its height, and nothing scrolls sideways`, s2.wallH > 200 && s2.listH > 150 && s2.listTop >= s2.wallTop + s2.wallH - 1 && s2.over <= 1 && s2.right <= s2.w + 0.5, JSON.stringify(s2));
        // A start must not pull the tab down to the list and move the pads under a hand.
        const before = await page.evaluate(() => Math.round(document.querySelector('[data-panel="carts.wall"] .pad').getBoundingClientRect().top));
        await page.keyboard.press('F8');
        await sleep(900);
        const after = await page.evaluate(() => Math.round(document.querySelector('[data-panel="carts.wall"] .pad').getBoundingClientRect().top));
        check(`${name}: F8 starts the next track and the wall stays where it was`, after === before && st.sent.some((x) => x.body?.op === 'playlist_next'), `${before} then ${after}`);
      }
      const wall = await page.evaluate(() => {
        const pads = [...document.querySelectorAll('[data-panel="carts.wall"] .pad')];
        const lefts = new Set(pads.map((p) => Math.round(p.getBoundingClientRect().left)));
        const labels = pads.map((p) => p.querySelector('.label')).filter((l) => l && l.textContent.trim() && !l.closest('.empty'));
        return { cols: lefts.size, rows: new Set(pads.map((p) => Math.round(p.getBoundingClientRect().top))).size, padW: Math.round(pads[0].getBoundingClientRect().width), padH: Math.round(pads[0].getBoundingClientRect().height), cut: labels.filter((l) => l.scrollHeight > l.clientHeight + 1).length, wallW: Math.round(document.querySelector('[data-panel="carts.wall"]').getBoundingClientRect().width), colW: Math.round(document.querySelector('[data-panel="carts.playlist"]').getBoundingClientRect().width) };
      });
      const zoomed = stacked;
      wall.bare = bare[tag(look)];
      // The column takes width, not height. The bank strip is narrower beside it, so it may take a
      // line more: a pad may lose 6 % of its height to that, and in a short window 10 px.
      if (!zoomed) check(`${name}: the column takes width, not height: a pad keeps its height but for a strip that wraps sooner`, wall.padH >= Math.min(wall.bare * 0.94, wall.bare - 10) - 0.5 || wall.padH >= wall.bare - 10, `${wall.padH} px with the column, ${wall.bare} px without`);
      if (!zoomed) check(`${name}: the wall keeps six by four beside the column`, wall.cols === 6 && wall.rows === 4, JSON.stringify(wall));
      else check(`${name}: where the wall goes to three columns the list goes under it`, wall.cols === 3 && wall.colW >= wall.wallW - 2, JSON.stringify(wall));
      console.log('     ', name, JSON.stringify(wall));
      const col = await column(page).evaluate((el) => {
        const cut = (s) => [...el.querySelectorAll(s)].filter((x) => x.scrollWidth > x.clientWidth + 1).length;
        const foot = el.querySelector('.plfoot').getBoundingClientRect();
        const btns = [...el.querySelectorAll('.plfoot .btn')].map((b) => ({ t: b.textContent.trim(), over: b.scrollWidth - b.clientWidth, in: b.getBoundingClientRect().right <= foot.right + 0.5 }));
        const rows = el.querySelector('.rows');
        const vis = (s) => {
          const r = el.querySelector(s);
          if (!r || !rows) return null;
          const a = r.getBoundingClientRect();
          const b = rows.getBoundingClientRect();
          return a.top >= b.top - 1 && a.bottom <= b.bottom + 1;
        };
        return { cutTimes: cut('.row .t'), btns, playingSeen: vis('.row.playing, .row.ending'), nextSeen: vis('.row.next'), state: el.dataset.state, shown: rows ? [...rows.querySelectorAll('.row')].filter((r) => r.getBoundingClientRect().bottom <= rows.getBoundingClientRect().bottom + 1 && r.getBoundingClientRect().top >= rows.getBoundingClientRect().top - 1).length : 0 };
      });
      check(`${name}: no time is cut, and the four buttons fit their column`, col.cutTimes === 0 && col.btns.length === 4 && col.btns.every((b) => b.over <= 0 && b.in), JSON.stringify(col));
      // Six to eight rows in the smallest window (the design note); at 120 % text there, the two that matter.
      const least = zoomed ? 3 : look.size[1] > 600 ? 4 : look.text ? 2 : 5;
      if (scene === 'through') check(`${name}: the playing row and NEXT are in sight, with ${least} rows or more`, col.playingSeen === true && col.nextSeen === true && col.shown >= least, JSON.stringify(col));
      check(`${name}: the list says ${scene === 'through' ? 'PLAYS THROUGH' : scene === 'waits' ? 'WAITS FOR NEXT' : scene.toUpperCase()}`, col.state === { through: 'plays_through', waits: 'waits_for_next', held: 'held', ended: 'ended' }[scene]);
      check(`${name}: never AUTO, automatic or auto-advance`, !NEVER.test(await words(page)), (await words(page)).match(NEVER)?.[0]);
      await shot(page, name);
      await ctx.close();
    });
  }
  // HELD says why once, without the word twice; REMOVED and FILE MISSING say so; NEXT has its key.
  {
    const { ctx, page } = await open(held());
    const t = (await column(page).innerText()).replace(/\s+/g, ' ');
    check('HELD gives the station’s reason, and says the word once', /The desk restarted\. Salt Road was cut off\./.test(t) && (t.match(/held/gi) ?? []).length === 1, t.slice(0, 200));
    await ctx.close();
  }
  {
    const { ctx, page } = await open(through());
    const rows = await column(page).locator('.row').evaluateAll((els) => els.map((e) => ({ cls: e.className, text: e.textContent.replace(/\s+/g, ' ').trim(), aria: e.getAttribute('aria-label') })));
    check('a row whose sound is gone says FILE MISSING, and one whose cart was removed says REMOVED with the name it had', rows.some((r) => /missing/.test(r.cls) && /Show close/.test(r.text) && /File missing/i.test(r.text)) && rows.some((r) => /removed/.test(r.cls) && /Old jingle 2019/.test(r.text) && /Removed/i.test(r.text)), JSON.stringify(rows.filter((r) => /missing|removed/.test(r.cls))));
    const next = rows.filter((r) => /\bnext\b/.test(r.cls));
    check('one row carries NEXT, with its key', next.length === 1 && /Haul Away/.test(next[0].text) && /Next\s*F8/i.test(next[0].text) && /next, F8 plays it/.test(next[0].aria), JSON.stringify(next));
    check('NEXT is said nowhere on the tab but in the playlist’s panel', (await page.evaluate(() => [...document.querySelectorAll('.state')].filter((s) => /^\s*next\s*$/i.test(s.textContent) && !s.closest('[data-panel="carts.playlist"]')).length)) === 0);
    check('played rows give the time they started, the playing row its time left', /^\d\d:\d\d$/.test(rows[2].text.split(' ').at(-1)) && rows.some((r) => /playing/.test(r.cls) && /−1:\d\d/.test(r.text) && /Rùnach/.test(r.text)), JSON.stringify([rows[2].text, rows[4].text]));
    const foot = (await column(page).locator('.plfoot .left').innerText()).replace(/\s+/g, ' ');
    check('the foot adds what is left and says about when it ends; a bed makes it "about"', /^\d+ left · about \d+:\d\d ends about \d\d:\d\d$/.test(foot), foot);
    await ctx.close();
  }
  });
}

// ---- 2. the keys, on every tab ----
if (run('keys')) await part('keys', async () => {
  const st = waits();
  const { ctx, page } = await open(st);
  let n = st.sent.length;
  const shown = await column(page).locator('.row.next').getAttribute('data-row');
  await page.keyboard.press('F8');
  await sleep(500);
  let sent = sentSince(st, n);
  check('F8 sends Next with the row this window shows as NEXT', sent.length === 1 && sent[0].body.op === 'playlist_next' && sent[0].body.expect === shown && shown === st.friday.rows[0].id, JSON.stringify(sent));
  check('and the row plays, with the mark on the one after', (await column(page).locator('.row.playing').getAttribute('data-row')) === st.friday.rows[0].id && (await column(page).locator('.row.next').getAttribute('data-row')) === st.friday.rows[1].id);
  n = st.sent.length;
  await page.keyboard.press('Shift+F8');
  await sleep(500);
  sent = sentSince(st, n);
  check('⇧F8 cues the NEXT row and moves no mark', sent.length === 1 && sent[0].body.op === 'playlist_cue' && (await column(page).locator('.row.next.cued').count()) === 1 && /in your headphones/i.test(await column(page).locator('.row.next').innerText()), JSON.stringify(sent));
  await page.keyboard.press('Shift+F8');
  await sleep(400);
  n = st.sent.length;
  await page.keyboard.press('F9');
  await sleep(700);
  sent = sentSince(st, n);
  check('F9 stops the row the list plays; the mark stays', sent.length === 1 && sent[0].body.op === 'playlist_stop' && (await column(page).locator('.row.playing').count()) === 0 && (await column(page).locator('.row.next').getAttribute('data-row')) === st.friday.rows[1].id, JSON.stringify(sent));
  // The fade takes 300 ms, and the view that says the row has ended comes a moment after.
  await page.waitForFunction(() => !document.querySelector('[data-panel="carts.playlist"] .row.stopping'), null, { timeout: 5000 });
  await sleep(1200);
  n = st.sent.length;
  await page.keyboard.press('F9');
  await sleep(400);
  check('F9 with nothing playing sends nothing, and says so', sentSince(st, n).length === 0 && /Nothing to stop/.test(await page.locator('[data-panel="carts.toast"]').innerText().catch(() => '')), `${JSON.stringify(sentSince(st, n))} ${await page.locator('[data-panel="carts.toast"]').innerText().catch(() => 'no notice')}`);
  // Two people: the mark moved under this window before its press arrived.
  n = st.sent.length;
  const stale = await column(page).locator('.row.next').getAttribute('data-row');
  st.runs[0].next = st.friday.rows[3].id;
  await page.evaluate(() => 0);
  await page.keyboard.press('F8');
  await sleep(600);
  sent = sentSince(st, n);
  check('a press that finds the mark moved starts nothing, and the window says whose press it was', sent[0]?.body.expect === stale && /already pressed Next/.test(await page.locator('[data-panel="carts.toast"]').innerText()) && (await column(page).locator('.row.playing').count()) === 0, JSON.stringify(sent));
  // Rows passed over are named.
  st.runs[0].next = st.friday.rows[9].id;
  await sleep(900);
  // The mark is on a row that cannot play: NEXT is drawn on the first after it that can.
  check('with the mark on a FILE MISSING row, NEXT is drawn on the row F8 will play', (await column(page).locator('.row.next').getAttribute('data-row')) === st.friday.rows[10].id && !(await column(page).locator(`.row[data-row="${st.friday.rows[9].id}"]`).getAttribute('class')).includes(' next'));
  n = st.sent.length;
  await page.keyboard.press('F8');
  await sleep(600);
  check('and the press carries the station’s mark', sentSince(st, n)[0]?.body.expect === st.friday.rows[9].id, JSON.stringify(sentSince(st, n)));
  check('Next passes over a FILE MISSING row, plays the first that can, and says which it passed', (await column(page).locator('.row.playing').getAttribute('data-row')) === st.friday.rows[10].id && /Show close/.test(await page.locator('[data-panel="carts.toast"]').innerText()), await page.locator('[data-panel="carts.toast"]').innerText().catch(() => 'no notice'));
  await page.keyboard.press('F9');
  await sleep(500);
  // On a tab that draws no playlist, a notice says what F8 started.
  for (const [tab, panel] of [['schedule', 'studio.notice'], ['desk', null]]) {
    await page.keyboard.press(TAB_KEY[tab]);
    await sleep(700);
    n = st.sent.length;
    await page.keyboard.press('F8');
    await sleep(600);
    sent = sentSince(st, n);
    const said = panel ? await page.locator(`[data-panel="${panel}"]`).innerText().catch(() => '') : '';
    check(`F8 works on the ${tab} tab${panel ? ', and a notice says what it started' : ''}`, sent.length === 1 && sent[0].body.op === 'playlist_next' && (!panel || /^Playing “/.test(said.trim())), `${JSON.stringify(sent)} ${said}`);
    if (panel) await shot(page, 'schedule-notice-dark-1440x900');
    await page.keyboard.press('F9');
    await sleep(500);
  }
  // F-keys do nothing in a text field, and nothing behind a dialog.
  await page.keyboard.press(TAB_KEY.carts);
  await sleep(500);
  await page.getByTestId('playlist-open').click();
  await page.locator('[data-panel="carts.playlist-choose"][open]').waitFor();
  n = st.sent.length;
  await page.keyboard.press('F8');
  await page.locator('[data-panel="carts.playlist-choose"] input[type="text"]').first().focus();
  await page.keyboard.press('F8');
  await page.keyboard.press('F9');
  await sleep(300);
  const chooseSays = (await page.locator('[data-panel="carts.playlist-choose"]').innerText()).replace(/\s+/g, ' ');
  check('while a dialog is open, and in its text field, F8 and F9 do nothing; the dialog says so', sentSince(st, n).length === 0 && /While this is open, F8 does nothing/.test(chooseSays), `${JSON.stringify(sentSince(st, n))} ${chooseSays.slice(0, 260)}`);
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await ctx.close();

  // The list has ended; no list on the desk; a station older than 1.4.
  {
    const st2 = ended();
    const { ctx: c2, page: p2 } = await open(st2);
    const n2 = st2.sent.length;
    await p2.keyboard.press('F8');
    await sleep(400);
    check('at the end of the list F8 sends nothing and says the list has ended', sentSince(st2, n2).length === 0 && /The list has ended/.test(await p2.locator('[data-panel="carts.toast"]').innerText()) && (await column(p2).getByRole('button', { name: /^Next/ }).isDisabled()));
    await c2.close();
  }
  {
    const st3 = new PlaylistStation();
    const { ctx: c3, page: p3 } = await open(st3);
    const n3 = st3.sent.length;
    await p3.keyboard.press('F8');
    await sleep(400);
    check('with no playlist on the desk there is no column, F8 sends nothing and says where to put one', (await column(p3).count()) === 0 && sentSince(st3, n3).length === 0 && /No playlist on the desk/.test(await p3.locator('[data-panel="carts.toast"]').innerText()) && (await p3.getByTestId('playlist-open').isVisible()));
    await shot(p3, 'carts-none-dark-1440x900');
    await c3.close();
  }
  {
    const st4 = new PlaylistStation({ playlists: false });
    const { ctx: c4, page: p4 } = await open(st4);
    const n4 = st4.sent.length;
    await p4.keyboard.press('F8');
    await sleep(400);
    check('a station older than 1.4 has no Playlist… button, and F8 says it has no playlists', (await p4.getByTestId('playlist-open').count()) === 0 && (await column(p4).count()) === 0 && sentSince(st4, n4).length === 0 && /No playlists at this station/.test(await p4.locator('[data-panel="carts.toast"]').innerText()));
    await c4.close();
  }
});

// ---- 3. a preparing window sets the list up and plays nothing ----
if (run('preparing')) await part('preparing', async () => {
  const st = new PlaylistStation({ nowMinutes: 13 * 60 + 52, role: 'presenter', preparing: true });
  st.putOnDesk(st.friday, 3);
  const { ctx, page } = await open(st);
  check('a preparing window is shown its own show’s list and mark', (await column(page).count()) === 1 && (await column(page).locator('.row.next').getAttribute('data-row')) === st.friday.rows[2].id && /preparing/.test(await column(page).innerText()));
  const n = st.sent.length;
  await page.keyboard.press('F8');
  await page.keyboard.press('F9');
  await page.keyboard.press('Shift+F8');
  await sleep(400);
  check('its F8, F9 and ⇧F8 send nothing, and its Next, Stop and Cue are off', sentSince(st, n).length === 0 && (await column(page).getByRole('button', { name: /^Next/ }).isDisabled()) && (await column(page).getByRole('button', { name: /^Stop/ }).isDisabled()) && (await column(page).getByRole('button', { name: /^Cue/ }).isDisabled()));
  await column(page).locator('.row').nth(5).focus();
  await column(page).getByRole('button', { name: 'Next from here' }).click();
  await sleep(500);
  const put = st.sent.at(-1);
  check('it moves its own show’s mark: Next from here', put?.method === 'PUT' && put.path === '/api/v1/playlists/run' && put.body.show === 'steeped' && put.body.next === st.friday.rows[5].id && (await column(page).locator('.row.next').getAttribute('data-row')) === st.friday.rows[5].id, JSON.stringify(put));
  await shot(page, 'carts-preparing-dark-1440x900');
  await ctx.close();
  // In the smallest window the column still says that it plays nothing from here.
  const { ctx: c2, page: p2 } = await open(st, { size: [1280, 600] });
  check('in the smallest window the column still says a preparing window plays nothing', /This window is preparing/.test(await column(p2).innerText()) && (await column(p2).locator('.why.keep').isVisible()));
  await shot(p2, 'carts-preparing-dark-1280x600');
  await c2.close();
});

// ---- 4. changing a list in place, and the two dialogs ----
if (run('change')) await part('change', async () => {
  const st = waits();
  const { ctx, page } = await open(st);
  const ids = () => column(page).locator('.row').evaluateAll((els) => els.map((e) => e.dataset.row));
  const before = await ids();
  // The rows are reached with Tab and moved through with the arrows; ⏎ on a row does nothing.
  await column(page).locator('.row').first().focus();
  let n = st.sent.length;
  await page.keyboard.press('Enter');
  await page.keyboard.press('Space');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await sleep(200);
  check('↓ moves through the rows; ⏎ and Space on a row send nothing and fire no cart', sentSince(st, n).length === 0 && (await page.evaluate(() => document.activeElement?.dataset.row)) === before[2]);
  await shot(page, 'carts-row-tools-dark-1440x900');
  await column(page).getByRole('button', { name: /^Move .* down$/ }).click();
  await sleep(500);
  let after = await ids();
  let put = st.sent.at(-1);
  check('Move down saves the whole list in its new order, at the version read', put.method === 'PUT' && put.body.version === 1 && JSON.stringify(put.body.rows.map((r) => r.id)) === JSON.stringify(after) && after[3] === before[2] && after[2] === before[3], JSON.stringify(put.body));
  check('and the focus stays on the row that moved', (await page.evaluate(() => document.activeElement?.dataset.row)) === before[2]);
  await column(page).getByRole('button', { name: 'Remove' }).click();
  await sleep(500);
  after = await ids();
  check('Remove takes the row out; its cart stays on the wall', after.length === before.length - 1 && !after.includes(before[2]) && st.carts.length === 12);
  // Someone else saved the list first.
  st.staleNext = true;
  await column(page).locator('.row').nth(1).focus();
  await column(page).getByRole('button', { name: /^Move .* down$/ }).click();
  await sleep(900);
  check('a save after someone else’s is refused in the station’s words, and the window reads the list again', /Shona Campbell changed this playlist/.test(await page.locator('[data-panel="carts.toast"]').innerText()) && JSON.stringify(await ids()) === JSON.stringify(after));
  const tools = async () => ({ shown: await column(page).locator('.row .tools').count(), on: await page.evaluate(() => document.activeElement?.closest?.('.row')?.dataset.row ?? null), of: await column(page).locator('.row:has(.tools)').getAttribute('data-row').catch(() => null) });
  let tl = await tools();
  check('after it the focus is back on the row, and its tools are where the focus is', tl.shown === 1 && tl.on !== null && tl.on === tl.of, JSON.stringify(tl));
  await page.getByTestId('playlist-open').focus();
  tl = await tools();
  check('a row’s tools go when the focus leaves the list', tl.shown === 0, JSON.stringify(tl));
  // After each track.
  await column(page).locator('details.after summary').click();
  await shot(page, 'carts-after-each-track-dark-1440x900');
  await column(page).getByRole('button', { name: /Play the next one/ }).click();
  await sleep(600);
  put = st.sent.at(-1);
  check('After each track is a plain choice of two, saved with the list', put.body.play_through === true && (await column(page).getAttribute('data-state')) === 'plays_through' && !NEVER.test(await words(page)), JSON.stringify(put.body.play_through));

  // Add…
  await column(page).getByRole('button', { name: 'Add…' }).click();
  const add = page.locator('[data-panel="carts.playlist-add"][open]');
  await add.waitFor();
  await inside(page, '[data-panel="carts.playlist-add"][open]', 'the Add dialog at 1440 by 900');
  await add.getByText('Harbour Reel').click();
  await add.getByText('Low Tide').click();
  await add.getByRole('button', { name: /Stings/ }).click();
  await add.getByText('News sting').click();
  await shot(page, 'add-dark-1440x900');
  check('the dialog counts what is chosen, in the order chosen', /3 chosen: Harbour Reel, Low Tide, News sting/.test((await add.locator('.picked').innerText()).replace(/\s+/g, ' ')) && /While this is open, F8 does nothing/.test((await add.innerText()).replace(/\s+/g, ' ')), (await add.innerText()).replace(/\s+/g, ' ').slice(0, 300));
  const rowsBefore = (await ids()).length;
  await add.getByRole('button', { name: /^Add 3 tracks/ }).click();
  await sleep(700);
  put = st.sent.at(-1);
  const tail = put.body.rows.slice(-3).map((r) => r.cart);
  check('Add puts them at the end of the list in that order', JSON.stringify(tail) === JSON.stringify([st.c.reel.id, st.c.low.id, st.c.news.id]) && (await ids()).length === rowsBefore + 3 && (await add.count()) === 0, JSON.stringify(tail));

  // Playlist…
  await page.getByTestId('playlist-open').click();
  const choose = page.locator('[data-panel="carts.playlist-choose"][open]');
  await choose.waitFor();
  await inside(page, '[data-panel="carts.playlist-choose"][open]', 'the Playlists dialog at 1440 by 900');
  await shot(page, 'choose-dark-1440x900');
  const text = (await choose.innerText()).replace(/\s+/g, ' ');
  check('Playlist… lists the show’s own and the station’s, and which is on the desk', /Steeped’s own/.test(text) && /The station’s/.test(text) && /Friday set/.test(text) && /Station idents/.test(text) && (await choose.locator('li.on').count()) === 1 && /On the desk/i.test(await choose.locator('li.on').innerText()));
  await choose.locator('#pc-new-steeped').fill('Sunday slow set');
  await choose.getByRole('button', { name: 'New playlist' }).first().click();
  await sleep(600);
  const made = st.sent.at(-1);
  check('New makes an empty list for its owner; nothing goes on the desk by itself', made.method === 'POST' && made.body.name === 'Sunday slow set' && made.body.show === 'steeped' && made.body.play_through === false && st.runs.length === 1 && st.runs[0].playlist === st.friday.id, JSON.stringify(made));
  const sunday = st.lists.find((l) => l.name === 'Sunday slow set');
  await choose.locator(`[data-list="${sunday.id}"]`).getByRole('button', { name: 'Put on the desk' }).click();
  await sleep(600);
  check('Put on the desk sends the owner and the list, and starts nothing', st.sent.at(-1).path === '/api/v1/playlists/run' && st.sent.at(-1).body.playlist === sunday.id && st.sent.at(-1).body.show === 'steeped' && st.sounding.length === 0);
  await choose.locator(`[data-list="${sunday.id}"]`).getByRole('button', { name: 'Rename' }).click();
  await choose.locator('#pc-rename').fill('Friday set');
  await choose.getByRole('button', { name: 'Save name' }).click();
  await sleep(300);
  check('a name already used by the owner is refused before it is sent', /already/.test(await choose.getByTestId('pc-problem').innerText()));
  await choose.locator('#pc-rename').fill('Sunday set');
  await choose.getByRole('button', { name: 'Save name' }).click();
  await sleep(600);
  check('Rename saves the list’s name', st.lists.some((l) => l.name === 'Sunday set'));
  await choose.locator(`[data-list="${sunday.id}"]`).getByRole('button', { name: 'Delete…' }).click();
  await shot(page, 'choose-delete-dark-1440x900');
  await choose.getByRole('button', { name: 'Delete playlist' }).click();
  await sleep(600);
  check('Delete asks first, then deletes at the version read; the owner then has no list on the desk', !st.lists.some((l) => l.id === sunday.id) && /^DELETE$/.test(st.sent.at(-1).method) && st.runs.length === 0);
  await page.keyboard.press('Escape');
  await sleep(400);
  check('with the list gone from the desk the column goes too', (await column(page).count()) === 0);
  await ctx.close();

  // The dialogs in the smallest window, at a large text size, in Light and Night.
  for (const look of [{ size: [1280, 600], theme: 'light', text: 1.2 }, { size: [1280, 600], theme: 'night' }, { size: [1440, 900], theme: 'light' }]) {
    const st2 = through();
    const { ctx: c2, page: p2 } = await open(st2, look);
    await p2.getByTestId('playlist-open').click();
    await p2.locator('[data-panel="carts.playlist-choose"][open]').waitFor();
    await inside(p2, '[data-panel="carts.playlist-choose"][open]', `the Playlists dialog, ${tag(look)}`);
    await shot(p2, `choose-${tag(look)}`);
    await p2.keyboard.press('Escape');
    await sleep(300);
    await column(p2).getByRole('button', { name: 'Add…' }).click();
    await p2.locator('[data-panel="carts.playlist-add"][open]').waitFor();
    await inside(p2, '[data-panel="carts.playlist-add"][open]', `the Add dialog, ${tag(look)}`);
    await shot(p2, `add-${tag(look)}`);
    await c2.close();
  }
});

// ---- 5. the Desk tab: two lines under the carts, and the status bar on the one-column desk ----
if (run('desk')) await part('desk', async () => {
  for (const look of [{ size: [1440, 900], theme: 'dark' }, { size: [1440, 900], theme: 'light' }, { size: [1440, 900], theme: 'night' }, { size: [1280, 600], theme: 'dark' }, { size: [1440, 900], theme: 'dark', text: 1.2 }, { size: [2560, 1440], theme: 'dark' }]) {
    const st = through();
    const { ctx, page } = await open(st, { ...look, tab: 'desk' });
    const name = `desk-through-${tag(look)}`;
    const d = await page.evaluate(() => {
      const pl = document.querySelector('[data-panel="desk.playlist"]');
      const carts = document.querySelector('[data-panel="desk.carts"]');
      const bar = document.querySelector('.statusbar .plbar');
      const sb = document.querySelector('.statusbar').getBoundingClientRect();
      const slot = document.querySelector('.col.right > :last-child')?.getBoundingClientRect();
      const one = getComputedStyle(document.querySelector('.cols')).gridTemplateColumns.split(' ').length === 1;
      const b = pl?.getBoundingClientRect();
      const c = carts?.getBoundingClientRect();
      return { one, inCarts: !!pl && carts.contains(pl) && b.bottom <= c.bottom + 0.5 && b.right <= c.right + 0.5, text: pl?.textContent.replace(/\s+/g, ' ').trim(), bar: bar ? { shown: getComputedStyle(bar).display !== 'none', right: bar.getBoundingClientRect().right, text: bar.textContent.replace(/\s+/g, ' ').trim() } : null, sbRight: sb.right, sbTop: sb.top, slotH: slot ? Math.round(slot.height) : null, rem: parseFloat(getComputedStyle(document.documentElement).fontSize), over: document.documentElement.scrollWidth - innerWidth, h: innerHeight };
    });
    check(`${name}: the two lines are inside the carts panel, and say what plays and NEXT with its key`, d.inCarts && /Friday set/.test(d.text) && /Plays through/i.test(d.text) && /5 Salt Road · Rùnach −1:\d\d/.test(d.text) && /Next F8 ?6 Haul Away 3:40/.test(d.text) && d.over <= 1, JSON.stringify(d));
    if (!d.one) check(`${name}: the right column's last cell keeps its 120 px floor`, d.slotH >= 7.5 * d.rem - 1, `${d.slotH} px`);
    check(`${name}: the status bar says the playlist ${d.one ? 'on the one-column desk' : 'only on the one-column desk'}`, d.one ? d.bar?.shown && d.bar.right <= d.sbRight + 0.5 && /Playlist Salt Road −1:\d\d · next F8 Haul Away/.test(d.bar.text) && d.sbTop < d.h : d.bar && !d.bar.shown, JSON.stringify(d.bar));
    check(`${name}: never AUTO, automatic or auto-advance`, !NEVER.test(await words(page)));
    await shot(page, name);
    if (look.theme === 'dark' && !look.text && look.size[0] === 1440) {
      const n = st.sent.length;
      await page.getByTestId('playlist-next').click();
      await sleep(500);
      check('the NEXT line is a control: the same press as F8, with the row it shows', sentSince(st, n)[0]?.body.op === 'playlist_next' && sentSince(st, n)[0].body.expect === st.friday.rows[5].id);
    }
    await ctx.close();
  }
  for (const scene of ['held', 'ended', 'waits']) {
    const { ctx, page } = await open(SCENES[scene](), { tab: 'desk' });
    const t = (await page.locator('[data-panel="desk.playlist"]').innerText()).replace(/\s+/g, ' ');
    check(`the desk's lines when the list is ${scene}`, scene === 'held' ? /Held/i.test(t) && /The desk restarted/.test(t) && (t.match(/held/gi) ?? []).length === 1 : scene === 'ended' ? /Ended/i.test(t) && /The list has ended/.test(t) : /Waits for Next/i.test(t) && /Next F8 ?1 Top of hour ID/i.test(t), t);
    await shot(page, `desk-${scene}-dark-1440x900`);
    await ctx.close();
  }
  {
    const { ctx, page } = await open(new PlaylistStation(), { tab: 'desk' });
    check('with no playlist on the desk the Desk tab draws nothing of it', (await page.locator('[data-panel="desk.playlist"]').count()) === 0 && (await page.locator('.statusbar .plbar').count()) === 0);
    await ctx.close();
  }
});

// ---- 6. the rehearsal studio: the rehearsed show's list on a mark of the rehearsal's own ----
if (run('rehearsal')) await part('rehearsal', async () => {
  /** The Long Lunch is on air; Steeped is being rehearsed, with its Friday set on its desk and the
   *  station's idents on the station's. The live desk therefore plays the station's list. */
  const make = () => {
    const st = new PlaylistStation({ nowMinutes: 13 * 60 + 52, rehearsal: true });
    st.friday.play_through = true;
    st.putOnDesk(st.friday, 3);
    st.putOnDesk(st.lists.find((l) => l.name === 'Station idents'), 2);
    return st;
  };
  const toRehearsal = async (page) => {
    await page.locator('[data-panel="desk.studio"] button').nth(1).click();
    await page.locator('[data-panel="rehearsal.playlist"]').waitFor({ timeout: 15_000 });
    await sleep(600);
  };
  const lines = (page) => page.evaluate(() => {
    const pl = document.querySelector('[data-panel="rehearsal.playlist"]');
    const carts = document.querySelector('[data-panel="rehearsal.carts"]');
    const b = pl?.getBoundingClientRect();
    const c = carts?.getBoundingClientRect();
    return { inCarts: !!pl && carts.contains(pl) && b.bottom <= c.bottom + 0.5 && b.right <= c.right + 0.5, text: (pl?.innerText ?? '').replace(/\s+/g, ' ').trim(), keys: (carts?.querySelector('.plkeys')?.innerText ?? '').replace(/\s+/g, ' ').trim(), live: !!document.querySelector('[data-panel="desk.playlist"]'), over: document.documentElement.scrollWidth - innerWidth };
  });
  const st = make();
  const friday = st.friday;
  const idents = st.lists.find((l) => l.name === 'Station idents');
  const liveMarks = () => JSON.stringify(st.runs.map((r) => [r.show, r.next]));
  const marks0 = liveMarks();
  const { ctx, page } = await open(st, { tab: 'desk' });
  check('on the live desk the two lines are the station’s list, the one F8 plays on air', /Station idents/.test(await page.locator('[data-panel="desk.playlist"]').innerText()));
  await toRehearsal(page);
  let d = await lines(page);
  check('at the rehearsal desk the rehearsed show’s list stands in two lines under its carts, and the live desk’s panel is not drawn', d.inCarts && !d.live && /Friday set/.test(d.text) && d.over <= 1, JSON.stringify(d));
  check('it waits for Next there whatever the list’s setting, in the station’s own sentence', /Waits for Next/i.test(d.text) && /In rehearsal the list waits for Next\./.test(d.text) && !/plays through/i.test(d.text), d.text);
  check('NEXT is the rehearsal’s own mark, with its key', /Next F8 ?3 Low Tide/i.test(d.text), d.text);
  check('the two keys with no button are said, and what a second ⇧F8 does', /F9 stops the track · ⇧F8 cues the next one; again takes every cued cart here out/.test(d.keys), d.keys);
  check('never AUTO, automatic or auto-advance', !NEVER.test(d.text + d.keys));
  await shot(page, 'rehearsal-waits-dark-1440x900');
  let n = st.sent.length;
  await page.keyboard.press('F8');
  await sleep(900);
  let sent = sentSince(st, n);
  check('F8 goes to the rehearsal’s route with the rehearsal’s own mark, and nothing goes to the live desk', sent.length === 1 && sent[0].path === '/api/v1/rehearsal/commands' && sent[0].body.op === 'playlist_next' && sent[0].body.expect === friday.rows[2].id, JSON.stringify(sent));
  d = await lines(page);
  check('the track plays in the rehearsal and the rehearsal’s mark moves down one', /3 Low Tide · Firth Lights −4:1\d/.test(d.text) && /Next F8 ?4 Steeped ident/i.test(d.text), d.text);
  check('the live marks have not moved, and nothing sounds on the live desk', liveMarks() === marks0 && st.sounding.length === 0 && st.playing === null, `${liveMarks()} against ${marks0}`);
  await shot(page, 'rehearsal-playing-dark-1440x900');
  n = st.sent.length;
  await page.keyboard.press('Shift+F8');
  await sleep(600);
  await page.keyboard.press('F9');
  await sleep(600);
  sent = sentSince(st, n);
  check('⇧F8 and F9 go to the rehearsal’s route too', sent.length === 2 && sent.every((x) => x.path === '/api/v1/rehearsal/commands') && sent[0].body.op === 'playlist_cue' && sent[1].body.op === 'playlist_stop', JSON.stringify(sent));
  check('in all of it no request went to the live carts’ route or moved a live list', !st.sent.some((x) => x.path === '/api/v1/carts/commands' || x.path.startsWith('/api/v1/playlists')) && liveMarks() === marks0, JSON.stringify(st.sent.map((x) => x.path)));
  n = st.sent.length;
  await page.getByTestId('playlist-next').click();
  await sleep(700);
  sent = sentSince(st, n);
  check('the NEXT line there is the same press as F8 there', sent.length === 1 && sent[0].path === '/api/v1/rehearsal/commands' && sent[0].body.op === 'playlist_next' && sent[0].body.expect === friday.rows[3].id, JSON.stringify(sent));
  // Back at the live desk the keys are the live desk's again.
  await page.locator('[data-panel="desk.studio"] button').first().click();
  await page.locator('[data-panel="desk.playlist"]').waitFor({ timeout: 10_000 });
  n = st.sent.length;
  await page.keyboard.press('F8');
  await sleep(700);
  sent = sentSince(st, n);
  check('back at the live desk F8 is the live desk’s: the station’s list, its own mark', sent.length === 1 && sent[0].path === '/api/v1/carts/commands' && sent[0].body.expect === idents.rows[1].id, JSON.stringify(sent));
  await ctx.close();
  for (const look of [{ size: [1440, 900], theme: 'light' }, { size: [1440, 900], theme: 'night' }, { size: [1280, 600], theme: 'dark' }, { size: [1440, 900], theme: 'dark', text: 1.2 }]) {
    const st2 = make();
    const { ctx: c2, page: p2 } = await open(st2, { ...look, tab: 'desk' });
    await toRehearsal(p2);
    await p2.keyboard.press('F8');
    await sleep(900);
    const d2 = await lines(p2);
    check(`rehearsal-playing-${tag(look)}: the two lines are inside the rehearsal’s carts panel, and nothing scrolls sideways`, d2.inCarts && d2.over <= 1 && /Low Tide/.test(d2.text) && /Next F8/i.test(d2.text), JSON.stringify(d2));
    await p2.locator('[data-panel="rehearsal.playlist"]').scrollIntoViewIfNeeded();
    await shot(p2, `rehearsal-playing-${tag(look)}`);
    await c2.close();
  }
});

await browser.close();
server.close();
const bad = results.filter((r) => !r.ok);
console.log(`\n${results.length - bad.length} of ${results.length} passed`);
for (const r of bad) console.log('FAILED', r.name, r.detail);
process.exit(bad.length ? 1 : 0);
