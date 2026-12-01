// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
//
// The 1.4 screens merged from p14-small and p14-words, in a real browser against the stand-in
// station (station.mjs, station-12.mjs), in each theme, at one window and text size (the
// smallest the studio is drawn for, 1,280 by 600 at 120 % text, by default):
//
//   - Settings: the buttons that put a setting back to the station file's value (the time zone,
//     the phone line's consent words and voice, the chat's two picture switches), and Blocked
//     words in the chat (`settings.chat-words`) with a list, an unsaved change and a line of
//     punctuation alone;
//   - the desk's Playout panel while a keyed show's slot runs out (`desk.keyed`, the countdown);
//   - the Screener with a caller banned in the chat, in the queue and on the card.
//
// It checks that nothing on the page scrolls sideways, that no control runs out of its panel,
// and that the new controls are drawn, and saves a picture of each. No stack: the stand-in
// answers every /api request, the chat's included.
//
//   cd apps/studio && pnpm build
//   PLAYWRIGHT_CORE=/path/to/node_modules/playwright-core node tests/hosts/shoot-14.mjs
//   WIDTH=1440 HEIGHT=900 TEXT=1 THEMES=dark … node tests/hosts/shoot-14.mjs
//
// Screenshots go to OUT (target/shots-14 unless told). The clock is shoot.mjs's.
import { createRequire } from 'node:module';
import { createServer } from 'node:http';
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { dirname, extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Station12 } from './station-12.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_CORE ?? 'playwright-core');
const here = dirname(fileURLToPath(import.meta.url));
const DIST = process.env.DIST ?? join(here, '..', '..', 'apps', 'studio', 'dist');
const OUT = process.env.OUT ?? join(here, '..', '..', 'target', 'shots-14');
const PORT = Number(process.env.PORT ?? 28124);
const SIZE = { width: Number(process.env.WIDTH ?? 1280), height: Number(process.env.HEIGHT ?? 600), text: Number(process.env.TEXT ?? 1.2) };
const THEMES = (process.env.THEMES ?? 'dark,light,night').split(',').filter(Boolean);
const TAG = `${SIZE.width}x${SIZE.height}-text${Math.round(SIZE.text * 100)}`;
mkdirSync(OUT, { recursive: true });
if (!existsSync(join(DIST, 'index.html'))) throw new Error(`no build at ${DIST}: run \`pnpm build\` in apps/studio first`);

const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2', '.json': 'application/json' };
const server = createServer((req, res) => {
  const path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  const file = join(DIST, path === '/' ? 'index.html' : path);
  if (!file.startsWith(DIST) || !existsSync(file)) return res.writeHead(404).end();
  res.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' }).end(readFileSync(file));
});
await new Promise((r) => server.listen(PORT, '127.0.0.1', r));

const log = (...a) => console.log(...a);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
function check(name, ok, detail = '') {
  results.push({ name, ok, detail });
  log(ok ? 'PASS' : 'FAIL', name, ok ? '' : detail);
}
const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROMIUM });

// ---- the chat's side, as a 1.4 station answers it ----
const chat = {
  settings: { avatar_uploads: true, attachments: false, evidence_viewer: null, blocked_words: ['bampot', 'glaikit', 'numpty', 'on sale'], terms: '', guests: true },
  words: ['bampot', 'glaikit', 'numpty', 'on sale', "o'neill"],
};
function chatAnswer(method, path, body) {
  const p = new URL(path, 'http://x').pathname;
  if (!p.startsWith('/api/v1/chat')) return null;
  if (p === '/api/v1/chat/admin/settings' && method === 'GET') return [200, chat.settings];
  if (p === '/api/v1/chat/admin/settings' && method === 'PUT') return [200, (chat.settings = { ...chat.settings, ...body })];
  if (p === '/api/v1/chat/admin/settings/file') return [200, { settings: { guests: true }, avatar_uploads: false, attachments: true }];
  if (p === '/api/v1/chat/info') return [200, { avatars: { uploads: chat.settings.avatar_uploads ?? false }, attachments: { uploads: chat.settings.attachments ?? true } }];
  if (p === '/api/v1/chat/mod/kept-pictures') return [200, { pictures: [], evidence_viewer: { id: 'a1', name: 'Shona Campbell' }, you_are_the_evidence_viewer: true }];
  if (p === '/api/v1/chat/blocked-words' && method === 'GET') return [200, { words: chat.words, limit: 2000, entry_chars: 100 }];
  return [503, { error: 'not in the stand-in' }];
}

