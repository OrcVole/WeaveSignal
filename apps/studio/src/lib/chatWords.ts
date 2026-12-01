// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// Settings > Blocked words (1.4; ADR-0304, point 8): the chat's own list of words and phrases,
// kept by an admin, a producer or a presenter in a box, one to a line. This file is the box's
// rules as pure functions (what a line becomes, what a save sends, what the panel says), and the
// two calls to the station. The station stays the authority: it tidies every entry again, and
// refuses what it will not keep with its own sentence.
//
// A save sends what was changed since the list was read (`add`, `remove`), never the list. So
// two people who edit at once both keep their words, and nothing else of the chat's settings is
// read or written from here: the route (`/api/v1/chat/blocked-words`) holds the list alone.

import { ApiError, headers, netFetch, type Me } from './api.ts';
import { chatBase } from './chat.svelte.ts';

/** The limits until the station has said its own (it sends both with the list). */
export const WORDS_LIMIT = 2000;
export const ENTRY_CHARS = 100;

/** An admin, a producer or a presenter keeps the list, and so does the station key, which is an
 *  admin. A screener does not; the station refuses anyone else whatever the window draws. */
export function mayEditChatWords(me: Me | null | undefined): boolean {
  return !!me && (me.kind === 'station' || me.role === 'admin' || me.role === 'producer' || me.role === 'presenter');
}

