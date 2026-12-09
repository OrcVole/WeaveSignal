// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
//
// The stand-in station's answers (station.mjs) against the station's own description
// (docs/openapi/weavesignal-v1.json): every field it sends is one the control plane names, and
// every field the control plane requires is sent. Run before the screens are driven, so a
// stand-in that has drifted from the station is found here and not as a picture that lies.
//
//   node tests/library/shapes.mjs
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { LibraryStation, fake } from './station.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const spec = JSON.parse(readFileSync(join(here, '..', '..', 'docs', 'openapi', 'weavesignal-v1.json'), 'utf8'));
let bad = 0;
let n = 0;
function check(name, ok, detail = '') {
  n += 1;
  if (!ok) bad += 1;
  console.log(ok ? 'PASS' : 'FAIL', name, ok ? '' : detail);
}
function fields(name) {
  const s = spec.components.schemas[name];
  if (!s) throw new Error(`no schema ${name}`);
  const parts = [s, ...(s.allOf ?? []).map((p) => (p.$ref ? fields(p.$ref.replace('#/components/schemas/', '')) : p))];
  return { all: parts.flatMap((p) => p.all ?? Object.keys(p.properties ?? {})), required: parts.flatMap((p) => p.required ?? []) };
}
function matches(what, value, name) {
  const f = fields(name);
  const got = Object.keys(value ?? {});
  const missing = f.required.filter((x) => !got.includes(x));
  const extra = got.filter((x) => !f.all.includes(x));
  check(`${what} is a ${name}`, !!value && !missing.length && !extra.length, `missing ${missing.join(', ') || 'nothing'}; not the station's: ${extra.join(', ') || 'nothing'}`);
}
const head = (o) => {
  const f = fake(o);
  return { head: f.subarray(0, 512), length: f.length };
};
const has = (path, ...methods) => check(`${methods.join(', ')} ${path} is a route of the station`, !!spec.paths[path] && methods.every((m) => spec.paths[path][m]));

has('/api/v1/library/tracks', 'get', 'put');
has('/api/v1/library/tracks/{id}', 'patch', 'delete');
has('/api/v1/library/tracks/{id}/listen', 'post');
has('/api/v1/library/tracks/{id}/audio', 'get');
has('/api/v1/library/space', 'get');
has('/api/v1/library/between-shows', 'get', 'put');
const EP = '/api/v1/shows/{show}/series/{series}/episodes/{episode}/podcast';
has(EP, 'get', 'put', 'delete');
has(`${EP}/opus`, 'put');
has(`${EP}/listen`, 'post');
has(`${EP}/audio`, 'get');

const st = new LibraryStation({ role: 'admin' });
const list = st.handle('GET', '/api/v1/library/tracks?limit=5&sort=added')[1];
matches('the list', list, 'TracksBody');
for (const t of list.tracks) matches(`the track ${t.title}`, t, 'TrackView');
matches('the space', st.handle('GET', '/api/v1/library/space')[1], 'SpaceBody');
const between = st.handle('GET', '/api/v1/library/between-shows')[1];
matches('Play between shows', between, 'BetweenBody');
for (const c of between.categories) matches(`the category ${c.name}`, c, 'CategoryView');
matches('Play between shows, saved', st.handle('PUT', '/api/v1/library/between-shows', { categories: ['music'] })[1], 'BetweenSaved');
matches('a ticket to listen', st.handle('POST', `/api/v1/library/tracks/${st.harbour.id}/listen`)[1], 'ListenTicket');
matches('a changed track', st.handle('PATCH', `/api/v1/library/tracks/${st.harbour.id}`, { label: 'Firth Records' })[1].track, 'Track');
const made = st.upload('PUT', '/api/v1/library/tracks?category=music', head({ tags: { title: 'Haul Away', artist: 'Leith Shanty Collective' }, seconds: 220 }));
check('a file with tags is added (201)', made[0] === 201, String(made[0]));
matches('an added track', made[1], 'Track');
const P = '/api/v1/shows/saturday-night/series/3/episodes/14/podcast';
for (const [name, make] of [
  ['not published', () => new LibraryStation()],
  ['published', () => { const s = new LibraryStation(); s.publish(); return s; }],
  ['published with a caller', () => { const s = new LibraryStation(); s.publish(s.aired, { caller: true }); return s; }],
  ['taken down', () => { const s = new LibraryStation(); s.takeDown(); return s; }],
  ['held back', () => new LibraryStation({ keyed: true })],
  ['callers not kept', () => new LibraryStation({ callersSeen: 2, callerDays: 0 })],
]) {
  const v = make().handle('GET', P)[1];
  matches(`an episode ${name}`, v, 'PodcastView');
  matches(`its limits (${name})`, v.limits, 'Limits');
  if (v.enclosure) matches(`its file (${name})`, v.enclosure, 'FileView');
  if (v.refusal) matches(`its refusal (${name})`, v.refusal, 'PodcastRefusal');
  check(`its state (${name}) is one the station names`, spec.components.schemas.PodcastView.properties.state.enum?.includes(v.state) ?? typeof v.state === 'string', v.state);
}
const pub = new LibraryStation();
const done = pub.upload('PUT', `${P}?caller=no`, head({ as: 'mp3', seconds: 7080 }));
check('an MP3 with the answer about a caller is published (200)', done[0] === 200, JSON.stringify(done));
matches('the published episode', done[1], 'PodcastView');
check('without the answer it is refused as `caller-answer`', pub.upload('PUT', P, head({ as: 'mp3' }))[1].kind === 'caller-answer');
check('a WAV is refused as `not-podcast`', pub.upload('PUT', `${P}?caller=no`, head({ as: 'wav' }))[1].kind === 'not-podcast');
matches('a ticket to listen to it', pub.handle('POST', `${P}/listen?file=enclosure`)[1], 'ListenTicket');
check('the ticket opens the sound, and no other', !!pub.audio(pub.handle('POST', `${P}/listen?file=enclosure`)[1].path) && pub.audio(`${P}/audio?file=enclosure&ticket=nope`) === null);

console.log(`\n${n - bad} of ${n} passed`);
process.exit(bad ? 1 : 0);
