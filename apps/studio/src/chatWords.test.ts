// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// Settings > Blocked words in the chat (1.4; ADR-0304, point 8): who keeps the list, what a line
// becomes, what a save sends (the change, never the list), what the panel says and when Save
// waits, and the panel rendered from a list. The sentences about matching are the chat's own
// rules, held on the station's side by the tests of `crates/chat/src/rules.rs` with the same
// examples.
import { render } from 'svelte/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { panel } from '../../../packages/ui/panels.ts';
import Settings from './settings/Settings.svelte';
import ChatWords from './settings/ChatWords.svelte';
import { ApiError, type Me } from './lib/api.ts';
import {
  WORDS,
  boxText,
  canMatch,
  canSave,
  countWords,
  draftProblems,
  draftWords,
  freshFor,
  keepsWordsLeftOut,
  keptProblem,
  mayEditChatWords,
  othersChanged,
  readDraft,
  readWords,
  saveWords,
  savedWords,
  tidyEntry,
  withoutEntries,
} from './lib/chatWords.ts';
import { takeWords, words } from './lib/chatWords.svelte.ts';

const staff = (role: Me['role']): Me => ({ kind: 'staff', role, account: { id: 'a', username: 'u', name: 'N', role, disabled_ms: null, created_ms: 1 } });
const key: Me = { kind: 'station', role: 'admin' };

describe('who keeps the list', () => {
  it('an admin, a producer, a presenter and the station key; not a screener, and nobody unknown', () => {
    expect(mayEditChatWords(key)).toBe(true);
    expect(mayEditChatWords(staff('admin'))).toBe(true);
    expect(mayEditChatWords(staff('producer'))).toBe(true);
    expect(mayEditChatWords(staff('presenter'))).toBe(true);
    expect(mayEditChatWords(staff('screener'))).toBe(false);
    expect(mayEditChatWords(null)).toBe(false);
    expect(mayEditChatWords(undefined)).toBe(false);
  });
});

describe('a line', () => {
  it('is tidied as the station tidies it: its ends, the spaces between its words, its capitals', () => {
    expect(tidyEntry('  Councillor   Smith ')).toBe('councillor smith');
    expect(tidyEntry('NUMPTY')).toBe('numpty');
    expect(tidyEntry(' \t ')).toBe('');
    // A tab or a no-break space between two words, as a pasted list has them, is one space: a
    // phrase matches as it is written, and a message is typed with plain spaces.
    expect(tidyEntry('on\tsale')).toBe('on sale');
    expect(tidyEntry('on sale')).toBe('on sale');
  });

  // ADR-0304 point 10: a word with punctuation in it matches as a phrase does, so it is taken.
  it('takes a word with punctuation in it, and not punctuation alone', () => {
    for (const can of ['numpty', 'on sale', 'bampot 9', 'mr. smith', 'glaikit', 'tèarmann', 'half-wit', 'f*ck', "o'neill", 'kettle.fm', '@numpty'])
      expect(canMatch(can), can).toBe(true);
    for (const never of ['', '!!', '***', '. .', '-']) expect(canMatch(never), never).toBe(false);
  });
});

