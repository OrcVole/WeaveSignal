// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
//
// The stand-in station's answers (station.mjs) against the control plane's own description
// (docs/openapi/weavesignal-v1.json), field for field: the screens are checked against the
// stand-in, so the stand-in is checked against the station. No browser.
//
//   node tests/playlist/shapes.mjs
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { PlaylistStation } from './station.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const schemas = JSON.parse(readFileSync(join(here, '..', '..', 'docs', 'openapi', 'weavesignal-v1.json'), 'utf8')).components.schemas;
const fields = (name) => Object.keys(schemas[name]?.properties ?? {}).sort();
const keys = (o) => Object.keys(o ?? {}).sort();
let bad = 0;
function same(what, got, schema) {
  const want = fields(schema);
  const ok = JSON.stringify(keys(got)) === JSON.stringify(want);
  console.log(ok ? 'PASS' : 'FAIL', `${what} has the fields of ${schema}`, ok ? '' : `${keys(got).join(',')} against ${want.join(',')}`);
  if (!ok) bad += 1;
}

const st = new PlaylistStation();
st.friday.play_through = true;
st.putOnDesk(st.friday, 6);
st.markPlayed(st.friday, [1, 2], [9, 5]);
st.playRow(st.friday, 5, 72);
const cat = st.catalogue('steeped');
same('the listing', cat, 'PlaylistCatalogue');
same('a list', cat.playlists.find((l) => l.id === st.friday.id), 'ListedPlaylist');
same('a row', cat.playlists.find((l) => l.id === st.friday.id).rows[0], 'ListedRow');
same('a REMOVED row', cat.playlists.find((l) => l.id === st.friday.id).rows[12], 'ListedRow');
same('a run', cat.runs[0], 'ListedRun');
const view = st.studioView().playlist;
same('the view’s playlist', view, 'PlaylistView');
same('the list on the desk', view.on_desk, 'OnDesk');
same('the row playing', view.on_desk.playing, 'RowPlaying');
same('a row played', view.on_desk.played[0], 'RowPlayed');
same('the last start', view.on_desk.last, 'LastStartView');
const [status, made] = st.handle('POST', '/api/v1/playlists', { name: 'Sunday slow set', show: 'steeped', play_through: false });
same(`a list made (${status})`, made, 'PlaylistMade');
// The rehearsal studio's view, with the rehearsed show's list on the rehearsal's own mark.
const rst = new PlaylistStation({ nowMinutes: 13 * 60 + 52, rehearsal: true });
rst.putOnDesk(rst.friday, 3);
rst.rehearsalCommand({ op: 'playlist_next', expect: rst.friday.rows[2].id });
const rview = rst.rehearsalView();
same('the rehearsal view', rview, 'RehearsalView');
same('the rehearsal’s list', rview.playlist, 'OnDesk');
same('the rehearsal’s row playing', rview.playlist.playing, 'RowPlaying');
same('a cart sounding in the rehearsal', rview.carts_sounding[0], 'RehearsalSounding');

// What the screens send is what the station takes.
for (const [what, body, schema] of [
  ['a save', { version: 1, name: 'x', play_through: false, rows: [] }, 'PlaylistSave'],
  ['a run', { show: null, playlist: null, next: null, restart: false }, 'RunRequest'],
  ['a new list', { name: 'x', show: null, play_through: false }, 'NewPlaylist'],
]) same(what, body, schema);
const ops = (schemas.CartCommand.oneOf ?? []).flatMap((o) => o.properties?.op?.enum ?? []);
for (const op of ['playlist_next', 'playlist_stop', 'playlist_cue']) {
  const ok = ops.includes(op);
  console.log(ok ? 'PASS' : 'FAIL', `the carts' commands have ${op}`);
  if (!ok) bad += 1;
}
console.log(bad ? `\n${bad} failed` : '\nall the shapes match');
process.exit(bad ? 1 : 0);
