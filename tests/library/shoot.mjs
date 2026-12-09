// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
//
// The Library tab and "Publish as a podcast" in the studio app (1.5), in a real browser against
// the stand-in station (station.mjs): the frame with its seventh tab, the list, a track's page,
// adding files (waiting, sending, checking, added, needs details, refused, stopped), listening
// through a ticket, Play between shows, the space in the footer, the refusals of the whole tab,
// and in the episode editor the Podcast panel with its two dialogs.
//
// It checks the screens, not the station: the stand-in answers as the control plane's
// documentation says it does (shapes.mjs checks it against docs/openapi first). Files sent are
// made here: a line of facts and padding, never sound. The main scenes are drawn in Dark, Light
// and Night at 1,440 by 900 (100 % and 120 % text) and at 1,280 by 600, and photographed.
//
//   cd apps/studio && pnpm build
//   PLAYWRIGHT_CORE=/path/to/node_modules/playwright-core OUT=/some/dir node tests/library/shoot.mjs
//   ONLY=frame,looks … node tests/library/shoot.mjs      # some sections only
//
// Playwright is not a dependency of the repository (see tests/m2/drive.mjs). Screenshots go to
// OUT (target/shots-library unless told). `just test-library-screens`. Not in `ci`.
import { createRequire } from 'node:module';
import { createServer } from 'node:http';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { LibraryStation, fake } from './station.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_CORE ?? 'playwright-core');
const here = dirname(fileURLToPath(import.meta.url));
const DIST = process.env.DIST ?? join(here, '..', '..', 'apps', 'studio', 'dist');
const OUT = process.env.OUT ?? join(here, '..', '..', 'target', 'shots-library');
const PORT = Number(process.env.PORT ?? 28151);
const ONLY = process.env.ONLY ? process.env.ONLY.split(',') : null;
const run = (name) => !ONLY || ONLY.includes(name);
const FILES = join(OUT, 'files');
mkdirSync(FILES, { recursive: true });
if (!existsSync(join(DIST, 'index.html'))) throw new Error(`no build at ${DIST}: run \`pnpm build\` in apps/studio first`);

const results = [];
function check(name, ok, detail = '') {
  results.push({ name, ok: !!ok, detail });
  console.log(ok ? 'PASS' : 'FAIL', name, ok ? '' : detail);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const MB = 1024 * 1024;

/** A file for the driver to choose: written once, named as a person would name it. */
function file(name, facts) {
  const p = join(FILES, name);
  writeFileSync(p, fake(facts));
  return p;
}

// ---- the studio's build and the stand-in on one loopback port ----
let station = null;
/** What the server saw of the sound routes and of files that never arrived whole. */
const seen = { audio: [], gaveUp: [] };
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2', '.json': 'application/json' };
const JSONH = { 'content-type': 'application/json' };
/** A file on its way: read at the rate its own first line or the station states, then checked
 *  for as long, then answered. A file given up on the way is kept by nobody. */
function takeFile(req, res, path) {
  const st = station;
  let got = 0;
  let head = null;
  let facts = null;
  let whole = false;
  let gone = false;
  res.on('close', () => {
    if (!res.writableEnded) gone = true;
    if (!whole || gone) seen.gaveUp.push(path);
  });
  req.on('data', (c) => {
    if (!head) {
      head = Buffer.from(c.subarray(0, 512));
      facts = LibraryStation.facts(head);
    }
    got += c.length;
    const rate = facts?.rate ?? st.rate;
    if (rate) {
      req.pause();
      setTimeout(() => req.resume(), (c.length / rate) * 1000);
    }
  });
  req.on('end', () => {
    whole = true;
    setTimeout(() => {
      if (gone || res.destroyed) return;
      const [status, out] = st.early(path, got) ?? st.upload(req.method, path, { head: head ?? Buffer.alloc(0), length: got });
      res.writeHead(status, JSONH).end(JSON.stringify(out));
    }, facts?.check ?? st.checkMs);
  });
}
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
    if (path.startsWith('/api/v1/chat')) return void res.writeHead(503, JSONH).end('{"error":"not in the stand-in"}');
    if (req.method === 'GET' && path.endsWith('/audio')) {
      const sound = station.audio(url.pathname + url.search);
      seen.audio.push({ path: url.pathname + url.search, ok: !!sound, bearer: !!req.headers.authorization });
      if (!sound) return void res.writeHead(403, JSONH).end('{"error":"that ticket is not good"}');
      const m = /^bytes=(\d+)-(\d*)$/.exec(req.headers.range ?? '');
      if (!m) return void res.writeHead(200, { 'content-type': 'audio/wav', 'content-length': sound.length, 'accept-ranges': 'bytes' }).end(sound);
      const from = Math.min(+m[1], sound.length - 1);
      const to = m[2] ? Math.min(+m[2], sound.length - 1) : sound.length - 1;
      return void res.writeHead(206, { 'content-type': 'audio/wav', 'content-length': to - from + 1, 'content-range': `bytes ${from}-${to}/${sound.length}`, 'accept-ranges': 'bytes' }).end(sound.subarray(from, to + 1));
    }
    if (req.method === 'PUT' && (path === '/api/v1/library/tracks' || /\/podcast(\/opus)?$/.test(path))) return void takeFile(req, res, url.pathname + url.search);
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
      res.writeHead(status, JSONH).end(JSON.stringify(out));
    });
  }
  const f = join(DIST, path === '/' ? 'index.html' : path);
  if (!f.startsWith(DIST) || !existsSync(f)) return void res.writeHead(404).end();
  res.writeHead(200, { 'content-type': TYPES[extname(f)] ?? 'application/octet-stream' }).end(readFileSync(f));
});
await new Promise((r) => server.listen(PORT, '127.0.0.1', r));
const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROMIUM, args: ['--autoplay-policy=no-user-gesture-required'] });

const TAB_KEY = { desk: 'Control+1', carts: 'Control+3', schedule: 'Control+5', library: 'Control+7' };
const READY = { desk: '[data-panel="desk.stage"]', carts: '[data-panel="carts.wall"]', schedule: '[data-panel="calendar.toolbar"]', library: '[data-panel="library.list"], [data-panel="library.unready"]' };
/** A window on a station, on a tab. `runs`: the clock goes on from the station's time (a file's
 *  time left needs it); otherwise it stands still, so a date drawn is the same in every run. */
async function open(st, { size = [1440, 900], theme = 'dark', text = 1, tab = 'library', runs = false } = {}) {
  station = st;
  const ctx = await browser.newContext({ viewport: { width: size[0], height: size[1] }, deviceScaleFactor: 1, timezoneId: 'Europe/London' });
  await ctx.addInitScript(([t, z]) => {
    try {
      localStorage.setItem('weavesignal.theme', t);
      localStorage.setItem('weavesignal.zoom', String(z));
    } catch {}
  }, [theme, text]);
  const page = await ctx.newPage();
  if (runs) await page.clock.install({ time: new Date(st.now * 1000) });
  else await page.clock.setFixedTime(new Date(st.now * 1000));
  page.on('pageerror', (e) => check('no page errors', false, e.message));
  await page.goto(`http://127.0.0.1:${PORT}/`);
  await page.locator('[data-panel="studio.frame"] .link[data-link="live"]').waitFor({ timeout: 15_000 });
  if (st.me().role === 'presenter') await page.getByRole('button', { name: 'Skip for now' }).click({ timeout: 1500 }).catch(() => {});
  if (tab) {
    await page.keyboard.press(TAB_KEY[tab]);
    await page.locator(READY[tab]).first().waitFor({ timeout: 15_000 });
  }
  await sleep(600);
  return { ctx, page };
}
const tag = ({ size = [1440, 900], theme = 'dark', text = 1 } = {}) => `${theme}-${size[0]}x${size[1]}${text === 1 ? '' : `-text${Math.round(text * 100)}`}`;
const shot = async (page, name) => {
  await sleep(250);
  await page.screenshot({ path: join(OUT, `${name}.png`) });
};
const panel = (page, name) => page.locator(`[data-panel="${name}"]`);
const words = (loc) => loc.evaluate((el) => el.innerText.replace(/\s+/g, ' ').trim());
const callsSince = (st, n, method, re) => st.calls.slice(n).filter((c) => c.method === method && re.test(c.path));
/** Nothing is wider than the window, and no panel of the tab reaches outside it. */
async function fits(page, what) {
  const r = await page.evaluate(() => {
    const W = innerWidth;
    const wide = document.documentElement.scrollWidth > W + 1;
    const out = [...document.querySelectorAll('[data-surface="library"] [data-panel], dialog[open][data-panel], [data-panel="calendar.episode-publish"]')]
      .map((el) => [el.getAttribute('data-panel'), el.getBoundingClientRect()])
      .filter(([, b]) => b.width > 0 && (b.left < -1 || b.right > W + 1))
      .map(([n]) => n);
    // A line of the toolbar or a panel's head that is cut short.
    const cut = [...document.querySelectorAll('[data-surface="library"] .toolbar, [data-surface="library"] .ph, [data-surface="library"] footer.space')].filter((el) => el.scrollWidth > el.clientWidth + 1).map((el) => el.className);
    // The list's column and the side column never lie over each other: side by side their
    // boxes do not meet, and one above the other (a narrow window, where neither scrolls by
    // itself) neither holds more than its own box, which would lie under the next.
    const cols = ['.main', '.side'].map((q) => document.querySelector(`div.library[data-surface="library"] ${q}`)).filter(Boolean);
    const [m, sd] = cols.map((el) => el.getBoundingClientRect());
    const shared = m && sd ? Math.round(Math.max(0, Math.min(m.right, sd.right) - Math.max(m.left, sd.left)) * Math.max(0, Math.min(m.bottom, sd.bottom) - Math.max(m.top, sd.top))) : 0;
    const spilt = cols.filter((el) => getComputedStyle(el).overflowY === 'visible' && el.scrollHeight > el.clientHeight + 1).map((el) => `${el.className} holds ${el.scrollHeight} px in ${el.clientHeight}`);
    const over = shared >= 4 ? [`${shared} px² shared`, ...spilt] : spilt;
    return { wide, out, cut, over };
  });
  check(`${what}: nothing is wider than the window or cut short`, !r.wide && !r.out.length && !r.cut.length, JSON.stringify(r));
  check(`${what}: the list and the side column do not lie over each other`, r.over.length === 0, r.over.join('; '));
}
/** One part of the run: a failure in it is one FAIL, and the run goes on. */
async function part(name, fn) {
  try {
    await fn();
  } catch (e) {
    // What the window looked like where it stopped, and what held the keyboard.
    let where = '';
    for (const c of browser.contexts())
      for (const p of c.pages()) {
        await p.screenshot({ path: join(OUT, `stopped-${name}.png`) }).catch(() => {});
        where = await p.evaluate(() => `focus on ${document.activeElement?.tagName}.${document.activeElement?.className}; dialogs open: ${[...document.querySelectorAll('dialog[open]')].map((d) => d.getAttribute('data-panel') ?? d.className).join(', ') || 'none'}`).catch(() => '');
      }
    check(`${name}: ran to its end`, false, `${String(e?.message ?? e).split('\n').slice(0, 4).join(' | ')} (${where})`);
    for (const c of browser.contexts()) await c.close().catch(() => {});
  }
}

