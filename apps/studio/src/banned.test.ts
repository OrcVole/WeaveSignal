// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// BANNED BEFORE in the screener's words (ADR-0069), the chat's ban included (1.4, ADR-0304).
import { describe, expect, it } from 'vitest';
import { bannedNotice, bannedWhere } from './lib/banned.ts';

const ban = { date: '2026-11-20', reason: 'Abuse or harassment' };

describe('BANNED BEFORE in words', () => {
  it('says nothing when nothing was banned', () => {
    expect(bannedWhere({ banned_before: null })).toBeNull();
    expect(bannedNotice({ banned_before: null, phone: null })).toBeNull();
  });

  it('names the station list’s ban and a number’s ban as before', () => {
    expect(bannedWhere({ banned_before: ban })).toBe('the account banned 2026-11-20');
    expect(bannedWhere({ banned_before: ban, phone: { number: '···0123', withheld: false, can_ban: true } })).toBe('the number banned 2026-11-20');
    expect(bannedNotice({ banned_before: ban })).toEqual({
      heading: 'Banned before, 2026-11-20',
      text: 'Abuse or harassment. Nothing is on air yet: screen them or drop them.',
    });
  });

  it('says a chat ban came from the chat, with its day and reason, and decides nothing', () => {
    const c = { banned_before: { ...ban, chat: true } };
    expect(bannedWhere(c)).toBe('banned in the chat 2026-11-20');
    const n = bannedNotice(c)!;
    expect(n.heading).toBe('Banned in the chat, 2026-11-20');
    expect(n.text).toContain('Abuse or harassment.');
    expect(n.text).toContain('screen them or drop them');
    expect(n.text).not.toMatch(/refus|blocked|cannot call/i);
  });
});