describe('the box', () => {
  const saved = ['numpty', 'scab'];

  it('with the saved list in it has nothing to save', () => {
    const d = readDraft(boxText(saved), saved);
    expect(d.entries).toEqual(saved);
    expect(d.dirty).toBe(false);
    expect(canSave(d)).toBe(false);
    expect(draftWords(d)).toBe('Saved: the box holds the list as the chat uses it.');
    expect(countWords(d, 2000)).toBe('2 of 2,000');
    expect(draftWords(readDraft('', []))).toBe('The list is empty.');
  });

  it('takes a pasted list: blank lines and repeats are left out, and only the change is sent', () => {
    // Pasted from a document: Windows line ends, a blank line, capitals, a repeat, a last line break.
    const d = readDraft('numpty\r\nBampot\r\n\r\n  On   Sale \r\nbampot\r\nglaikit\r\n', saved);
    expect(d.entries).toEqual(['numpty', 'bampot', 'on sale', 'glaikit']);
    expect([d.blank, d.repeats]).toEqual([1, 1]);
    // What a save sends: what the box added and what it took out. `numpty`, left alone, is in
    // neither, so someone else's change to it would stand.
    expect(d.add).toEqual(['bampot', 'on sale', 'glaikit']);
    expect(d.remove).toEqual(['scab']);
    expect(d.dirty).toBe(true);
    expect(canSave(d)).toBe(true);
    expect(draftWords(d)).toBe('Not saved yet: 3 to add, 1 to remove. 1 blank line and 1 repeat are left out.');
    expect(countWords(d, 2000)).toBe('4 of 2,000');
  });

  it('is not unsaved for a blank line, a repeat or a capital alone', () => {
    const d = readDraft('Numpty\n\nscab\nSCAB\n', saved);
    expect(d.dirty).toBe(false);
    expect(draftWords(d)).toBe('Saved: the box holds the list as the chat uses it. 1 blank line and 1 repeat are left out.');
    expect(draftWords(readDraft('numpty\nscab\n\n', saved))).toContain('1 blank line is left out.');
  });

  it('waits to save a line of punctuation alone, and says which and why', () => {
    const d = readDraft('numpty\nscab\nhalf-wit\n!!\n***\nbampot', saved);
    expect(d.never).toEqual(['!!', '***']);
    expect(canSave(d)).toBe(false);
    expect(draftProblems(d)).toEqual(['These lines have no letter or digit, so they would hold far too much: “!!”, “***”. Take them out.']);
    // Taken out, the rest can be saved, half-wit with it.
    const fixed = readDraft(withoutEntries('numpty\nscab\nhalf-wit\n!!\n***\nbampot', d.never), saved);
    expect(fixed.entries).toEqual(['numpty', 'scab', 'half-wit', 'bampot']);
    expect(canSave(fixed)).toBe(true);
    expect(draftProblems(fixed)).toEqual([]);
    expect(draftProblems(readDraft('numpty\nscab\n!!', saved))[0]).toContain('This line has no letter or digit');
  });

  it('says so of an entry already in the list with no letter or digit, without holding the save back', () => {
    // Set through the settings document, which does not check entries.
    const d = readDraft('numpty\n!!\nbampot', ['!!', 'numpty']);
    expect(d.never).toEqual([]);
    expect(d.neverKept).toEqual(['!!']);
    expect(keptProblem(d)).toBe('Already in the list, with no letter or digit, so each matches nothing: “!!”.');
    expect(canSave(d)).toBe(true);
    expect(keptProblem(readDraft('numpty', ['numpty']))).toBe('');
  });

  it('waits to save a line that is too long, and a list past the limit', () => {
    const long = 'a'.repeat(101);
    const d = readDraft(`numpty\nscab\n${long}`, saved);
    expect(d.long).toEqual([long]);
    expect(canSave(d)).toBe(false);
    expect(draftProblems(d)[0]).toBe(`A line is at most 100 characters: “${'a'.repeat(40)}…” is longer.`);
    expect(canSave(readDraft(`numpty\nscab\n${'a'.repeat(100)}`, saved))).toBe(true);

    const many = Array.from({ length: 2003 }, (_, i) => `w${i}`);
    const over = readDraft(boxText(many), saved);
    expect(over.over).toBe(3);
    expect(canSave(over)).toBe(false);
    expect(draftProblems(over)).toEqual(['The list holds at most 2,000 words and phrases. Take out 3.']);
    expect(countWords(over, 2000)).toBe('2,003 of 2,000');
  });

  it('is not filled by a list that arrives after someone has typed in it', () => {
    // Back in Settings the list is read again while the box can already be typed in.
    expect(freshFor('numpty\nscab', 'numpty\nscab')).toBe(true);
    expect(freshFor('numpty\nscab', 'numpty\nscab\nb')).toBe(false);
  });

  it('names at most five lines, and says how many more', () => {
    const d = readDraft(Array.from({ length: 7 }, (_, i) => '-'.repeat(i + 1)).join('\n'), []);
    expect(draftProblems(d)[0]).toContain('“-----” and 2 more.');
  });
});