/** A window on the stand-in, as an admin. */
async function open(st, theme, extra = null) {
  const ctx = await browser.newContext({ viewport: { width: SIZE.width, height: SIZE.height }, deviceScaleFactor: 1, timezoneId: 'Europe/London' });
  await ctx.addInitScript(([t, z]) => {
    try {
      localStorage.setItem('weavesignal.theme', t);
      localStorage.setItem('weavesignal.zoom', String(z));
    } catch {}
  }, [theme, SIZE.text]);
  const page = await ctx.newPage();
  await page.clock.setFixedTime(new Date(st.now * 1000));
  page.on('pageerror', (e) => check(`${theme}: no page errors`, false, e.message));
  await page.route(/\/(api\/|health)/, async (route) => {
    const req = route.request();
    const url = new URL(req.url());
    if (url.pathname === '/api/v1/studio/events') {
      return route.fulfill({ status: 200, contentType: 'text/event-stream', body: `: keep-alive\n\ndata: ${JSON.stringify(st.studioView())}\n\n` });
    }
    if (url.pathname.startsWith('/api/v1/carts')) return route.fulfill({ status: 503, contentType: 'application/json', body: '{"error":"not in the stand-in"}' });
    const body = req.postData() ? JSON.parse(req.postData()) : undefined;
    const answer = extra?.(req.method(), url.pathname + url.search, body) ?? chatAnswer(req.method(), url.pathname + url.search, body) ?? st.handle(req.method(), url.pathname + url.search, body);
    const [status, out] = answer;
    if (status === 204) return route.fulfill({ status });
    await route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(out) });
  });
  await page.goto(`http://127.0.0.1:${PORT}/`);
  await page.locator('[data-panel="studio.frame"]').waitFor({ timeout: 15000 });
  return { ctx, page };
}
const shot = async (page, name) => {
  await sleep(300);
  await page.screenshot({ path: join(OUT, `${TAG}-${name}.png`) });
  log('shot', `${TAG}-${name}`);
};
/** The window, scrolled so that `loc` starts at its top (an element's own picture of a panel
 *  taller than the window, in a page that scrolls under the frame, comes out cut). */
const shotOf = async (loc, name) => {
  await loc.evaluate((el) => el.scrollIntoView({ block: 'start' }));
  await loc.page().evaluate(() => window.scrollBy(0, -140));
  await sleep(300);
  await loc.page().screenshot({ path: join(OUT, `${TAG}-${name}.png`) });
  log('shot', `${TAG}-${name}`);
};
/** No control or text block runs out of its panel. */
async function fits(loc, what) {
  const over = await loc.evaluate((el) => {
    const out = [];
    const box = el.getBoundingClientRect();
    for (const x of el.querySelectorAll('button, input, select, textarea, .state, h2, h3, p, li, label')) {
      const r = x.getBoundingClientRect();
      if (r.width && (r.right > box.right + 1 || r.left < box.left - 1)) out.push(`${x.tagName.toLowerCase()} “${(x.textContent || x.value || '').trim().slice(0, 30)}” ${Math.round(r.right - box.right)} px`);
      if (x.scrollWidth > x.clientWidth + 1 && ['BUTTON', 'H2', 'H3'].includes(x.tagName)) out.push(`${x.tagName.toLowerCase()} “${(x.textContent || '').trim().slice(0, 30)}” cut: ${x.scrollWidth} in ${x.clientWidth}`);
    }
    return out;
  });
  check(`${what}: nothing runs out of its panel`, over.length === 0, over.join(', '));
}
async function noSideways(page, what) {
  const w = await page.evaluate(() => ({ s: document.scrollingElement.scrollWidth, c: document.scrollingElement.clientWidth }));
  check(`${what}: the page does not scroll sideways`, w.s <= w.c + 1, `${w.s} in ${w.c}`);
}

/** Kettle FM, an admin's window, with the phone line on and three settings changed in the studio. */
function station() {
  const st = new Station12({ step: 'full', role: 'admin' });
  st.join('eilidh', 'Eilidh Fraser', 'presenter', { lufs: -21.5 });
  st.phone.on = true;
  st.phone.words = false;
  st.phone.voice = 'edinburgh';
  const status = st.phoneStatus.bind(st);
  st.phoneStatus = () => ({ ...status(), consent_words_file: true, default_voice_file: 'alba' });
  return st;
}
const zoneAnswer = (method, path) => (new URL(path, 'http://x').pathname === '/api/v1/playout/zone' && method === 'GET' ? [200, { zone: 'America/New_York', set: true, settings_value: 'Europe/London' }] : null);