const LOOKS = [
  { theme: 'dark' },
  { theme: 'light' },
  { theme: 'night' },
  { theme: 'dark', text: 1.2 },
  { theme: 'light', text: 1.2 },
  { theme: 'dark', size: [1280, 600] },
  { theme: 'light', size: [1280, 600], text: 1.2 },
];
const TWO = [{ theme: 'dark' }, { theme: 'light' }];

// The files a driver adds.
const F = {
  harbour: file('harbour-road-single.flac', { bytes: 3 * MB, tags: { title: 'Harbour Road, the single', artist: 'Firth Lights', album: 'Low Water' }, seconds: 252, lufs: -9.8 }),
  lowTide: file('low-tide-live.flac', { bytes: 3 * MB, tags: { title: 'Low Tide, live', artist: 'Firth Lights' }, seconds: 228, lufs: -11.2 }),
  untitled: file('untitled take 3.wav', { bytes: 2 * MB, tags: {}, seconds: 185, lufs: -14 }),
  allNight: file('all-night-set.wav', { bytes: 3 * MB, tags: { title: 'All night set', artist: 'Rùnach' }, seconds: 5 * 3600 }),
  // Slow enough to be seen on its way: about 1.2 MB a second.
  haul: file('haul-away-live.flac', { bytes: 38 * MB, tags: { title: 'Haul Away, live', artist: 'Leith Shanty Collective' }, seconds: 220, lufs: -12.6, rate: 1.2 * MB }),
  ferry: file('the-ferry-reel-live.flac', { bytes: 3 * MB, tags: { title: 'The Ferry Reel, live', artist: 'Rùnach' }, seconds: 266, lufs: -18.4 }),
  salt: file('salt-and-slate-live.flac', { bytes: 3 * MB, tags: { title: 'Salt and Slate, live', artist: 'Rùnach' }, seconds: 221, lufs: -17.1 }),
  checked: file('hogmanay-ceilidh-full-set.flac', { bytes: 3 * MB, tags: { title: 'Hogmanay ceilidh, the full set', artist: 'Rùnach' }, seconds: 2400, lufs: -15, check: 60_000 }),
  pdf: file('running-order.pdf', { bytes: 1 * MB, as: 'pdf' }),
  big: file('the-whole-night.wav', { bytes: 6 * MB, tags: { title: 'The whole night', artist: 'Rùnach' }, seconds: 300 }),
  episode: file('snk-s3e14-final.mp3', { bytes: 30 * MB, as: 'mp3', seconds: 7080, rate: 4 * MB }),
  episodeSlow: file('snk-s3e14-final-slow.mp3', { bytes: 30 * MB, as: 'mp3', seconds: 7080, rate: 1 * MB }),
  episodeQuick: file('snk-s3e14-recut.mp3', { bytes: 4 * MB, as: 'mp3', seconds: 7000 }),
  opus: file('snk-s3e14-final.opus', { bytes: 4 * MB, as: 'opus', seconds: 7080 }),
  wav: file('snk-s3e14-master.wav', { bytes: 5 * MB, as: 'wav', seconds: 7080 }),
  m4a: file('snk-s3e14-final.m4a', { bytes: 5 * MB, as: 'm4a', seconds: 7080 }),
  long: file('snk-s3e14-uncut.mp3', { bytes: 4 * MB, as: 'mp3', seconds: 4 * 3600 }),
};
const chooseTracks = async (page, files) => {
  await page.locator('[data-panel="library.toolbar"] input[type="file"]').setInputFiles(files);
};
/** The list with the newest first: the tracks added four days ago lead. */
async function newestFirst(page) {
  const list = panel(page, 'library.list');
  const added = list.locator('thead .sort', { hasText: 'Added' });
  // At larger text the list gives up its Added column (the design note, section on text size):
  // there the newest track is found by its name.
  if (await added.isVisible()) await added.click();
  else await list.getByRole('searchbox').or(list.locator('input[type="search"], input[type="text"]')).first().fill('Harbour Road');
  await list.locator('tbody tr').first().locator('.rowbtn', { hasText: /^Harbour Road/ }).waitFor({ timeout: 8000 });
  await sleep(200);
}
const rowOf = (page, name) => panel(page, 'library.upload').locator('ul.rows > li', { hasText: name });
const chipOf = async (page, name) => (await rowOf(page, name).locator('.state').first().innerText()).trim();

