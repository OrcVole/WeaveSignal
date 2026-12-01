// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// A pulled source (1.2, PLAN 17b): a stream the station opens itself, from an address kept with
// the show's key, while the show's door is open. It then stands by on the desk like any host's
// own studio. The station checks the address when it is saved (crates/proto/src/pull.rs and
// `check_pull_url`); the checks here are the same ones that need no network, so a slip is said
// under the field as it is typed, and the station's own refusals are put into plainer words.

import type { SourceNow } from './api.ts';
import { clockWords } from './hosts.ts';

export type PullKind = 'http' | 'hls' | 'srt';

export const PULL_KIND_WORD: Record<PullKind, string> = {
  http: 'Icecast or other audio over the web',
  hls: 'HLS (a playlist)',
  srt: 'SRT: the station calls it',
};

export const PULL_URL_MAX = 2048;

/** What kind of stream an address is, as the station will read it; null while it is not one. */
export function pullKindOf(raw: string): PullKind | null {
  const u = raw.trim();
  const m = /^(https?|srt):\/\/[^/?#\s]+/i.exec(u);
  if (!m) return null;
  if (m[1].toLowerCase() === 'srt') return 'srt';
  const path = u.slice(m[0].length).split(/[?#]/)[0];
  return path.toLowerCase().endsWith('.m3u8') ? 'hls' : 'http';
}

/** What is wrong with an address, before the station is asked; null when it may be sent. */
export function pullProblem(raw: string): string | null {
  const u = raw.trim();
  if (!u) return 'Give the stream’s address, for example https://radio.example.org/live.mp3.';
  if (u.length > PULL_URL_MAX) return 'An address is at most 2,048 characters.';
  if (/\s/.test(u)) return 'An address has no spaces.';
  if (!/^(https?|srt):\/\//i.test(u)) return 'Start the address with http://, https:// or srt://.';
  const rest = u.replace(/^[a-z]+:\/\//i, '');
  const authority = rest.split(/[/?#]/)[0];
  if (!authority) return 'The address has no server name.';
  if (authority.includes('@')) return 'Leave out the user name and password: the station cannot keep them. Use a stream that needs none.';
  if (/^srt:/i.test(u)) {
    if (!/:\d{1,5}$/.test(authority)) return 'An srt:// address needs a port, for example srt://studio.example.org:9000.';
    const pass = passphraseProblem(u);
    if (pass) return pass;
  }
  return null;
}

/** What the station and the studio say of a passphrase with an `&` in it (review N2). */
const AMPERSAND = 'Part of the address after the passphrase has no “=”, so the passphrase may hold an “&”. Write each & in it as %26 (and each % as %25).';

/** An SRT passphrase typed in the address (1.4, ADR-0298), checked as the station checks it: once,
 *  10 to 79 characters (SRT counts bytes), and `pbkeylen` 16, 24 or 32. The words never repeat it. */
function passphraseProblem(u: string): string | null {
  const query = u.split('?')[1]?.split('#')[0] ?? '';
  const raw = query ? query.split('&') : [];
  const pairs = raw.map((p) => p.split('='));
  // A name is read as the station reads it: decoded, whatever its case (`pass%70hrase`).
  const name = (k: string) => {
    try {
      return decodeURIComponent(k).toLowerCase();
    } catch {
      return k.toLowerCase();
    }
  };
  const given = pairs.filter(([k]) => name(k) === 'passphrase').map(([, v]) => v ?? '');
  if (given.length > 1) return 'Give the passphrase once in the address.';
  // An `&` typed inside the passphrase splits it, and its tail would stay in the kept address.
  if (given.length === 1 && raw.some((p) => p !== '' && !p.includes('='))) return AMPERSAND;
  const len = pairs.find(([k]) => name(k) === 'pbkeylen')?.[1];
  if (len !== undefined && !['16', '24', '32'].includes(len)) return 'The key length (pbkeylen) is 16, 24 or 32.';
  if (given.length === 1) {
    let pass = given[0];
    try {
      pass = decodeURIComponent(pass);
    } catch {
      /* the station decodes it the same way, keeping a malformed escape as it is */
    }
    const bytes = new TextEncoder().encode(pass).length;
    if (bytes < 10 || bytes > 79) return 'An SRT passphrase is 10 to 79 characters. Check it with the partner who sent it.';
  }
  return null;
}

/** What the show editor says of a pull's passphrase (1.4): it is kept and never shown, or the
 *  station can no longer read it. Null when there is none. */
export function passphraseWords(p: 'kept' | 'unreadable' | null | undefined): string | null {
  if (p === 'kept') return 'Passphrase kept. The station never shows it again.';
  if (p === 'unreadable') return 'The station can no longer read this pull’s passphrase (its token key changed), so it is not pulled. End the key below and pull the address again with the passphrase in it.';
  return null;
}

/** The station's refusal of an address, in plainer words where its sentence is a known one;
 *  any other sentence is shown as the station gave it. */
export function pullRefusal(message: string): string {
  const m = message.trim();
  if (/inside the station's own network/i.test(m)) return 'That address is inside the station’s own network, which the station does not open. Use the stream’s public address.';
  if (/passphrase is 10 to 79/i.test(m)) return 'An SRT passphrase is 10 to 79 characters. Check it with the partner who sent it.';
  if (/passphrase once/i.test(m)) return 'Give the passphrase once in the address.';
  if (/%26/.test(m)) return AMPERSAND;
  if (/pbkeylen/i.test(m)) return 'The key length (pbkeylen) is 16, 24 or 32.';
  if (/passphrase is wrong/i.test(m)) return 'The station reached the listener, but the passphrase is wrong, or the listener wants none. Check it with the partner, then end the key and pull again.';
  if (/does not resolve/i.test(m)) return `${m.charAt(0).toUpperCase()}${m.slice(1).replace(/`/g, '')}.`;
  if (/must be a listener/i.test(m)) return 'The station calls an SRT address, so the other end must be listening. Leave mode out of the address, or set mode=caller.';
  if (/user name or password/i.test(m)) return 'Leave out the user name and password: the station cannot keep them. Use a stream that needs none.';
  return m ? `${m.charAt(0).toUpperCase()}${m.slice(1)}${/[.!?]$/.test(m) ? '' : '.'}` : 'The station refused that address.';
}

export interface PullStatus {
  /** `on_air`, `standby`, `test`, `trying` (the door is open and nothing has arrived), `closed`
   *  (outside the show's door: the station is not trying). */
  state: 'on_air' | 'standby' | 'test' | 'trying' | 'closed';
  /** One line on where it stands. */
  words: string;
}

/** Where a pull stands, from what the station lists of its key now. */
export function pullStatus(now: SourceNow | null | undefined, zone: string): PullStatus {
  if (!now) return { state: 'closed', words: 'Not open now. The station opens it before the show’s time, and it stands by until then.' };
  const fmt = now.format ? ` · ${now.format}` : '';
  if (now.state === 'on_air') return { state: 'on_air', words: `On air${fmt}` };
  if (now.state === 'standby') return { state: 'standby', words: `Open and standing by on the desk${fmt}` };
  if (now.state === 'test') return { state: 'test', words: `Open as a private test${fmt}` };
  const until = now.door_closes_ms != null ? ` It keeps trying until ${clockWords(now.door_closes_ms, zone)}.` : '';
  return { state: 'trying', words: `Nothing arrives from the address yet.${until}` };
}