for (const theme of THEMES) {
  // ---- Settings ----
  {
    const st = station();
    const { ctx, page } = await open(st, theme, zoneAnswer);
    await page.locator('button.settings-tab').click();
    await page.locator('#settings-h').waitFor();
    await sleep(1200);
    await noSideways(page, `${theme} Settings`);
    for (const [name, panel, back] of [
      ['zone', 'settings.zone', /station file’s value \(Europe\/London\)/],
      ['phone', 'settings.phone', /station file’s value \(on\)/],
      ['chat-pictures', 'settings.chat-pictures', /station file’s value \(off\)/],
    ]) {
      const loc = page.locator(`[data-panel="${panel}"]`);
      if (!(await loc.count())) {
        check(`${theme}: ${panel} is drawn`, false, 'not on the page');
        continue;
      }
      const text = await loc.innerText();
      check(`${theme}: ${panel} offers the file's value back`, back.test(text), text.slice(0, 300));
      await fits(loc, `${theme} ${panel}`);
      const backs = loc.getByRole('button', { name: /station file’s value/ });
      for (let i = 0; i < (await backs.count()); i++) await shotOf(backs.nth(i), `${theme}-settings-${name}-back${i + 1}`);
    }
    const words = page.locator('[data-panel="settings.chat-words"]');
    if (await words.count()) {
      await words.locator('textarea').fill(`${chat.words.join('\n')}\nhalf-wit\n!!`);
      await sleep(400);
      const text = await words.innerText();
      check(`${theme}: Blocked words says the box is unsaved, and refuses the line of punctuation alone`, /Not saved yet/.test(text) && /no letter or digit/.test(text), text.slice(0, 400));
      await fits(words, `${theme} settings.chat-words`);
      await shotOf(words, `${theme}-settings-chat-words`);
      // Its lower half: what the box comes to, why Save waits, and the buttons.
      await shotOf(words.locator('[data-words="state"]'), `${theme}-settings-chat-words-foot`);
    } else check(`${theme}: settings.chat-words is drawn`, false, 'not on the page');
    await shot(page, `${theme}-settings-window`);
    await ctx.close();
  }

  // ---- the desk: a keyed slot running out ----
  {
    const st = station();
    st.playout = true;
    st.mode = 'live';
    const view = st.viewNow.bind(st);
    const show = '00000000-0000-4000-8000-00000000c0de';
    st.viewNow = () => ({ ...view(), keyed: { show, end_ms: st.now * 1000 + 75_000, kept: true, confirmed: true, public_hears: 'slate_file' } });
    const keyedList = (method, path) =>
      new URL(path, 'http://x').pathname === '/api/v1/public/keyed-shows' ? [200, { shows: [{ id: show, slug: 'night-line', name: 'The Night Line', rule: 'key', opens_at_ms: null }], get_a_key_text: '', get_a_key_url: '' }] : zoneAnswer(method, path);
    const { ctx, page } = await open(st, theme, keyedList);
    await page.locator('[data-panel="desk.stage"]').waitFor({ timeout: 15000 });
    await sleep(1500);
    const k = page.locator('[data-panel="desk.keyed"]');
    if (await k.count()) {
      const text = await k.innerText();
      check(`${theme}: the desk counts down the keyed slot`, /Its slot ends in/.test(text), text.slice(0, 300));
      await fits(k, `${theme} desk.keyed`);
      await shotOf(k, `${theme}-desk-keyed`);
    } else check(`${theme}: desk.keyed is drawn`, false, 'not on the page');
    await noSideways(page, `${theme} Desk`);
    await shot(page, `${theme}-desk-window`);
    await ctx.close();
  }

  // ---- the Screener: a caller banned in the chat ----
  {
    const st = station();
    st.ring('caller-morag', { name: 'Morag Ross', topic: 'The bins on Gilmore Place', banned: { date: '2026-11-20', reason: 'Abuse or harassment', chat: true }, state: 'waiting' });
    st.ring('caller-iain', { name: 'Iain Murray', topic: 'The ferry timetable', banned: { date: '2026-11-18', reason: 'Spam or advertising', chat: true }, state: 'screening' });
    const { ctx, page } = await open(st, theme, zoneAnswer);
    await page.keyboard.press('Control+2');
    await page.locator('[data-panel="screener.queue"]').waitFor({ timeout: 15000 });
    await sleep(1200);
    const q = page.locator('[data-panel="screener.queue"]');
    const qt = await q.innerText();
    check(`${theme}: the queue marks a caller banned in the chat`, /banned in the chat 2026-11-20/i.test(qt), qt.slice(0, 400));
    await fits(q, `${theme} screener.queue`);
    await shotOf(q, `${theme}-screener-queue`);
    const s = page.locator('[data-panel="screener.screening"]');
    if (await s.count()) {
      const t = await s.innerText();
      check(`${theme}: the card (the first caller's) says Banned in the chat`, /Banned in the chat, 2026-11-20/.test(t), t.slice(0, 400));
      await fits(s, `${theme} screener.screening`);
      await shotOf(s, `${theme}-screener-card`);
    }
    await noSideways(page, `${theme} Screener`);
    await shot(page, `${theme}-screener-window`);
    await ctx.close();
  }
}

await browser.close();
server.close();
const failed = results.filter((r) => !r.ok);
log(`\n${results.length - failed.length} passed, ${failed.length} failed`);
process.exit(failed.length ? 1 : 0);