// ---- 1. the frame: seven tabs in one row at 1,440 px (lane C's first risk) ----
if (run('frame'))
  await part('frame', async () => {
    const frame = (page) =>
      page.evaluate(() => {
        const f = document.querySelector('[data-panel="studio.frame"]');
        const tabs = [...f.querySelectorAll('nav.tabs .tab')];
        const tops = new Set(tabs.map((t) => Math.round(t.getBoundingClientRect().top)));
        const kids = [...f.children].filter((el) => !el.matches('.spacer, [role=tooltip], dialog') && el.getBoundingClientRect().width > 0);
        // Rows of controls: their middles, a new row wherever one is more than 12 px under the last.
        const mids = kids.map((el) => el.getBoundingClientRect().top + el.getBoundingClientRect().height / 2).sort((a, b) => a - b);
        const rows = mids.filter((y, i) => i === 0 || y - mids[i - 1] > 12).length;
        const ver = f.querySelector('[data-testid="app-version"]');
        const z = parseFloat(getComputedStyle(document.documentElement).fontSize) / 16;
        return {
          height: Math.round(f.getBoundingClientRect().height),
          z,
          labels: tabs.map((t) => t.childNodes[0]?.textContent?.trim() ?? ''),
          tabRows: tops.size,
          rows,
          cut: tabs.filter((t) => t.scrollWidth > t.clientWidth + 1).length,
          right: Math.round(Math.max(...kids.map((el) => el.getBoundingClientRect().right))),
          version: ver ? Math.round(ver.getBoundingClientRect().width) : 0,
          spare: Math.round(f.querySelector('.spacer')?.getBoundingClientRect().width ?? 0),
        };
      });
    const oneRow = (m) => m.height <= 44 * m.z + 1 && m.tabRows === 1 && m.rows === 1;
    for (const role of ['admin', 'producer', 'presenter', 'screener']) {
      for (const look of [{ theme: 'dark' }, { theme: 'light' }, { theme: 'night' }, { theme: 'dark', text: 1.2 }, { theme: 'light', text: 1.2 }, { theme: 'night', text: 1.2 }]) {
        const st = new LibraryStation({ role });
        const { ctx, page } = await open(st, { ...look, tab: role === 'screener' ? 'desk' : 'library' });
        const m = await frame(page);
        const t = `${role}, ${tag(look)}`;
        console.log(`MEASURED frame ${t}: ${JSON.stringify(m)}`);
        if (role === 'screener') check(`${t}: a screener has no Library tab`, !m.labels.includes('Library'), m.labels.join(' '));
        else check(`${t}: Library is the last tab before Settings`, m.labels.at(-2) === 'Library' && m.labels.at(-1) === 'Settings', m.labels.join(' '));
        if (role === 'admin' || role === 'producer') {
          check(`${t}: seven in the frame's row of tabs: Desk, Screener, Carts, Schedule, Keys, Library and Settings`, m.labels.join(' ') === 'Desk Screener Carts Schedule Keys Library Settings', m.labels.join(' '));
          // The app's version takes only spare room: at rest there is room for it.
          if (!look.text) check(`${t}: the app's version is still drawn in the spare room`, m.version > 0, JSON.stringify(m));
        }
        check(`${t}: no tab's word is cut short, and nothing is past the window's edge`, m.cut === 0 && m.right <= 1440, JSON.stringify(m));
        // At the text size the app opens with the frame is one row; at 120 % it took a second
        // row before the seventh tab too (tests/hosts/shoot-frame.mjs), and the tabs stay together.
        if (!look.text) check(`${t}: the frame is one row`, oneRow(m), JSON.stringify(m));
        else check(`${t}: at 120 % the tabs stay in one row of their own, and the frame is at most two`, m.tabRows === 1 && m.rows <= 2, JSON.stringify(m));
        if (role === 'admin' && !look.text) {
          await shot(page, `frame-${role}-${tag(look)}`);
          if (look.theme === 'dark') {
            // Without the economies that now start at 1,500 px (as the frame was), it does not fit.
            await page.addStyleTag({ content: '.frame { column-gap: var(--s-3) !important; } .frame .tab { gap: var(--s-2) !important; } .frame .seg button { padding: 0 var(--s-3) !important; }' });
            await sleep(200);
            const was = await frame(page);
            console.log(`MEASURED frame ${t}, without the economies: ${JSON.stringify(was)}`);
            check(`${t}: with the frame's spacing as it was at this width, seven tabs do not fit one row`, was.height > 44 * was.z + 1 && was.rows > 1, JSON.stringify(was));
          }
        }
        await ctx.close();
      }
    }
    // The fullest frames: a preparing window, and files on their way counted on the tab.
    for (const role of ['admin', 'producer']) {
      for (const look of [{ theme: 'dark' }, { theme: 'light' }, { theme: 'night' }]) {
        const st = new LibraryStation({ role, preparing: true });
        const { ctx, page } = await open(st, look);
        const m = await frame(page);
        console.log(`MEASURED frame ${role} preparing, ${tag(look)}: ${JSON.stringify(m)}`);
        check(`${role} preparing, ${tag(look)}: the frame is one row`, oneRow(m), JSON.stringify(m));
        if (look.theme === 'dark') await shot(page, `frame-${role}-preparing-${tag(look)}`);
        await ctx.close();
      }
      const st = new LibraryStation({ role });
      const { ctx, page } = await open(st, { runs: true });
      await chooseTracks(page, [F.haul, F.ferry, F.salt]);
      await rowOf(page, 'haul-away-live.flac').locator('[role="progressbar"]').waitFor({ timeout: 10_000 });
      await page.keyboard.press('Control+1');
      await panel(page, 'desk.stage').waitFor();
      await sleep(400);
      const lib = page.locator('nav.tabs .tab', { hasText: 'Library' });
      const m = await frame(page);
      console.log(`MEASURED frame ${role} with three files going: ${JSON.stringify(m)}`);
      check(`${role}: files on their way are counted on the Library tab from another tab, in figures and in words`, (await lib.locator('.count').innerText()) === '3' && (await lib.locator('.sr-only').last().evaluate((e) => e.textContent)) === ', 3 files still going to the station', await words(lib));
      check(`${role}: with the count the frame is still one row`, oneRow(m), JSON.stringify(m));
      await shot(page, `frame-${role}-count`);
      // Leaving the tab stopped nothing.
      await page.keyboard.press('Control+7');
      check(`${role}: back on the tab the file is still on its way`, (await chipOf(page, 'haul-away-live.flac')) === 'SENDING');
      await panel(page, 'library.upload').getByRole('button', { name: 'Stop all…' }).click();
      await panel(page, 'library.upload').getByRole('button', { name: 'Stop them' }).click();
      await sleep(300);
      await ctx.close();
    }
    // The smallest window: the frame may take a second row; nothing is lost from it.
    for (const role of ['admin']) {
      const st = new LibraryStation({ role });
      const { ctx, page } = await open(st, { size: [1280, 600] });
      const m = await frame(page);
      console.log(`MEASURED frame ${role} at 1,280: ${JSON.stringify(m)}`);
      check(`${role} at 1,280 px: every tab is drawn whole, in one row of tabs, inside the window`, m.cut === 0 && m.tabRows === 1 && m.right <= 1280 && m.labels.length === 7 && m.rows <= 2, JSON.stringify(m));
      await shot(page, `frame-${role}-dark-1280x600`);
      await ctx.close();
    }
    // Wider than 1,440 px: the frame's spacing changes at 1,400, 1,500, 1,600 and 1,800 px, and
    // with the spacing of 1.4 seven tabs took two rows from 1,601 to about 1,730 px. One row on
    // each side of every change, live and preparing; live, the version is drawn at each.
    for (const role of ['admin', 'producer'])
      for (const preparing of [false, true])
        for (const w of [1501, 1600, 1601, 1700, 1800, 1801]) {
          const st = new LibraryStation({ role, preparing });
          const { ctx, page } = await open(st, { size: [w, 900] });
          const m = await frame(page);
          const t = `${role}${preparing ? ' preparing' : ''} at ${w} px`;
          console.log(`MEASURED frame ${t}: ${JSON.stringify(m)}`);
          // A preparing window's control takes about 37 px: just above 1,600 px, where the frame's
          // other controls widen, a producer's has 47 px left and the version (56) gives way.
          check(`${t}: seven tabs and the frame is one row${preparing ? '' : ', with the version drawn'}`, oneRow(m) && m.labels.length === 7 && m.cut === 0 && (preparing || m.version > 0), JSON.stringify(m));
          if (role === 'admin' && preparing && (w === 1601 || w === 1801)) await shot(page, `frame-admin-preparing-${w}`);
          await ctx.close();
        }
    // A presenter's frame, with the Library tab and without Keys, on each side of its own changes.
    for (const w of [1301, 1400, 1401, 1500, 1501])
      for (const preparing of [false, true]) {
        const st = new LibraryStation({ role: 'presenter', preparing });
        const { ctx, page } = await open(st, { size: [w, 900] });
        const m = await frame(page);
        const t = `presenter${preparing ? ' preparing' : ''} at ${w} px`;
        console.log(`MEASURED frame ${t}: ${JSON.stringify(m)}`);
        check(`${t}: the frame is one row`, oneRow(m) && m.cut === 0, JSON.stringify(m));
        await ctx.close();
      }
    // A screener's ⌃7 says why nothing opened.
    {
      const st = new LibraryStation({ role: 'screener' });
      const { ctx, page } = await open(st, { tab: 'desk' });
      await page.keyboard.press('Control+7');
      await sleep(400);
      const said = await page.locator('[role="status"], [role="alert"]').evaluateAll((els) => els.map((e) => e.textContent).join(' '));
      check('a screener’s ⌃7 opens nothing and says the Library is not theirs', (await panel(page, 'desk.stage').count()) === 1 && (await page.locator('[data-surface="library"]').count()) === 0 && said.includes('The Library is for presenters, producers and admins'), said.slice(0, 200));
      await ctx.close();
    }
  });