// What the station counts as a space between words (Unicode White_Space, as Rust's
// `split_whitespace` has it), so the box tidies a line exactly as the station will: a tab and a
// no-break space, which a list pasted from a spreadsheet or a web page carries, among them.
const SPACE = /[\t-\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+/u;
const LINE = /\r\n|\r|\n/;
/** Letters and digits, as the station's filter splits a message into words (Rust's
 *  `char::is_alphanumeric`). */
const LETTER_OR_DIGIT = /[\p{Alphabetic}\p{N}]/u;

/** An entry as the station keeps it: no spaces at its ends, one space between its words, lower
 *  case (`tidy_station_entry` in `crates/chat/src/rules.rs`). */
export function tidyEntry(raw: string): string {
  return raw.split(SPACE).filter(Boolean).join(' ').toLowerCase();
}

/** Whether the station takes a tidied entry (`station_entry_can_match`): any with a letter or a
 *  digit in it. A word of letters and digits alone is compared with the message's words; anything
 *  else (a space, `half-wit`, `o'neill`) is looked for as a run of text, as a phrase is (1.4,
 *  ADR-0304 point 10). Punctuation alone (`!!`) would hold too much, so it is not taken. */
export function canMatch(entry: string): boolean {
  return LETTER_OR_DIGIT.test(entry);
}

/** The box's lines; the empty one a last line break leaves is not a line. */
function linesOf(text: string): string[] {
  const lines = text.split(LINE);
  if (lines.at(-1) === '') lines.pop();
  return lines;
}

/** What the box holds, read against the list as the station last gave it. */
export interface Draft {
  /** The entries, tidied, each once, in the order typed. */
  entries: string[];
  /** Lines with nothing on them: left out. */
  blank: number;
  /** Lines that repeat an entry above them (capitals and spaces apart): left out. */
  repeats: number;
  /** Entries the list does not have yet: what a save adds. */
  add: string[];
  /** Entries of the list that the box no longer has: what a save removes. */
  remove: string[];
  /** Entries to add with no letter or digit: the station refuses them, so Save waits. */
  never: string[];
  /** Entries already in the list with no letter or digit: said, and offered for removal. */
  neverKept: string[];
  /** Entries to add that are longer than the station takes. */
  long: string[];
  /** How many entries past the limit; 0 within it. */
  over: number;
  /** There is something to save. */
  dirty: boolean;
}

export function readDraft(text: string, base: readonly string[], limit = WORDS_LIMIT, entryChars = ENTRY_CHARS): Draft {
  const seen = new Set<string>();
  const entries: string[] = [];
  let blank = 0;
  let repeats = 0;
  for (const line of linesOf(text)) {
    const entry = tidyEntry(line);
    if (entry === '') blank++;
    else if (seen.has(entry)) repeats++;
    else {
      seen.add(entry);
      entries.push(entry);
    }
  }
  const had = new Set(base);
  const add = entries.filter((e) => !had.has(e));
  const remove = base.filter((e) => !seen.has(e));
  return {
    entries,
    blank,
    repeats,
    add,
    remove,
    never: add.filter((e) => !canMatch(e)),
    neverKept: entries.filter((e) => had.has(e) && !canMatch(e)),
    long: add.filter((e) => [...e].length > entryChars),
    over: Math.max(0, entries.length - limit),
    dirty: add.length > 0 || remove.length > 0,
  };
}

/** Whether a save can go: there is a change, and nothing in it that the station would refuse. */
export function canSave(d: Draft): boolean {
  return d.dirty && d.never.length === 0 && d.long.length === 0 && d.over === 0;
}

/** Whether a list that was asked for while the box held `asked` may still be put in the box:
 *  only if nobody has typed in it since. The box can be typed in while the list is being read
 *  again (a return to Settings), and an answer that arrives after a keystroke would wipe it. */
export const freshFor = (asked: string, now: string): boolean => asked === now;

/** The box as the station's list fills it: one entry to a line. */
export const boxText = (words: readonly string[]): string => words.join('\n');

/** The box without the lines that say one of these entries. */
export function withoutEntries(text: string, entries: readonly string[]): string {
  const gone = new Set(entries);
  return linesOf(text)
    .filter((line) => !gone.has(tidyEntry(line)))
    .join('\n');
}

const count = (n: number): string => n.toLocaleString('en-GB');
const plural = (n: number, one: string, many: string): string => `${count(n)} ${n === 1 ? one : many}`;
/** `“half-wit”, “f*ck” and 3 more`: at most five named. */
function named(entries: readonly string[]): string {
  const shown = entries.slice(0, 5).map((e) => `“${e.length > 40 ? `${e.slice(0, 40)}…` : e}”`);
  const more = entries.length - shown.length;
  return more > 0 ? `${shown.join(', ')} and ${count(more)} more` : shown.join(', ');
}

/** `214 of 2,000`: the entries the box holds against the most the list takes. */
export function countWords(d: Draft, limit = WORDS_LIMIT): string {
  return `${count(d.entries.length)} of ${count(limit)}`;
}

/** What the panel says, in sentences the tests hold to the chat's own rules
 *  (`crates/chat/src/rules.rs`: `judge`, `station_word`; its tests name each line). */
export const WORDS = {
  title: 'Blocked words in the chat',
  /** What happens to a message that matches. */
  held: 'A message with one of these words or phrases is held for a moderator. It waits in Needs you on the Screener tab, and listeners do not see it unless a moderator releases it. The person who sent it sees it as waiting.',
  label: 'One word or phrase on each line',
  rules: [
    'Capitals do not matter.',
    'A word of letters and digits matches a whole word: “numpty” holds “you numpty!” but not “numpties”.',
    'A phrase, or a word with punctuation in it, matches that run of text wherever it appears, inside longer words too: “on sale” also holds “season sales”, and “half-wit” holds “half-witted”.',
    "Punctuation matches only as it is typed: “o'neill” with a straight apostrophe does not hold “o’neill” with a curly one, so add both if both are typed. A line of punctuation alone would hold too much, so it is not taken.",
    'Staff and chat moderators are not filtered. Messages already in the room stay.',
    'The chat’s own filter for abuse stays on beside this list.',
  ],
  save: 'Save changes',
  discard: 'Discard changes',
  takeOut: 'Take these lines out',
  /** After a save: when the new list is in force. */
  inForce: 'The chat uses the new list from the next message.',
} as const;

/** One line on where the box stands: what a save would do, and what is left out of it. */
export function draftWords(d: Draft): string {
  const left = [d.blank > 0 ? plural(d.blank, 'blank line', 'blank lines') : '', d.repeats > 0 ? plural(d.repeats, 'repeat', 'repeats') : ''].filter(Boolean);
  const out = left.length ? ` ${left.join(' and ')} ${d.blank + d.repeats === 1 ? 'is' : 'are'} left out.` : '';
  if (!d.dirty) return `${d.entries.length === 0 ? 'The list is empty.' : 'Saved: the box holds the list as the chat uses it.'}${out}`;
  const doing = [d.add.length > 0 ? `${count(d.add.length)} to add` : '', d.remove.length > 0 ? `${count(d.remove.length)} to remove` : ''].filter(Boolean);
  return `Not saved yet: ${doing.join(', ')}.${out}`;
}

/** Why Save waits, a sentence each; none when it can go. */
export function draftProblems(d: Draft, limit = WORDS_LIMIT, entryChars = ENTRY_CHARS): string[] {
  const out: string[] = [];
  if (d.never.length > 0) {
    out.push(
      `${d.never.length === 1 ? 'This line has' : 'These lines have'} no letter or digit, so ${d.never.length === 1 ? 'it' : 'they'} would hold far too much: ${named(d.never)}. Take ${d.never.length === 1 ? 'it' : 'them'} out.`,
    );
  }
  if (d.long.length > 0) out.push(`A line is at most ${count(entryChars)} characters: ${named(d.long)} ${d.long.length === 1 ? 'is' : 'are'} longer.`);
  if (d.over > 0) out.push(`The list holds at most ${count(limit)} words and phrases. Take out ${count(d.over)}.`);
  return out;
}

/** Entries already in the saved list with no letter or digit (set through the API, which does
 *  not check them): said, so they can be taken out. Empty when there are none. */
export function keptProblem(d: Draft): string {
  if (d.neverKept.length === 0) return '';
  return `Already in the list, with no letter or digit, so each matches nothing: ${named(d.neverKept)}.`;
}

/** What someone else changed while this box was open: the saved list against what the box held. */
export function othersChanged(sent: readonly string[], saved: readonly string[]): { added: string[]; removed: string[] } {
  const mine = new Set(sent);
  const now = new Set(saved);
  return { added: saved.filter((e) => !mine.has(e)), removed: sent.filter((e) => !now.has(e)) };
}

/** What a save came to, and what someone else changed meanwhile, which is in the box now. */
export function savedWords(saved: { added: number; removed: number }, others: { added: string[]; removed: string[] }): string {
  const did = [saved.added > 0 ? `${count(saved.added)} added` : '', saved.removed > 0 ? `${count(saved.removed)} removed` : ''].filter(Boolean);
  const mine = did.length ? `Saved: ${did.join(', ')}. ${WORDS.inForce}` : 'Nothing to change: the list already had it so.';
  const theirs = [others.added.length > 0 ? `added ${named(others.added)}` : '', others.removed.length > 0 ? `took out ${named(others.removed)}` : ''].filter(Boolean);
  return theirs.length ? `${mine} While you were editing, someone else ${theirs.join(' and ')}: the box now shows the list with their changes.` : mine;
}

// ---- the station ----

/** `GET /api/v1/chat/blocked-words`: the list, tidied and in order, and the two limits. */
export interface WordsView {
  words: string[];
  limit: number;
  entry_chars: number;
}

/** `POST /api/v1/chat/blocked-words`: the list after the change, and what the change came to. */
export interface WordsSaved extends WordsView {
  added: number;
  removed: number;
}

const PATH = '/api/v1/chat/blocked-words';

async function call<T extends WordsView>(method: 'GET' | 'POST', body?: unknown): Promise<T> {
  const res = await netFetch(`${chatBase()}${PATH}`, {
    method,
    headers: headers(body !== undefined),
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new ApiError(res.status, data.error ?? `${res.status} ${res.statusText}`);
  // Something on the way that answers every address (a proxy's page) is not the list.
  if (!Array.isArray(data.words)) throw new ApiError(404, 'This station has no list of blocked words to edit.');
  return data as T;
}

export const readWords = () => call<WordsView>('GET');

/** Send what the box changed. Entries the box left alone are not sent, so someone else's change
 *  to them stands. */
export const saveWords = (add: readonly string[], remove: readonly string[]) => call<WordsSaved>('POST', { add, remove });

/** Whether the station is one that keeps its blocked words when a settings document leaves them
 *  out (1.4, which is the station that has this route). An older one empties the list instead,
 *  so it must go on being sent the document whole. Asked of the station, not read from a version
 *  number; anything but a plain yes is a no. */
export const keepsWordsLeftOut = (): Promise<boolean> =>
  readWords().then(
    () => true,
    () => false,
  );