describe('a save', () => {
  it('says what it came to and when the chat uses it', () => {
    expect(savedWords({ added: 3, removed: 1 }, { added: [], removed: [] })).toBe('Saved: 3 added, 1 removed. The chat uses the new list from the next message.');
    expect(savedWords({ added: 0, removed: 2 }, { added: [], removed: [] })).toBe('Saved: 2 removed. The chat uses the new list from the next message.');
    expect(savedWords({ added: 0, removed: 0 }, { added: [], removed: [] })).toBe('Nothing to change: the list already had it so.');
  });

  it('says what someone else changed meanwhile, which the box now shows', () => {
    // This box held numpty, scab and bampot; the saved list has glaikit too, and no scab.
    const others = othersChanged(['numpty', 'scab', 'bampot'], ['bampot', 'glaikit', 'numpty']);
    expect(others).toEqual({ added: ['glaikit'], removed: ['scab'] });
    expect(savedWords({ added: 1, removed: 0 }, others)).toBe(
      'Saved: 1 added. The chat uses the new list from the next message. While you were editing, someone else added “glaikit” and took out “scab”: the box now shows the list with their changes.',
    );
    expect(othersChanged(['numpty'], ['numpty'])).toEqual({ added: [], removed: [] });
  });
});

describe('the station', () => {
  afterEach(() => vi.unstubAllGlobals());

  function station(answer: (method: string, body: unknown) => Response) {
    const calls: { method: string; url: string; body?: unknown }[] = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string, init?: RequestInit) => {
        const body = init?.body ? JSON.parse(String(init.body)) : undefined;
        calls.push({ method: init?.method ?? 'GET', url, body });
        return answer(init?.method ?? 'GET', body);
      }),
    );
    return calls;
  }
  const json = (v: unknown, status = 200) => new Response(JSON.stringify(v), { status });

  it('is read at the route that holds the list alone, and sent the change, never the list or another setting', async () => {
    const calls = station((method) => json(method === 'GET' ? { words: ['numpty', 'scab'], limit: 2000, entry_chars: 100 } : { words: ['bampot', 'numpty'], limit: 2000, entry_chars: 100, added: 1, removed: 1 }));
    expect((await readWords()).words).toEqual(['numpty', 'scab']);
    const d = readDraft('numpty\nbampot', ['numpty', 'scab']);
    const saved = await saveWords(d.add, d.remove);
    expect(saved.words).toEqual(['bampot', 'numpty']);
    expect(calls.map((c) => c.method)).toEqual(['GET', 'POST']);
    for (const c of calls) {
      expect(c.url).toContain('/api/v1/chat/blocked-words');
      expect(c.url).not.toContain('/admin/');
    }
    expect(calls[1]!.body).toEqual({ add: ['bampot'], remove: ['scab'] });
  });

  it('passes on the station’s own sentence when it refuses', async () => {
    station(() => json({ error: "Only an admin, a producer or a presenter can change the chat's blocked words." }, 403));
    const refused = await readWords().then(
      () => null,
      (e: unknown) => e,
    );
    expect(refused).toBeInstanceOf(ApiError);
    expect((refused as ApiError).status).toBe(403);
    expect((refused as ApiError).message).toContain('Only an admin, a producer or a presenter');
  });

  it('has no list on a station older than 1.4, or behind something that answers every address', async () => {
    station(() => new Response('', { status: 404 }));
    expect(await readWords().catch((e: ApiError) => e.status)).toBe(404);
    expect(await keepsWordsLeftOut()).toBe(false);
    station(() => new Response('<html>Sign in</html>', { status: 200 }));
    expect(await readWords().catch((e: ApiError) => e.status)).toBe(404);
    expect(await keepsWordsLeftOut()).toBe(false);
    station(() => json({ words: [], limit: 2000, entry_chars: 100 }));
    expect(await keepsWordsLeftOut()).toBe(true);
  });
});