// ---- 2. the tab as drawn ----
if (run('looks'))
  await part('looks', async () => {
    for (const look of LOOKS) {
      const t = tag(look);
      // A producer's list at rest, Play between shows read.
      {
        const st = new LibraryStation({ role: 'producer' });
        const { ctx, page } = await open(st, look);
        if (look.theme === 'dark' && !look.text && !look.size) {
          const head = await words(panel(page, 'library.list').locator('.ph'));
          check('the list says how much there is: 1,204 tracks, the first 200 shown, their length together and how many are off', /1,204 tracks, the first 200 shown · \d+ h \d+ min · 6 switched off/.test(head), head);
          const first = await words(panel(page, 'library.list').locator('tbody tr').first());
          check('a row says title, artist, category, length, loudness and what the station does about it, when and by whom', /^After Hours Low Water Firth Lights late not played between shows 7:44 −20\.2 LUFS played 4\.2 dB louder 9 Nov 2026 by Shona Campbell On$/.test(first), first);
          const foot = await words(panel(page, 'library.space'));
          check('the footer says the library’s size and the free space, in the station’s figures', /^Library: 1,204 tracks, [\d.]+ GB 46\.2 GB free of 80 GB where the station keeps its sound$/.test(foot), foot);
          const pb = await words(panel(page, 'library.play-between'));
          check('a producer reads Play between shows: each category, played or not, and whose it is to change', pb.includes('music played') && pb.includes('late not played') && pb.includes('An admin chooses what plays between shows.') && (await panel(page, 'library.play-between').locator('input').count()) === 0, pb);
          check('Add tracks… is the one primary button, with its key', (await words(panel(page, 'library.toolbar').locator('.btn.primary'))) === 'Add tracks… N' && (await page.locator('[data-surface="library"] .btn.primary').count()) === 1);
        }
        await fits(page, `the list, ${t}`);
        await shot(page, `list-producer-${t}`);
        // A track's page, with the newest first: the twelve the design note draws.
        await newestFirst(page);
        await shot(page, `list-newest-${t}`);
        await panel(page, 'library.list').locator('tbody tr .rowbtn', { hasText: /^Harbour Road$/ }).click();
        await panel(page, 'library.track').waitFor();
        await sleep(300);
        await fits(page, `a track's page, ${t}`);
        await shot(page, `track-producer-${t}`);
        if (look.theme === 'dark' && !look.text && !look.size) {
          const pg = await words(panel(page, 'library.track'));
          check('a track’s page says the facts as the station has them', pg.includes('−9.8 LUFS as it came in; the station plays it 6.2 dB quieter to meet its −16.0 LUFS') && pg.includes('3 times in the next 24 hours') && pg.includes('by Shona Campbell') && pg.includes('Plays on this computer only. Listeners never hear it.'), pg);
        }
        // Delete track…
        await panel(page, 'library.track').getByRole('button', { name: 'Delete track…' }).click();
        await panel(page, 'library.delete').waitFor();
        await fits(page, `the delete question, ${t}`);
        await shot(page, `delete-${t}`);
        if (look.theme === 'dark' && !look.text && !look.size) {
          const d = await words(panel(page, 'library.delete'));
          check('the delete question names the track, what is planned and the gentler way, and the safe answer has the focus', d.startsWith('Delete Harbour Road by Firth Lights?') && d.includes('It is planned 3 times in the next 24 hours') && d.includes('switch it off instead') && (await page.evaluate(() => document.activeElement?.textContent)) === 'Keep it', d);
        }
        await page.keyboard.press('Escape');
        await ctx.close();
      }
      // An admin: the tick boxes.
      {
        const st = new LibraryStation({ role: 'admin' });
        const { ctx, page } = await open(st, look);
        await fits(page, `an admin's tab, ${t}`);
        await shot(page, `list-admin-${t}`);
        await ctx.close();
      }
      // Files being added, in every state at once.
      {
        const st = new LibraryStation({ role: 'producer' });
        const { ctx, page } = await open(st, { ...look, runs: true });
        await page.keyboard.press('KeyN');
        await panel(page, 'library.upload').waitFor();
        if (look.theme === 'dark' && !look.text && !look.size) {
          const w = await words(panel(page, 'library.upload'));
          check('N opens Adding tracks, which says what the station takes in its own figures, and what a track is not; the focus is on Choose files…', w.includes('Choose files…') && w.includes('up to 3 hours and 700 MB each') && w.includes('A cart is added on the Carts tab') && (await page.evaluate(() => document.activeElement?.textContent)) === 'Choose files…', w);
          await shot(page, `upload-choose-${t}`);
        }
        await chooseTracks(page, [F.harbour, F.lowTide, F.untitled, F.allNight, F.haul, F.ferry, F.salt]);
        await rowOf(page, 'haul-away-live.flac').locator('[role="progressbar"]').waitFor({ timeout: 20_000 });
        await page.waitForFunction(() => Number(document.querySelector('[data-panel="library.upload"] [role="progressbar"]')?.getAttribute('aria-valuenow')) >= 15, null, { timeout: 30_000 });
        await fits(page, `files being added, ${t}`);
        await shot(page, `upload-states-${t}`);
        if (look.theme === 'dark' && !look.text && !look.size) {
          const chips = (await panel(page, 'library.upload').locator('ul.rows > li .state').allInnerTexts()).map((c) => c.trim()).join(', ');
          const added = await words(panel(page, 'library.upload').locator('ul.rows > li').first());
          check('each file has its state in a word, in the order they were chosen: added, needs details, refused, sending, waiting', added.startsWith('ADDED Harbour Road, the single · Firth Lights 4:12 · −9.8 LUFS, played 6.2 dB quieter') && chips === 'ADDED, ADDED, NEEDS DETAILS, REFUSED, SENDING, WAITING, WAITING', `${added} | ${chips}`);
          const head = await words(panel(page, 'library.upload').locator('.ph'));
          check('the head counts them', head.includes('2 of 7 added · 1 needs details · 1 refused'), head);
          check('a file refused for its length says the station’s limit', (await words(rowOf(page, 'all-night-set.wav'))).includes('Too long. This station takes tracks up to 3 hours.'), await words(rowOf(page, 'all-night-set.wav')));
          const sending = await words(rowOf(page, 'haul-away-live.flac'));
          check('a file on its way says how far it has got, and Stop is on its row', /\d+(\.\d)? of 38 MB/.test(sending) && (await rowOf(page, 'haul-away-live.flac').getByRole('button', { name: 'Stop sending haul-away-live.flac' }).count()) === 1, sending);
          const det = await words(rowOf(page, 'untitled take 3.wav'));
          check('a file with no tags offers its name as the title, to be checked', det.includes('No title or artist in the file’s tags.') && det.includes('from the file’s name: check it') && (await rowOf(page, 'untitled take 3.wav').getByRole('textbox', { name: 'Title', exact: true }).inputValue()) === 'untitled take 3', det);
        }
        await panel(page, 'library.upload').getByRole('button', { name: 'Stop all…' }).click();
        await sleep(200);
        await shot(page, `upload-stop-all-${t}`);
        await panel(page, 'library.upload').getByRole('button', { name: 'Stop them' }).click();
        await sleep(400);
        await shot(page, `upload-stopped-${t}`);
        await ctx.close();
      }
    }
    for (const look of TWO) {
      const t = tag(look);
      const draw = async (name, o, after) => {
        const st = new LibraryStation(o);
        const { ctx, page } = await open(st, look);
        if (after) await after(page, st);
        await fits(page, `${name}, ${t}`);
        await shot(page, `${name}-${t}`);
        await ctx.close();
      };
      await draw('presenter-track', { role: 'presenter' }, async (page) => {
        await newestFirst(page);
        await panel(page, 'library.list').locator('tbody tr .rowbtn', { hasText: /^Harbour Road$/ }).click();
        await panel(page, 'library.track').waitFor();
        if (look.theme === 'dark') {
          const all = await words(page.locator('div.library[data-surface="library"]'));
          check('a presenter looks and listens: no Add tracks…, no form, no Delete, and nothing greyed out', all.includes('You can look and listen. A producer or an admin adds and changes tracks.') && !all.includes('Add tracks…') && !all.includes('Delete track…') && (await page.locator('[data-surface="library"] form, [data-surface="library"] button[aria-disabled="true"], [data-surface="library"] button:disabled').count()) === 0, all.slice(0, 300));
        }
      });
      await draw('space-low', { role: 'producer', space: 'low' }, async (page) => {
        if (look.theme === 'dark') check('little space: SPACE LOW, and the figure the station refuses below', (await words(panel(page, 'library.space'))).includes('SPACE LOW 6.1 GB free of 80 GB. The station refuses uploads below 2 GB.'), await words(panel(page, 'library.space')));
      });
      await draw('space-none', { role: 'producer', space: 'full' }, async (page) => {
        await page.keyboard.press('KeyN');
        await panel(page, 'library.upload').waitFor();
        if (look.theme === 'dark') {
          const w = await words(panel(page, 'library.upload'));
          check('no room: Add tracks… says why and what frees space, and offers no chooser', w.includes('1.6 GB is free, and the station keeps 2 GB spare') && !w.includes('Choose files…') && (await words(panel(page, 'library.space'))).includes('NO ROOM'), w);
        }
      });
      await draw('space-unknown', { role: 'producer', space: 'unknown' }, async (page) => {
        if (look.theme === 'dark') check('a station that did not say its space: the footer says so and makes up no figure', (await words(panel(page, 'library.space'))).endsWith('The station did not say how much space is free.'), await words(panel(page, 'library.space')));
      });
      await draw('empty', { role: 'producer', library: 'empty' }, async (page) => {
        if (look.theme === 'dark') {
          const w = await words(page.locator('div.library[data-surface="library"]'));
          check('an empty library says what it is for, what to do, and what it is not', w.includes('No tracks yet.') && w.includes('what automation plays when no show is on air') && w.includes('carts, on the Carts tab') && w.includes('Add tracks first.'), w);
        }
      });
      await draw('empty-presenter', { role: 'presenter', library: 'empty' });
      await draw('older', { role: 'producer', library: 'older' }, async (page) => {
        if (look.theme === 'dark') check('a station before 1.5: the tab says which version it runs', (await words(panel(page, 'library.unready'))).includes('The Library came with WeaveSignal 1.5, and this station runs 1.4.0.'), await words(panel(page, 'library.unready')));
      });
      await draw('not-set-up', { role: 'admin', library: 'not-set-up' }, async (page) => {
        if (look.theme === 'dark') check('a library that is not set up: said, with the station’s own sentence', (await words(panel(page, 'library.unready'))).includes('playout is not configured: no library directory'), await words(panel(page, 'library.unready')));
      });
      await draw('refused', { role: 'admin', library: 'refused' });
      await draw('api-clocks', { role: 'admin', clocks: 'api' }, async (page) => {
        const pb = panel(page, 'library.play-between');
        await pb.getByRole('button', { name: 'Replace the default clock…' }).click();
        if (look.theme === 'dark') {
          const w = await words(pb);
          check('clocks set through the API: the panel says so and asks before it replaces the default', w.includes('Day is the default clock, one of 3.') && w.includes('Replace Day as the default clock?') && (await pb.locator('input[type="checkbox"]').count()) === 0 && (await page.evaluate(() => document.activeElement?.textContent)) === 'Keep the clocks', w);
        }
      });
      await draw('no-clocks', { role: 'admin', clocks: 'none' }, async (page) => {
        if (look.theme === 'dark') check('nothing ticked: the panel says what the station then plays', (await panel(page, 'library.play-between').locator('.warnline').count()) === 1, await words(panel(page, 'library.play-between')));
      });
      await draw('preparing-track', { role: 'producer', preparing: true }, async (page) => {
        await newestFirst(page);
        await panel(page, 'library.list').locator('tbody tr .rowbtn', { hasText: /^Harbour Road$/ }).click();
        await panel(page, 'library.track').waitFor();
        if (look.theme === 'dark') {
          const w = await words(panel(page, 'library.track'));
          check('a preparing window: the words can be changed, what plays cannot, and the page says why', w.includes('This window is preparing. Switch to Live to change what plays.') && (await panel(page, 'library.track').locator('.onoff button[aria-disabled="true"]').count()) === 2 && (await panel(page, 'library.track').getByLabel('Title').isEditable()), w);
        }
      });
    }
  });

