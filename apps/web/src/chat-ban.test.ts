// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// A call carries the caller's chat session when they are signed in to the chat (1.4, ADR-0304),
// and the lobby says so.
import { describe, expect, it } from 'vitest';
import { CHAT_BANS_CHECKED, request, withChatSession } from './lib/lobby.ts';

const lim = { name_max: 40, topic_max: 120 };
const form = request({ name: 'Tavish', topic: 'The buses', consent: true }, lim, 'v1')!;

describe('a call and the chat sign-in', () => {
  it('carries the chat session when there is one', () => {
    const session = `rsc_${'0123456789abcdef'.repeat(4)}`;
    expect(withChatSession(form, session)).toEqual({ ...form, chat_session: session });
  });

  it('sends no chat session field at all when signed out', () => {
    expect(withChatSession(form, null)).toEqual(form);
    expect('chat_session' in withChatSession(form, null)).toBe(false);
    expect('chat_session' in withChatSession(form, '')).toBe(false);
  });

  it('tells the caller that a signed-in call is checked against the chat’s bans', () => {
    expect(CHAT_BANS_CHECKED).toContain('signed in to the chat');
    expect(CHAT_BANS_CHECKED).toContain("chat's bans");
  });
});
