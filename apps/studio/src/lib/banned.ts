// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

// BANNED BEFORE in the screener's words (ADR-0069): what was banned, when and why. A ban comes
// from the station's own list, from a phone number's ban (17f), or from the chat (1.4, ADR-0304):
// the chat account the caller was signed in to on the player page when they called. It warns;
// the screener decides.

import type { Caller } from './api.ts';

type Banned = Pick<Caller, 'banned_before' | 'phone'>;

/** The queue row's line under the name: what was banned, and the day. Null when nothing was. */
export function bannedWhere(c: Banned): string | null {
  const b = c.banned_before;
  if (!b) return null;
  if (c.phone) return `the number banned ${b.date}`;
  if (b.chat) return `banned in the chat ${b.date}`;
  return `the account banned ${b.date}`;
}

/** The caller card's notice: its heading and its sentence. Null when nothing was banned. */
export function bannedNotice(c: Banned): { heading: string; text: string } | null {
  const b = c.banned_before;
  if (!b) return null;
  if (b.chat && !c.phone) {
    return {
      heading: `Banned in the chat, ${b.date}`,
      text: `${b.reason}. The chat account they were signed in to when they called is banned. Nothing is on air yet: screen them or drop them.`,
    };
  }
  return { heading: `Banned before, ${b.date}`, text: `${b.reason}. Nothing is on air yet: screen them or drop them.` };
}
