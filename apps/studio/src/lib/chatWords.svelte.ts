// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// Settings > Blocked words (1.4): the box as it stands, kept here and not in the panel. Settings
// is taken off the page by Esc, by a tab's key and by a click on a tab, and a list that someone
// has half typed must still be there, said to be unsaved, when they come back. A change of
// station empties it (ADR-0285): one station's words are never shown on, or sent to, another.

import { ENTRY_CHARS, WORDS_LIMIT, boxText, type WordsView } from './chatWords.ts';
import { onStationChange } from './reset.ts';

/** What `words` is when the page first loads. */
const fresh = () => ({
  /** The list as the station last gave it; null until it has been read. */
  base: null as string[] | null,
  /** The box as typed. */
  text: '',
  /** The station's limits, sent with the list. */
  limit: WORDS_LIMIT,
  entryChars: ENTRY_CHARS,
  /** The station has no such route (older than 1.4): the panel is not drawn. */
  missing: false,
});

export const words = $state(fresh());

/** Take the list as the station gives it: the box now shows it, and nothing is unsaved. */
export function takeWords(v: WordsView): void {
  words.base = [...v.words];
  words.text = boxText(v.words);
  words.limit = v.limit || WORDS_LIMIT;
  words.entryChars = v.entry_chars || ENTRY_CHARS;
  words.missing = false;
}

onStationChange('chat words', () => {
  Object.assign(words, fresh());
});