// ---- 3. the tab at work ----
if (run('works'))
  await part('works', async () => {
    // -- the list: search, filters, sort, more, the keys --
    {
      const st = new LibraryStation({ role: 'producer' });
      const { ctx, page } = await open(st);
      const list = panel(page, 'library.list');
      const rows = () => list.locator('tbody tr').count();
      check('the list shows the first 200', (await rows()) === 200);
      let n = st.calls.length;
      await list.getByRole('button', { name: /^Show more/ }).click();
      await page.waitForFunction(() => document.querySelectorAll('[data-panel="library.list"] tbody tr').length === 400);
      check('Show more asks the station for the next 200', callsSince(st, n, 'GET', /library\/tracks\?.*offset=200/).length === 1 && (await rows()) === 400);
      n = st.calls.length;
      await page.keyboard.press('Slash');
      check('/ puts the caret in the search', (await page.evaluate(() => document.activeElement?.getAttribute('type'))) === 'search');
      await page.keyboard.type('harbour road');
      await page.waitForFunction(() => document.querySelectorAll('[data-panel="library.list"] tbody tr').length <= 3, null, { timeout: 5000 });
      const head = await words(list.locator('.ph'));
      check('a search is the station’s, and the head says how many match', callsSince(st, n, 'GET', /library\/tracks\?q=harbour\+road/).length >= 1 && head.includes('2 of 1,204 tracks') && (await rows()) === 2, head);
      check('typing N in the search adds no file dialog', (await panel(page, 'library.upload').count()) === 0);
      await shot(page, 'works-search');
      await list.getByRole('button', { name: 'Clear the filter' }).click();
      await page.waitForFunction(() => document.querySelectorAll('[data-panel="library.list"] tbody tr').length === 200);
      n = st.calls.length;
      await list.getByLabel('Playing').selectOption('off');
      await page.waitForFunction(() => document.querySelectorAll('[data-panel="library.list"] tbody tr').length === 6);
      check('a filter is sent to the station: the six switched off', callsSince(st, n, 'GET', /library\/tracks\?playing=off/).length === 1 && (await list.locator('tbody tr.off').count()) === 6 && (await words(list.locator('tbody tr').first())).includes('Switched off OFF'), await words(list.locator('tbody tr').first()));
      await shot(page, 'works-switched-off');
      await list.getByRole('button', { name: 'Clear the filter' }).click();
      await page.waitForFunction(() => document.querySelectorAll('[data-panel="library.list"] tbody tr').length === 200);
      n = st.calls.length;
      await list.locator('thead .sort', { hasText: 'Added' }).click();
      await sleep(500);
      check('a column’s head sorts, at the station, and says which way', callsSince(st, n, 'GET', /library\/tracks\?sort=added/).length === 1 && (await list.locator('thead th[aria-sort]').count()) === 1 && /added/i.test(await list.locator('thead th[aria-sort="descending"]').innerText()), await list.locator('thead th[aria-sort]').first().getAttribute('aria-sort'));
      check('newest first: the tracks added four days ago lead', /Harbour Road|Low Tide/.test(await words(list.locator('tbody tr').first())), await words(list.locator('tbody tr').first()));
      // The keys: the arrows move a row, ⏎ opens it, Space listens, Esc closes.
      await list.locator('.table-wrap').focus();
      await page.keyboard.press('ArrowDown');
      await page.keyboard.press('ArrowDown');
      await page.keyboard.press('ArrowUp');
      const at = await list.locator('tbody tr.at').evaluate((el) => [...el.parentElement.children].indexOf(el));
      check('the arrows move a row', at === 1, `row ${at}`);
      const title = await list.locator('tbody tr.at .rowbtn').innerText();
      await page.keyboard.press('Enter');
      await panel(page, 'library.track').waitFor();
      check('⏎ opens the row’s page', (await panel(page, 'library.track').locator('h2').innerText()) === title);
      n = st.calls.length;
      const before = seen.audio.length;
      await list.locator('.table-wrap').focus();
      await page.keyboard.press('Space');
      await list.locator('tbody tr.at .hear[data-sounding="true"]').waitFor({ timeout: 8000 });
      for (let i = 0; i < 25 && seen.audio.length === before; i += 1) await sleep(200);
      const got = seen.audio.slice(before);
      check('Space listens: a ticket is asked for, and the sound is fetched with the ticket and no bearer', callsSince(st, n, 'POST', /library\/tracks\/[^/]+\/listen$/).length === 1 && got.length >= 1 && got.every((a) => a.ok && !a.bearer && a.path.includes('ticket=')), JSON.stringify(got));
      check('the button then says Pause, with the track’s name', (await list.locator('tbody tr.at .hear').getAttribute('aria-label')) === `Pause ${title}`);
      await shot(page, 'works-listening');
      // Another track's Listen stops this one: one sound at a time.
      await list.locator('tbody tr').nth(4).locator('.hear').click();
      await list.locator('tbody tr').nth(4).locator('.hear[data-sounding="true"]').waitFor({ timeout: 8000 });
      check('one sound at a time: listening to another stops the first', (await list.locator('.hear[data-sounding="true"]').count()) === 1);
      await page.keyboard.press('Control+1');
      await panel(page, 'desk.stage').waitFor();
      await page.keyboard.press('Control+7');
      await panel(page, 'library.list').waitFor();
      check('leaving the tab stops the sound', (await list.locator('.hear[data-sounding="true"]').count()) === 0);
      await list.locator('.table-wrap').focus();
      await page.keyboard.press('Escape');
      await sleep(300);
      check('Esc closes the page, and Play between shows is back', (await panel(page, 'library.track').count()) === 0 && (await panel(page, 'library.play-between').count()) === 1);
      await ctx.close();
    }
    // -- a track: its words, On and Off, Delete --
    {
      const st = new LibraryStation({ role: 'producer' });
      const { ctx, page } = await open(st);
      const list = panel(page, 'library.list');
      await newestFirst(page);
      await list.locator('tbody tr .rowbtn', { hasText: /^Harbour Road$/ }).click();
      const pg = panel(page, 'library.track');
      await pg.waitFor();
      check('with nothing changed there is no Save', (await pg.getByRole('button', { name: 'Save' }).count()) === 0);
      await pg.getByLabel('Title').fill('Harbour Road (single edit)');
      await pg.getByLabel('ISRC').fill('');
      let n = st.calls.length;
      // Another row while the words are not saved: the page stays and says so.
      await list.locator('tbody tr .rowbtn', { hasText: /^Low Tide$/ }).click();
      await sleep(300);
      check('a row pressed over words that are not saved opens nothing, and the page says why', (await pg.locator('h2').innerText()) === 'Harbour Road' && (await words(pg)).includes('Save or discard the changes to Harbour Road first.'), await words(pg));
      await shot(page, 'works-words-not-saved');
      await pg.getByRole('button', { name: 'Save' }).click();
      await page.waitForFunction(() => document.querySelector('[data-panel="library.track"] h2')?.textContent === 'Harbour Road (single edit)');
      const sent = callsSince(st, n, 'PATCH', /library\/tracks\//);
      check('Save sends only what was changed: the title, and the ISRC cleared', sent.length === 1 && JSON.stringify(sent[0].body) === '{"title":"Harbour Road (single edit)","isrc":null}', JSON.stringify(sent.map((s) => s.body)));
      check('the list has the new title', (await list.locator('tbody tr .rowbtn', { hasText: 'Harbour Road (single edit)' }).count()) === 1);
      // A refusal by field.
      await pg.getByLabel('ISRC').fill('not an isrc');
      await pg.getByRole('button', { name: 'Save' }).click();
      await sleep(400);
      check('a refused word is said in the station’s words, and nothing is lost', /an ISRC is twelve letters and digits/i.test(await words(pg)) && (await pg.getByLabel('ISRC').inputValue()) === 'not an isrc', await words(pg));
      await pg.getByRole('button', { name: 'Discard changes' }).click();
      n = st.calls.length;
      await pg.locator('.onoff button', { hasText: 'Off' }).click();
      await pg.locator('.onoff button[aria-pressed="true"]', { hasText: 'Off' }).waitFor();
      const off = callsSince(st, n, 'PATCH', /library\/tracks\//);
      check('Off is one press: sent as it is pressed, and the row is marked', off.length === 1 && JSON.stringify(off[0].body) === '{"enabled":false}' && (await list.locator('tbody tr.sel.off').count()) === 1, JSON.stringify(off.map((s) => s.body)));
      await shot(page, 'works-switched-off-page');
      await pg.locator('.onoff button', { hasText: 'On' }).click();
      await pg.locator('.onoff button[aria-pressed="true"]', { hasText: 'On' }).waitFor();
      // Delete: the gentler way first, then the delete.
      await pg.getByRole('button', { name: 'Delete track…' }).click();
      const dlg = panel(page, 'library.delete');
      await dlg.waitFor();
      n = st.calls.length;
      await dlg.getByRole('button', { name: 'Switch it off instead' }).click();
      await dlg.waitFor({ state: 'detached' });
      check('“Switch it off instead” switches it off and deletes nothing', callsSince(st, n, 'DELETE', /./).length === 0 && JSON.stringify(callsSince(st, n, 'PATCH', /library\/tracks\//)[0]?.body) === '{"enabled":false}' && st.tracks.length === 1204);
      await pg.locator('.onoff button[aria-pressed="true"]', { hasText: 'Off' }).waitFor();
      await sleep(700);
      await pg.getByRole('button', { name: 'Delete track…' }).click();
      await dlg.waitFor();
      check('a track that is off is not offered “switch it off” again', (await dlg.getByRole('button', { name: 'Switch it off instead' }).count()) === 0 && (await words(dlg)).includes('It is not in the planned log.'), await words(dlg));
      n = st.calls.length;
      await dlg.getByRole('button', { name: 'Delete track', exact: true }).click();
      await dlg.waitFor({ state: 'detached' });
      await sleep(500);
      check('Delete track deletes it at the station; the page closes and the count follows', callsSince(st, n, 'DELETE', /library\/tracks\//).length === 1 && st.tracks.length === 1203 && (await pg.count()) === 0 && (await words(list.locator('.ph'))).includes('1,203 tracks'), await words(list.locator('.ph')));
      await ctx.close();
    }
    // -- Play between shows, an admin's --
    {
      const st = new LibraryStation({ role: 'admin' });
      const { ctx, page } = await open(st);
      const pb = panel(page, 'library.play-between');
      check('each tick box is named with its category and its size', (await pb.getByRole('checkbox', { name: /^late, 13 tracks, / }).count()) === 1 && (await pb.getByRole('checkbox', { name: /^music, 1,112 tracks, / }).isChecked()));
      check('with nothing changed there is no Save', (await pb.getByRole('button', { name: 'Save' }).count()) === 0);
      await pb.getByRole('checkbox', { name: /^late, / }).check();
      await pb.getByRole('checkbox', { name: /^ident, / }).uncheck();
      let n = st.calls.length;
      check('a tick changes nothing until Save: nothing was sent, and the row says “not saved”', callsSince(st, n, 'PUT', /between-shows/).length === 0 && (await pb.locator('.changed').count()) === 2);
      await shot(page, 'works-between-changed');
      await pb.getByRole('button', { name: 'Save' }).click();
      await pb.locator('.noteline').waitFor();
      const sent = callsSince(st, n, 'PUT', /between-shows/);
      check('Save sends the ticked categories', sent.length === 1 && JSON.stringify(sent[0].body) === '{"categories":["music","ceilidh","late"]}', JSON.stringify(sent.map((s) => s.body)));
      await shot(page, 'works-between-saved');
      // A refusal.
      st.betweenRefusal = [409, { error: 'This window is preparing. Switch to Live to change what plays.' }];
      await pb.getByRole('checkbox', { name: /^late, / }).uncheck();
      await pb.getByRole('button', { name: 'Save' }).click();
      await pb.locator('.err').waitFor();
      check('a refused save is said in the station’s words, and the ticks stay as the person left them', (await words(pb.locator('.err'))) === 'The station refused: “This window is preparing. Switch to Live to change what plays”.' && !(await pb.getByRole('checkbox', { name: /^late, / }).isChecked()), await words(pb.locator('.err')));
      await ctx.close();
      // Clocks set through the API: Replace asks, and sends what already plays with `replace`.
      const api = new LibraryStation({ role: 'admin', clocks: 'api' });
      const w = await open(api);
      const p2 = panel(w.page, 'library.play-between');
      await p2.getByRole('button', { name: 'Replace the default clock…' }).click();
      n = api.calls.length;
      await p2.getByRole('button', { name: 'Keep the clocks' }).click();
      check('“Keep the clocks” sends nothing', callsSince(api, n, 'PUT', /between-shows/).length === 0);
      await p2.getByRole('button', { name: 'Replace the default clock…' }).click();
      await p2.getByRole('button', { name: 'Replace it' }).click();
      await p2.getByRole('checkbox', { name: /^music, / }).waitFor();
      const rep = callsSince(api, n, 'PUT', /between-shows/);
      check('“Replace it” sends the categories a clock already plays, with replace, and the tick boxes come', rep.length === 1 && JSON.stringify(rep[0].body) === '{"categories":["music","ident"],"replace":true}' && (await p2.getByRole('checkbox', { name: /^music, / }).isChecked()) && !(await p2.getByRole('checkbox', { name: /^late, / }).isChecked()), JSON.stringify(rep.map((s) => s.body)));
      await w.ctx.close();
    }
    // -- adding files --
    {
      const st = new LibraryStation({ role: 'producer' });
      const { ctx, page } = await open(st, { runs: true });
      const up = panel(page, 'library.upload');
      await chooseTracks(page, [F.harbour, F.untitled, F.pdf, F.haul, F.ferry]);
      await rowOf(page, 'haul-away-live.flac').locator('[role="progressbar"]').waitFor({ timeout: 20_000 });
      check('files go one at a time, in order: two are done with, one is going, one waits', (await chipOf(page, 'Harbour Road, the single')) === 'ADDED' && (await chipOf(page, 'untitled take 3.wav')) === 'NEEDS DETAILS' && (await chipOf(page, 'running-order.pdf')) === 'REFUSED' && (await chipOf(page, 'the-ferry-reel-live.flac')) === 'WAITING');
      check('a file that is not sound is refused in words that say what the station reads', (await words(rowOf(page, 'running-order.pdf'))).includes('The station could not read this as sound. It reads WAV, FLAC, MP3, Ogg Vorbis, Ogg Opus and AAC in an M4A file.'), await words(rowOf(page, 'running-order.pdf')));
      await page.waitForFunction(() => Number(document.querySelector('[data-panel="library.upload"] [role="progressbar"]')?.getAttribute('aria-valuenow')) >= 10, null, { timeout: 30_000 });
      const a = Number(await up.locator('[role="progressbar"]').getAttribute('aria-valuenow'));
      await sleep(2500);
      const b = Number(await up.locator('[role="progressbar"]').getAttribute('aria-valuenow'));
      const line = await words(rowOf(page, 'haul-away-live.flac'));
      check('the progress moves, and says how far and about how long', b > a && /\d+(\.\d)? of 38 MB · about \d+ seconds left/.test(line), `${a} % then ${b} %: ${line}`);
      // Stop: one press, and the station keeps nothing.
      const had = st.tracks.length;
      const gaveUp = seen.gaveUp.length;
      await rowOf(page, 'haul-away-live.flac').getByRole('button', { name: 'Stop sending haul-away-live.flac' }).click();
      await page.waitForFunction(() => [...document.querySelectorAll('[data-panel="library.upload"] ul.rows > li')].some((li) => li.textContent.includes('haul-away-live.flac') && li.textContent.includes('STOPPED')));
      await rowOf(page, 'The Ferry Reel, live').locator('.state', { hasText: 'ADDED' }).waitFor({ timeout: 10_000 });
      check('Stop is one press: the file stops, the station keeps nothing of it, and the next file goes', st.tracks.length === had + 1 && !st.tracks.some((t) => t.title === 'Haul Away, live') && (await words(rowOf(page, 'haul-away-live.flac'))).includes('Stopped. Nothing of it was kept.'), `${st.tracks.length - had} more tracks: ${await words(rowOf(page, 'haul-away-live.flac'))}`);
      // The stand-in reads slowly, so it sees the end of what was already on its way a little later.
      for (let i = 0; i < 100 && seen.gaveUp.length === gaveUp; i += 1) await sleep(200);
      check('the upload itself ended: the station saw the file break off before its end', seen.gaveUp.length === gaveUp + 1 && !st.tracks.some((t) => t.title === 'Haul Away, live'), `${seen.gaveUp.length - gaveUp} broken off`);
      await shot(page, 'works-upload-stopped');
      // Needs details: typed, then added.
      const det = rowOf(page, 'untitled take 3.wav');
      await det.getByRole('button', { name: 'Add to the library' }).click();
      check('a title alone is not enough: it asks for the artist', (await words(det)).includes('artist'), await words(det));
      await det.getByRole('textbox', { name: 'Title', exact: true }).fill('Untitled take 3');
      await det.getByRole('textbox', { name: 'Artist', exact: true }).fill('Firth Lights');
      let n = st.calls.length;
      await det.getByRole('button', { name: 'Add to the library' }).click();
      await rowOf(page, 'Untitled take 3 · Firth Lights').locator('.state', { hasText: 'ADDED' }).waitFor({ timeout: 10_000 });
      const sentWords = callsSince(st, n, 'PUT', /library\/tracks\?/);
      check('the file goes again with the words typed, and is added under them', sentWords.length === 1 && sentWords[0].path.includes('title=Untitled+take+3&artist=Firth+Lights') && st.tracks.some((t) => t.title === 'Untitled take 3' && t.artist === 'Firth Lights'), JSON.stringify(sentWords.map((s) => s.path)));
      // Send again: the stopped file, now quick enough to finish.
      await rowOf(page, 'haul-away-live.flac').getByRole('button', { name: 'Send again: haul-away-live.flac' }).click();
      await rowOf(page, 'haul-away-live.flac').locator('[role="progressbar"]').waitFor({ timeout: 10_000 });
      check('Send again sends the same file, without choosing it again', (await chipOf(page, 'haul-away-live.flac')) === 'SENDING');
      await rowOf(page, 'haul-away-live.flac').getByRole('button', { name: /^Stop sending/ }).click();
      await sleep(300);
      await rowOf(page, 'haul-away-live.flac').getByRole('button', { name: 'Remove haul-away-live.flac' }).click();
      await rowOf(page, 'running-order.pdf').getByRole('button', { name: 'Remove running-order.pdf' }).click();
      check('with nothing going, Done takes the place of Stop all…', (await up.getByRole('button', { name: 'Done' }).count()) === 1 && (await up.getByRole('button', { name: 'Stop all…' }).count()) === 0);
      await shot(page, 'works-upload-done');
      // Show in the list.
      await rowOf(page, 'Untitled take 3 · Firth Lights').getByRole('button', { name: 'Show in the list' }).click();
      await panel(page, 'library.track').waitFor();
      check('“Show in the list” opens the new track’s page', (await panel(page, 'library.track').locator('h2').innerText()) === 'Untitled take 3');
      await up.getByRole('button', { name: 'Done' }).click();
      await sleep(400);
      const note = await words(page.locator('[data-surface="library"] .noteline').first());
      check('Done says what was added and where', (await up.count()) === 0 && note.startsWith('3 tracks added to music.'), note);
      check('the count in the list’s head follows', (await words(panel(page, 'library.list').locator('.ph'))).includes('1,207 tracks'), await words(panel(page, 'library.list').locator('.ph')));
      await ctx.close();
    }
    // -- a new category, not played yet; the station checking a file; Stop while it checks --
    {
      const st = new LibraryStation({ role: 'admin' });
      const { ctx, page } = await open(st, { runs: true });
      const up = panel(page, 'library.upload');
      await page.keyboard.press('KeyN');
      await up.waitFor();
      await chooseTracks(page, [F.checked]);
      await rowOf(page, 'hogmanay-ceilidh-full-set.flac').locator('.state', { hasText: 'CHECKING' }).waitFor({ timeout: 15_000 });
      const w = await words(rowOf(page, 'hogmanay-ceilidh-full-set.flac'));
      check('once the file is sent the row says the station is checking it, and Stop is still there', w.includes('The station is reading it, measuring its loudness and making its own copy.') && (await rowOf(page, 'hogmanay-ceilidh-full-set.flac').getByRole('button', { name: 'Stop checking hogmanay-ceilidh-full-set.flac' }).count()) === 1, w);
      await shot(page, 'works-upload-checking');
      const had = st.tracks.length;
      await rowOf(page, 'hogmanay-ceilidh-full-set.flac').getByRole('button', { name: /^Stop checking/ }).click();
      await rowOf(page, 'hogmanay-ceilidh-full-set.flac').locator('.state', { hasText: 'STOPPED' }).waitFor();
      await sleep(300);
      check('Stop while the station checks: nothing is added', st.tracks.length === had);
      await rowOf(page, 'hogmanay-ceilidh-full-set.flac').getByRole('button', { name: /^Remove/ }).click();
      await ctx.close();
    }
    // -- a new category for a batch, which nothing plays yet --
    {
      const st = new LibraryStation({ role: 'admin', rate: 0.4 * MB });
      const { ctx, page } = await open(st, { runs: true });
      const up = panel(page, 'library.upload');
      await chooseTracks(page, [F.ferry, F.salt]);
      await up.getByLabel('Category for these files').selectOption({ label: 'New category…' });
      await up.getByLabel('New category').fill('Late Night');
      check('a category’s name is checked as it is typed, with the rule beside it', /small letters, digits/i.test(await words(up.locator('.batch'))), await words(up.locator('.batch')));
      await up.getByLabel('New category').fill('reels');
      await rowOf(page, 'Salt and Slate, live').locator('.state', { hasText: 'ADDED' }).waitFor({ timeout: 40_000 });
      const cats = st.tracks.slice(-2).map((t) => t.category);
      check('files not yet sent take the batch’s category', cats[1] === 'reels', cats.join(' '));
      await up.getByRole('button', { name: 'Done' }).click();
      await sleep(500);
      const note = page.locator('[data-surface="library"] .noteline').first();
      if (cats[0] === 'reels') {
        check('a batch into a category nothing plays says so, and offers an admin the tick', (await words(note)).includes('2 tracks added to reels. That category is not played between shows yet.') && (await note.getByRole('button', { name: 'Tick it under Play between shows' }).count()) === 1, await words(note));
        await note.getByRole('button', { name: 'Tick it under Play between shows' }).click();
        await sleep(300);
        check('the tick is set and waits for Save', (await panel(page, 'library.play-between').getByRole('checkbox', { name: /^reels, 2 tracks/ }).isChecked()) && (await panel(page, 'library.play-between').getByRole('button', { name: 'Save' }).count()) === 1);
        await shot(page, 'works-new-category');
      } else check('a batch into a category nothing plays says so (the first file had gone before the name was typed)', (await words(note)).includes('2 tracks added.'), await words(note));
      await ctx.close();
    }
    // -- the limits are the station's: an odd station --
    {
      const st = new LibraryStation({ role: 'producer', limits: { uploadMb: 5, seconds: 90 * 60, minFreeMb: 3072 } });
      const { ctx, page } = await open(st, { runs: true });
      await page.keyboard.press('KeyN');
      const up = panel(page, 'library.upload');
      await up.waitFor();
      check('an odd station: the tab prints its limits, not ours', (await words(up)).includes('up to 90 minutes and 5.0 MB each'), await words(up));
      const n = st.uploadsSeen.length;
      await chooseTracks(page, [F.big, F.allNight]);
      await rowOf(page, 'all-night-set.wav').locator('.state', { hasText: 'REFUSED' }).waitFor({ timeout: 15_000 });
      const big = await words(rowOf(page, 'the-whole-night.wav'));
      check('a file over the station’s size is refused before a byte is sent, with the station’s figure', big.includes('Too big: 6.0 MB. This station takes files up to 5.0 MB.') && !st.uploadsSeen.slice(n).some((u) => u.length > 5 * MB), big);
      check('a file over the station’s length is refused by the station, with the station’s figure', (await words(rowOf(page, 'all-night-set.wav'))).includes('Too long. This station takes tracks up to 90 minutes.'), await words(rowOf(page, 'all-night-set.wav')));
      check('neither can be sent again as it is', (await rowOf(page, 'the-whole-night.wav').getByRole('button', { name: /^Send again/ }).count()) === 0);
      await shot(page, 'works-odd-limits');
      await ctx.close();
    }
  });

// ---- 4. Publish as a podcast, in the episode editor ----
const openEpisode = async (page, name = 'Saturday Night') => {
  await page.locator('.ec .ev:not(.auto):not(.rule)', { hasText: name }).first().focus();
  await page.keyboard.press('Enter');
  await panel(page, 'calendar.episode-publish').waitFor();
  await panel(page, 'calendar.episode-publish').locator('.state').waitFor({ timeout: 8000 }).catch(() => {});
  await panel(page, 'calendar.episode-publish').scrollIntoViewIfNeeded();
  await sleep(300);
};
if (run('publish'))
  await part('publish', async () => {
    const pp = (page) => panel(page, 'calendar.episode-publish');
    const dlg = (page) => panel(page, 'calendar.episode-publish.file');
    for (const look of LOOKS) {
      const t = tag(look);
      // Not published, and the dialog.
      {
        const st = new LibraryStation({ role: 'producer' });
        const { ctx, page } = await open(st, { ...look, tab: 'schedule', runs: true });
        await openEpisode(page);
        await shot(page, `publish-not-published-${t}`);
        {
          // The foot is never out of reach, and the fields above it keep a height that can be read.
          const m = await page.evaluate(() => {
            const b = [...document.querySelectorAll('[data-panel="calendar.episode-publish"] button')].find((x) => x.textContent?.startsWith('Publish as a podcast'));
            const r = b?.getBoundingClientRect();
            const f = document.querySelector('.schedule .editor .fields')?.getBoundingClientRect();
            return { top: Math.round(r?.top ?? -1), bottom: Math.round(r?.bottom ?? 1e6), win: window.innerHeight, fields: Math.round(f?.height ?? 0) };
          });
          check(`an aired episode, ${t}: the Publish button can be reached and the fields above keep their height`, m.top >= 0 && m.bottom <= m.win && m.fields >= 100, JSON.stringify(m));
        }
        await pp(page).getByRole('button', { name: 'Publish as a podcast episode…' }).click();
        await dlg(page).waitFor();
        await sleep(300);
        await fits(page, `the publish dialog, ${t}`);
        await shot(page, `publish-dialog-${t}`);
        if (look.theme === 'dark' && !look.text && !look.size) {
          const w = await words(dlg(page));
          check('the dialog says which episode, that it becomes public, and the limits the station states', w.includes('Saturday Night Kettle · series 3, episode 14 · The Forth’s lost ferries · aired Sat 5 Dec 2026') && w.includes('it is public') && w.includes('An MP3 or an M4A, up to 3 hours; an MP3 up to 700 MB, an M4A up to 200 MB.'), w);
          check('the focus is on Choose a file…, and neither answer about a caller is chosen', (await page.evaluate(() => document.activeElement?.textContent)) === 'Choose a file…' && (await dlg(page).locator('input[type="radio"]:checked').count()) === 0);
          // Nothing chosen: it says what is missing and sends nothing.
          const n = st.uploadsSeen.length;
          await dlg(page).getByRole('button', { name: 'Upload and publish' }).click();
          await sleep(300);
          const said = await words(dlg(page));
          check('with nothing chosen, Upload and publish says what is missing and sends nothing', st.uploadsSeen.length === n && (await dlg(page).locator('.err').count()) >= 1, said);
          await shot(page, `publish-dialog-missing-${t}`);
          // A WAV: refused before sending, with what to do.
          await dlg(page).locator('input[type="file"]').first().setInputFiles(F.wav);
          await sleep(300);
          check('a WAV is refused before it is sent, with what to do instead', (await words(dlg(page))).includes('This is a WAV file. A podcast episode is an MP3 or an M4A, and the station does not convert.'), await words(dlg(page)));
          await shot(page, `publish-dialog-wav-${t}`);
        }
        await dlg(page).locator('input[type="file"]').first().setInputFiles(look.theme === 'dark' && !look.text && !look.size ? F.episodeSlow : F.episode);
        await dlg(page).locator('input[type="file"]').nth(1).setInputFiles(F.opus);
        await dlg(page).getByLabel('Yes. A caller is heard.').check();
        await sleep(300);
        await fits(page, `the publish dialog filled in, ${t}`);
        await shot(page, `publish-dialog-caller-${t}`);
        if (look.theme === 'dark' && !look.text && !look.size) {
          const w = await words(dlg(page));
          check('“a caller is heard” says when the station takes it down, in the station’s own period and date', w.includes('Callers agreed to their call being kept for 2 years. The station will take this episode down and delete its file on 4 December 2028. You do not have to remember.'), w.slice(-420));
        }
        await dlg(page).getByLabel('No. Nobody who called in is heard.').check();
        const n = st.calls.length;
        await dlg(page).getByRole('button', { name: 'Upload and publish' }).click();
        await pp(page).locator('[role="progressbar"]').waitFor({ timeout: 15_000 });
        await page.waitForFunction(() => Number(document.querySelector('[data-panel="calendar.episode-publish"] [role="progressbar"]')?.getAttribute('aria-valuenow')) >= 10, null, { timeout: 30_000 }).catch(() => {});
        await pp(page).scrollIntoViewIfNeeded();
        await shot(page, `publish-sending-${t}`);
        if (look.theme === 'dark' && !look.text && !look.size) {
          const w = await words(pp(page));
          check('the dialog closes and the panel shows the file on its way: how far, Stop, and that it is not public yet', (await dlg(page).count()) === 0 && /^podcast sending/i.test(w) && /\d+ of 30 MB/.test(w) && w.includes('Not public yet.') && (await pp(page).getByRole('button', { name: /^Stop sending/ }).count()) === 1, w);
          // Away and back: the upload goes on, and the Schedule tab counts it.
          await page.keyboard.press('Control+7');
          await panel(page, 'library.list').waitFor();
          const sched = page.locator('nav.tabs .tab', { hasText: 'Schedule' });
          check('on another tab the Schedule tab counts the file on its way', (await sched.locator('.count').innerText()) === '1', await words(sched));
          await shot(page, `publish-count-on-tab-${t}`);
          await page.keyboard.press('Control+5');
          await panel(page, 'calendar.toolbar').waitFor();
          await sleep(500);
          if ((await panel(page, 'calendar.episode-publish').count()) === 0) await openEpisode(page);
          check('back on the episode the file is still on its way', (await words(pp(page))).includes('SENDING') || (await words(pp(page))).includes('CHECKING') || (await words(pp(page))).includes('PUBLISHED'), await words(pp(page)));
        }
        await pp(page).locator('.state', { hasText: 'PUBLISHED' }).waitFor({ timeout: 60_000 });
        await sleep(500);
        await pp(page).scrollIntoViewIfNeeded();
        await shot(page, `publish-published-${t}`);
        if (look.theme === 'dark' && !look.text && !look.size) {
          const sent = st.calls.slice(n).filter((c) => c.method === 'PUT').map((c) => c.path);
          check('the episode went with the answer about a caller, and the Opus copy after it', sent.length === 2 && sent[0].endsWith('/episodes/14/podcast?caller=no') && sent[1].endsWith('/episodes/14/podcast/opus'), sent.join(' '));
          const w = await words(pp(page));
          check('published: the file, who and when, and that it is in the feed', w.includes('PUBLISHED') && w.includes('MP3 · 1 h 58 min · 30 MB · with an Opus copy') && w.includes('Published 6 Dec 2026 by Shona Campbell. In the feed and on the show’s page.') && ['Listen', 'Replace…', 'Unpublish…'].every((b) => w.includes(b)), w);
        }
        await ctx.close();
      }
    }
    // The other states, drawn.
    for (const look of TWO) {
      const t = tag(look);
      const draw = async (name, o, prepare, after) => {
        const st = new LibraryStation({ role: 'producer', ...o });
        prepare?.(st);
        const { ctx, page } = await open(st, { ...look, tab: 'schedule' });
        await openEpisode(page, o.episode ?? 'Saturday Night');
        if (after) await after(page, st);
        await shot(page, `publish-${name}-${t}`);
        await ctx.close();
      };
      await draw('caller', {}, (st) => st.publish(st.aired, { caller: true }), async (page) => {
        if (look.theme === 'dark') check('a published file with a caller says when it comes down', (await words(pp(page))).includes('A caller is heard. The station takes it down and deletes the file on 4 Dec 2028, when the time callers agreed to ends.'), await words(pp(page)));
      });
      await draw('comes-down-soon', { callerDays: 12 }, (st) => st.publish(st.aired, { caller: true }), async (page) => {
        if (look.theme === 'dark') check('within 30 days of coming down the chip says the day', (await words(pp(page))).includes('COMES DOWN 17 DEC'), await words(pp(page)));
      });
      await draw('held-back', { keyed: true }, null, async (page) => {
        if (look.theme === 'dark') check('a keyed show: held back, said why, and no way to publish', (await words(pp(page))).includes('HELD BACK') && (await pp(page).getByRole('button', { name: 'Publish as a podcast episode…' }).count()) === 0, await words(pp(page)));
      });
      await draw('held-back-published', { keyed: true }, (st) => st.publish(), async (page) => {
        if (look.theme === 'dark') check('a keyed show with a file from before: served to nobody, and Unpublish… is the one way on', (await words(pp(page))).includes('stays at the station and is served to nobody') && (await pp(page).getByRole('button', { name: 'Unpublish…' }).count()) === 1 && (await pp(page).getByRole('button', { name: 'Replace…' }).count()) === 0, await words(pp(page)));
      });
      await draw('taken-down', {}, (st) => st.takeDown(), async (page) => {
        if (look.theme === 'dark') check('taken down by the station: said, with the reason, and it can be published again', (await words(pp(page))).includes('TAKEN DOWN') && (await words(pp(page))).includes('the time callers agreed to had ended') && (await pp(page).getByRole('button', { name: 'Publish as a podcast episode…' }).count()) === 1, await words(pp(page)));
      });
      await draw('cannot-publish', { callersSeen: 2, callerDays: 0 }, null, async (page) => {
        if (look.theme === 'dark') check('callers on air at a station that keeps no call: it cannot be published, in the station’s words', (await words(pp(page))).includes('It cannot be published: 2 callers were on air') && (await pp(page).getByRole('button').count()) === 0, await words(pp(page)));
      });
      await draw('older', { library: 'older' }, null, async (page) => {
        if (look.theme === 'dark') check('a station before 1.5: the panel says publishing came with 1.5', (await words(pp(page))).includes('Publishing from here came with WeaveSignal 1.5. This station runs 1.4.0.'), await words(pp(page)));
      });
      await draw('seen-dialog', { callersSeen: 2, commercial: true }, null, async (page) => {
        await pp(page).getByRole('button', { name: 'Publish as a podcast episode…' }).click();
        await dlg(page).waitFor();
        if (look.theme === 'dark') {
          const w = await words(dlg(page));
          check('callers the station saw: no question, the date said, and the music reminder for a show marked commercial', w.includes('2 callers were on air in this episode, so it is treated as having a caller') && w.includes('4 December 2028') && (await dlg(page).locator('input[type="radio"]').count()) === 0 && w.includes('This show is marked as playing commercial music.'), w);
        }
      });
      await draw('unpublish-dialog', {}, (st) => st.publish(), async (page) => {
        await pp(page).getByRole('button', { name: 'Unpublish…' }).click();
        await panel(page, 'calendar.episode-publish.unpublish').waitFor();
        if (look.theme === 'dark') check('Unpublish asks first, says copies cannot be called back, and the safe answer has the focus', (await words(panel(page, 'calendar.episode-publish.unpublish'))).includes('Copies cannot be called back.') && (await page.evaluate(() => document.activeElement?.textContent)) === 'Keep it published');
      });
      await draw('replace-dialog', {}, (st) => st.publish(), async (page) => {
        await pp(page).getByRole('button', { name: 'Replace…' }).click();
        await dlg(page).waitFor();
      });
      await draw('someone-elses', { role: 'presenter', episode: 'Steeped' }, (st) => st.publish(st.other, { by: 'Finlay Grant' }), async (page) => {
        if (look.theme === 'dark') check('another show’s presenter reads the state and may listen, and is told whose it is to change', (await words(pp(page))).includes('Publishing is for this show’s presenter, a producer or an admin.') && (await pp(page).getByRole('button', { name: 'Listen' }).count()) === 1 && (await pp(page).getByRole('button', { name: 'Unpublish…' }).count()) === 0, await words(pp(page)));
      });
    }
    // At work: listen, replace, unpublish, a refusal by the station, Stop, the station's limits.
    {
      const st = new LibraryStation({ role: 'producer' });
      st.publish();
      const { ctx, page } = await open(st, { tab: 'schedule', runs: true });
      await openEpisode(page);
      let n = st.calls.length;
      const before = seen.audio.length;
      await pp(page).getByRole('button', { name: 'Listen' }).click();
      await pp(page).locator('.btn[data-sounding="true"]').waitFor({ timeout: 8000 });
      for (let i = 0; i < 25 && seen.audio.length === before; i += 1) await sleep(200);
      const got = seen.audio.slice(before);
      check('Listen plays the published file through a ticket, with no bearer, and says it is this computer only', callsSince(st, n, 'POST', /podcast\/listen\?file=enclosure$/).length === 1 && got.length >= 1 && got.every((a) => a.ok && !a.bearer) && (await words(pp(page))).includes('Pause'), JSON.stringify(got));
      await shot(page, 'works-publish-listening');
      await pp(page).getByRole('button', { name: 'Pause' }).click();
      // Replace: the old file stays until the new one is in.
      await pp(page).getByRole('button', { name: 'Replace…' }).click();
      await dlg(page).waitFor();
      await dlg(page).locator('input[type="file"]').first().setInputFiles(F.episodeQuick);
      await dlg(page).getByLabel('No. Nobody who called in is heard.').check();
      n = st.calls.length;
      await dlg(page).getByRole('button', { name: 'Upload and replace' }).click();
      await page.waitForFunction(() => document.querySelector('[data-panel="calendar.episode-publish"]')?.textContent.includes('MP3 · 1 h 57 min · 4.0 MB'), null, { timeout: 30_000 });
      check('Replace sends the new file to the same place, and the panel shows the new one, without the old Opus copy', st.calls.slice(n).filter((c) => c.method === 'PUT').length === 1 && !(await words(pp(page))).includes('with an Opus copy'), await words(pp(page)));
      check('the old file’s sound is dropped with it: no position of a file that is gone stays on the panel', (await pp(page).locator('.time').count()) === 0 && (await pp(page).getByRole('button', { name: 'Listen' }).count()) === 1, await words(pp(page)));
      // Unpublish.
      await pp(page).getByRole('button', { name: 'Unpublish…' }).click();
      const un = panel(page, 'calendar.episode-publish.unpublish');
      await un.waitFor();
      n = st.calls.length;
      await un.getByRole('button', { name: 'Keep it published' }).click();
      check('“Keep it published” sends nothing', callsSince(st, n, 'DELETE', /podcast$/).length === 0 && (await words(pp(page))).includes('PUBLISHED'));
      await pp(page).getByRole('button', { name: 'Unpublish…' }).click();
      await un.getByRole('button', { name: 'Unpublish and delete the file' }).click();
      await pp(page).locator('.state', { hasText: 'NOT PUBLISHED' }).waitFor({ timeout: 8000 });
      check('Unpublish deletes the file at the station, and the panel says not published', callsSince(st, n, 'DELETE', /podcast$/).length === 1 && st.pods.size === 0);
      // A file the station refuses: too long.
      await pp(page).getByRole('button', { name: 'Publish as a podcast episode…' }).click();
      await dlg(page).waitFor();
      await dlg(page).locator('input[type="file"]').first().setInputFiles(F.long);
      await dlg(page).getByLabel('No. Nobody who called in is heard.').check();
      await dlg(page).getByRole('button', { name: 'Upload and publish' }).click();
      await pp(page).locator('.err').waitFor({ timeout: 20_000 });
      const w = await words(pp(page));
      check('a file the station refuses: the panel says why with the station’s limit, that nothing was published, and offers Try again…', w.includes('The file did not arrive: too long; this station takes episodes up to 3 hours. Nothing of it was kept and nothing was published.') && (await pp(page).getByRole('button', { name: 'Try again…' }).count()) === 1 && st.pods.size === 0, w);
      await shot(page, 'works-publish-refused');
      // Stop on the way.
      await pp(page).getByRole('button', { name: 'Try again…' }).click();
      await dlg(page).waitFor();
      await dlg(page).locator('input[type="file"]').first().setInputFiles(F.episodeSlow);
      await dlg(page).getByLabel('No. Nobody who called in is heard.').check();
      await dlg(page).getByRole('button', { name: 'Upload and publish' }).click();
      await pp(page).locator('[role="progressbar"]').waitFor({ timeout: 15_000 });
      await pp(page).getByRole('button', { name: /^Stop sending/ }).click();
      await pp(page).locator('.err').waitFor({ timeout: 8000 });
      await sleep(400);
      check('Stop on the way: nothing is published, and the panel says so', st.pods.size === 0 && (await words(pp(page))).includes('nothing was published'), await words(pp(page)));
      await shot(page, 'works-publish-stopped');
      await ctx.close();
    }
    {
      // An odd station: its limits in the dialog, and an M4A over its M4A limit refused before sending.
      const st = new LibraryStation({ role: 'producer', limits: { seconds: 5400, mp3Mb: 320, m4aMb: 4, opusMb: 3 } });
      const { ctx, page } = await open(st, { tab: 'schedule' });
      await openEpisode(page);
      await pp(page).getByRole('button', { name: 'Publish as a podcast episode…' }).click();
      await dlg(page).waitFor();
      const w = await words(dlg(page));
      check('an odd station: the dialog prints its limits, not ours', w.includes('An MP3 or an M4A, up to 90 minutes; an MP3 up to 320 MB, an M4A up to 4.0 MB.') && w.includes('up to 3.0 MB'), w);
      const n = st.uploadsSeen.length;
      await dlg(page).locator('input[type="file"]').first().setInputFiles(F.m4a);
      await dlg(page).locator('input[type="file"]').nth(1).setInputFiles(F.opus);
      await sleep(300);
      const said = await words(dlg(page));
      check('an M4A and an Opus copy over the station’s sizes are refused before sending, with its figures', said.includes('Too big: 5.0 MB. This station takes M4A episodes up to 4.0 MB.') && said.includes('Too big: 4.0 MB. This station takes an Opus copy up to 3.0 MB.') && st.uploadsSeen.length === n, said);
      await shot(page, 'works-publish-odd-limits');
      await ctx.close();
    }
  });

await browser.close();
server.close();
const bad = results.filter((r) => !r.ok);
console.log(`\n${results.length - bad.length} of ${results.length} passed`);
for (const r of bad) console.log('FAILED', r.name, r.detail);
process.exit(bad.length ? 1 : 0);
