// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// Who the window runs as (ADR-0127), when the station was away as the window opened: the ask is
// marked unanswered, so the frame asks again when the station's view arrives (the Windows VM dry
// run, 2026-12-08: an admin's window kept no Keys or Library tabs until it was restarted; 1.4.0
// the same). An answer, a refusal or an older station's 404 is kept, and asks nothing more.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import * as api from './lib/api.ts';
import { FieldError, type Me } from './lib/api.ts';
import { account, loadMe } from './lib/account.svelte.ts';

vi.mock('./lib/api.ts', async (orig) => ({ ...(await orig<typeof api>()), whoAmI: vi.fn() }));

const asKey: Me = { kind: 'station', role: 'admin' };

beforeEach(() => {
  vi.mocked(api.whoAmI).mockReset();
  account.me = null;
  account.loaded = false;
  account.unanswered = false;
  account.ended = null;
});

describe('asking who this window is', () => {
  it('marks a station that did not answer, and clears the mark when it does', async () => {
    vi.mocked(api.whoAmI).mockRejectedValueOnce(new TypeError('error sending request'));
    await loadMe();
    expect(account).toMatchObject({ me: null, loaded: true, unanswered: true });
    vi.mocked(api.whoAmI).mockResolvedValueOnce(asKey);
    await loadMe();
    expect(account).toMatchObject({ me: asKey, unanswered: false });
  });

  it('counts a 5xx as no answer', async () => {
    vi.mocked(api.whoAmI).mockRejectedValueOnce(new FieldError(502, 'Bad Gateway', null));
    await loadMe();
    expect(account.unanswered).toBe(true);
  });

  it('keeps a 4xx as the answer', async () => {
    for (const status of [401, 403, 404]) {
      vi.mocked(api.whoAmI).mockRejectedValueOnce(new FieldError(status, 'no', null));
      await loadMe();
      expect(account.unanswered).toBe(false);
    }
  });
});