describe('the panel', () => {
  const list = { words: ['numpty', 'scab'], limit: 2000, entry_chars: 100 };
  const tag = (body: string, name: string) => body.match(new RegExp(`<[^>]*data-words="${name}"[^>]*>`))?.[0] ?? '';

  it('is registered under its name', () => {
    expect(panel('settings.chat-words').what).toContain('held for a moderator');
  });

  it('shows the list one to a line, the count against the limit, and what a match does', () => {
    const { body } = render(ChatWords, { props: { initial: list } });
    expect(body).toContain('data-panel="settings.chat-words"');
    expect(body).toContain(WORDS.title);
    expect(body).toMatch(/<textarea[^>]*data-words="box"[^>]*>\n?numpty\nscab<\/textarea>/);
    expect(body).toMatch(/data-words="count"[^>]*>2 of 2,000</);
    // What actually happens, in the panel itself and not behind a hover.
    expect(body).toContain('is held for a moderator');
    expect(body).toContain('listeners do not see it unless a moderator releases it');
    for (const rule of WORDS.rules) expect(body, rule).toContain(rule);
    expect(WORDS.rules.join(' ')).toContain('A word of letters and digits matches a whole word');
    expect(WORDS.rules.join(' ')).toContain('A phrase, or a word with punctuation in it, matches that run of text');
    expect(WORDS.rules.join(' ')).toContain('Staff and chat moderators are not filtered');
    // Nothing to save yet.
    expect(tag(body, 'save')).toContain('disabled');
    expect(tag(body, 'discard')).toContain('disabled');
    expect(tag(body, 'state')).not.toContain('unsaved');
    expect(body).not.toContain('data-words="problems"');
  });

  it('keeps what was typed when Settings is left, and says on the way back that it is not saved', () => {
    render(ChatWords, { props: { initial: list } });
    // Typed, then Esc or a tab's key takes Settings off the page: the box is in a store.
    words.text = 'numpty\nscab\nbampot\n';
    const { body } = render(ChatWords, { props: {} });
    expect(body).toMatch(/<textarea[^>]*>\n?numpty\nscab\nbampot\n<\/textarea>/);
    expect(tag(body, 'state')).toContain('unsaved');
    expect(body).toContain('Not saved yet: 1 to add.');
    expect(body).toMatch(/data-words="count"[^>]*>3 of 2,000</);
    expect(tag(body, 'save')).not.toContain('disabled');
    expect(tag(body, 'discard')).not.toContain('disabled');
  });

  it('holds Save back for a line of punctuation alone, and offers to take it out', () => {
    takeWords(list);
    words.text = 'numpty\nscab\n!!';
    const { body } = render(ChatWords, { props: {} });
    expect(body).toContain('data-words="problems"');
    expect(body).toContain('This line has no letter or digit');
    expect(body).toContain('data-words="take-out"');
    expect(tag(body, 'save')).toContain('disabled');
    expect(tag(body, 'box')).toContain('aria-invalid="true"');
  });

  it('draws nothing on a station that has no such route, and says so while it loads', () => {
    takeWords(list);
    words.missing = true;
    expect(render(ChatWords, { props: {} }).body).not.toContain('data-panel');
    words.missing = false;
    words.base = null;
    const loading = render(ChatWords, { props: {} }).body;
    expect(loading).toContain('Loading the blocked words…');
    expect(loading).not.toContain('<textarea');
  });

  it('is in Settings for an admin, a producer, a presenter and the station key, and not for a screener', () => {
    const drawn = (me: Me | null | undefined) => render(Settings, { props: { me, initial: null, initialHolds: null } }).body.includes('data-panel="settings.chat-words"');
    expect(drawn(staff('admin'))).toBe(true);
    expect(drawn(staff('producer'))).toBe(true);
    expect(drawn(staff('presenter'))).toBe(true);
    expect(drawn(key)).toBe(true);
    expect(drawn(staff('screener'))).toBe(false);
    // Not before the station has said who the window is.
    expect(drawn(undefined)).toBe(false);
  });

  it('stands after the admin’s chat panel and before Your show, so a presenter finds it without the admin’s settings', () => {
    const order = (me: Me) => [...render(Settings, { props: { me, initial: null, initialHolds: null } }).body.matchAll(/<section[^>]*data-panel="([^"]+)"/g)].map((m) => m[1]);
    const admin = order(staff('admin'));
    expect(admin).toContain('settings.chat-pictures');
    expect(admin.indexOf('settings.chat-words')).toBeGreaterThan(admin.indexOf('settings.chat-pictures'));
    const presenter = order(staff('presenter'));
    expect(presenter).not.toContain('settings.chat-pictures');
    expect(presenter).not.toContain('settings.staff');
    expect(presenter.indexOf('settings.chat-words')).toBeLessThan(presenter.indexOf('settings.my-show'));
  });
});
