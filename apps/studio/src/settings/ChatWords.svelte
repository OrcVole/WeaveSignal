<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // Settings > Blocked words in the chat (1.4; ADR-0304, point 8): the station's own list of
  // words and phrases, one to a line in a box, for an admin, a producer or a presenter. It edits
  // that list and nothing else of the chat's settings, by a route of its own.
  //
  // It lives in Settings, not on the Desk or the Screener: Settings is in the frame for every
  // role at every step, so a presenter reaches it; a box to type in has no place on a surface
  // where a bare letter fires a cart or mutes a guest, and while Settings is open no bare key
  // reaches the desk; and the list is the station's, as everything else on this page is.
  //
  // The box says what a match does, in the chat's own terms (lib/chatWords.ts holds the
  // sentences, and the chat's tests hold them to its rules). A save sends what the box changed,
  // so two people who edit at once both keep their words; what someone else changed meanwhile is
  // said after the save and shown in the box. The box is kept in a store, so leaving Settings
  // with unsaved lines loses nothing: they are there, said to be unsaved, on the way back.
  // A station older than 1.4 has no such route, and the panel then draws nothing.
  // Panel name `settings.chat-words` (ADR-0070).
  import { onMount, untrack } from 'svelte';
  import { placeError } from '../lib/account.ts';
  import { ApiError } from '../lib/api.ts';
  import {
    WORDS,
    boxText,
    canSave,
    countWords,
    draftProblems,
    freshFor,
    draftWords,
    keptProblem,
    othersChanged,
    readDraft,
    readWords,
    saveWords,
    savedWords,
    withoutEntries,
    type WordsView,
  } from '../lib/chatWords.ts';
  import { takeWords, words } from '../lib/chatWords.svelte.ts';

  let { initial = null }: { initial?: WordsView | null } = $props();

  // A test's list seeds the box once; after that it is the station's.
  const seed = untrack(() => initial);
  if (seed) takeWords(seed);

  let loadError = $state('');
  let error = $state('');
  let note = $state('');
  let busy = $state(false);

  const d = $derived(readDraft(words.text, words.base ?? [], words.limit, words.entryChars));
  const problems = $derived(draftProblems(d, words.limit, words.entryChars));
  const kept = $derived(keptProblem(d));
  /** Lines the button under the problems takes out: the ones with no letter or digit, old or new,
   *  and the ones too long. */
  const inert = $derived([...d.never, ...d.long, ...d.neverKept]);
  /** The box differs from the saved list at all, were it only by a blank line: Discard has work. */
  const differs = $derived(words.base !== null && words.text !== boxText(words.base));

  async function refresh() {
    loadError = '';
    // On a return to Settings the box is already drawn, and can be typed in while the list is on
    // its way. An answer that lands on a box that has changed since is dropped whole: putting it
    // in the box would lose what was typed, and taking it as the saved list alone would make the
    // next save take out what someone else had added.
    const asked = words.text;
    try {
      const v = await readWords();
      if (freshFor(asked, words.text)) takeWords(v);
    } catch (e) {
      if (!freshFor(asked, words.text)) return;
      if (e instanceof ApiError && e.status === 404) words.missing = true;
      else loadError = placeError(e, []).message;
    }
  }

  onMount(() => {
    // Read the list the first time, and again on each return while nothing is unsaved, so that
    // someone else's change is seen. A box with unsaved lines is left as it was typed: its save
    // still sends only what it changed.
    if (seed === null && (words.base === null || !d.dirty)) void refresh();
  });

  function typed() {
    note = '';
    error = '';
  }

  function discard() {
    if (words.base) words.text = boxText(words.base);
    typed();
  }

  function takeOut() {
    words.text = withoutEntries(words.text, inert);
    typed();
  }

  async function onSave(e: SubmitEvent) {
    e.preventDefault();
    if (busy || !canSave(d)) return;
    busy = true;
    error = '';
    note = '';
    const sent = d.entries;
    try {
      const saved = await saveWords(d.add, d.remove);
      const others = othersChanged(sent, saved.words);
      takeWords(saved);
      note = savedWords(saved, others);
    } catch (err) {
      error = placeError(err, []).message;
    } finally {
      busy = false;
    }
  }
</script>

{#if !words.missing}
  <section class="panel" data-panel="settings.chat-words" aria-labelledby="cw-h">
    <div class="ph">
      <h2 id="cw-h" data-panel-title>{WORDS.title}</h2>
      {#if words.base !== null}<span class="small num" class:over={d.over > 0} data-words="count">{countWords(d, words.limit)}</span>{/if}
    </div>

    {#if loadError}
      <div class="callout serious" role="alert">
        <svg class="g-serious" aria-hidden="true"><use href="#g-fault" /></svg>
        <div>
          <p><strong>Couldn’t load the blocked words.</strong> {loadError}</p>
          <button type="button" class="btn sm" onclick={refresh}>Try again</button>
        </div>
      </div>
    {:else if words.base === null}
      <p role="status" class="small">Loading the blocked words…</p>
    {:else}
      <p class="help" data-words="held">{WORDS.held}</p>

      <div class="cols">
        <form onsubmit={onSave} novalidate aria-labelledby="cw-h">
          <label for="cw-box">{WORDS.label}</label>
          <textarea
            id="cw-box"
            data-words="box"
            rows="12"
            bind:value={words.text}
            oninput={typed}
            readonly={busy}
            autocomplete="off"
            autocapitalize="none"
            spellcheck="false"
            aria-invalid={problems.length > 0 ? true : undefined}
            aria-describedby={problems.length > 0 || kept ? 'cw-state cw-problems cw-rules' : 'cw-state cw-rules'}
          ></textarea>

          <p id="cw-state" class="state-line" class:unsaved={d.dirty} data-words="state">{draftWords(d)}</p>

          {#if problems.length > 0 || kept}
            <div id="cw-problems" class="problems" data-words="problems">
              {#each problems as p (p)}<p class="err">{p}</p>{/each}
              {#if kept}<p class="err">{kept}</p>{/if}
              {#if inert.length > 0}<button type="button" class="btn sm" data-words="take-out" onclick={takeOut}>{WORDS.takeOut}</button>{/if}
            </div>
          {/if}

          <div class="acts">
            <button type="submit" class="btn primary" data-words="save" disabled={busy || !canSave(d)}>{WORDS.save}</button>
            <button type="button" class="btn" data-words="discard" disabled={busy || !differs} onclick={discard}>{WORDS.discard}</button>
          </div>
          {#if error}<p class="err" role="alert">{error}</p>{/if}
          <p class="small" role="status" aria-live="polite" data-words="note">{note}</p>
        </form>

        <ul id="cw-rules" class="rules" data-words="rules">
          {#each WORDS.rules as rule (rule)}<li>{rule}</li>{/each}
        </ul>
      </div>
    {/if}
  </section>
{/if}

<style>
  .panel {
    background: var(--surface);
    border: 1px solid var(--hairline);
    border-radius: var(--r-3);
    box-shadow: var(--e-1);
    padding: var(--s-4);
    display: grid;
    gap: var(--s-3);
    min-width: 0;
  }
  .ph {
    display: flex;
    align-items: baseline;
    gap: var(--s-3);
    flex-wrap: wrap;
  }
  .ph h2 {
    font-size: var(--fs-20);
  }
  /* The count against the limit. Past the limit it takes the ink and a critical underline: the
     sentence under the box says how many to take out, so the colour is never alone. */
  .ph .over {
    color: var(--ink);
    font-weight: 600;
    border-bottom: 2px solid var(--status-critical);
  }
  .help {
    color: var(--ink-2);
    line-height: var(--lh-body);
    max-width: 60rem;
  }
  /* The box beside what a match does, while there is room for both; one under the other in a
     narrow window or at a large text size. The studio's container, not the window: the text
     size is a zoom on the page, which a media query does not see. */
  .cols {
    display: grid;
    grid-template-columns: minmax(0, 26rem) minmax(0, 1fr);
    gap: var(--s-3) var(--s-5);
    align-items: start;
  }
  @container studio (max-width: 60rem) {
    .cols {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  form {
    display: grid;
    gap: var(--s-2);
    min-width: 0;
  }
  label {
    font-weight: 600;
  }
  textarea {
    font: inherit;
    font-size: var(--fs-14);
    line-height: var(--lh-body);
    color: var(--ink);
    background: var(--plane);
    border: 1px solid var(--muted);
    border-radius: var(--r-2);
    padding: var(--s-2);
    width: 100%;
    min-height: 8rem;
    resize: vertical;
    color-scheme: dark;
  }
  :global(:root[data-theme='light']) textarea {
    color-scheme: light;
  }
  textarea[aria-invalid='true'] {
    border-color: var(--status-critical);
    border-width: 2px;
  }
  textarea[readonly] {
    color: var(--ink-2);
  }
  /* Where the box stands. Unsaved, it is the ink at weight 600 behind a warning band: the words
     say it (Not saved yet), the band only draws the eye. */
  .state-line {
    font-size: var(--fs-13);
    line-height: var(--lh-body);
    color: var(--ink-2);
    border-left: 3px solid transparent;
    padding-left: var(--s-2);
  }
  .state-line.unsaved {
    color: var(--ink);
    font-weight: 600;
    border-left-color: var(--status-warning);
  }
  .problems {
    display: grid;
    gap: var(--s-2);
    justify-items: start;
  }
  .err {
    color: var(--ink);
    font-size: var(--fs-13);
    line-height: var(--lh-body);
    border-left: 3px solid var(--status-critical);
    padding-left: var(--s-2);
    overflow-wrap: anywhere;
  }
  .acts {
    display: flex;
    gap: var(--s-2);
    flex-wrap: wrap;
    margin-top: var(--s-1);
  }
  .rules {
    margin: 0;
    padding-left: var(--s-4);
    display: grid;
    gap: var(--s-2);
    color: var(--ink-2);
    font-size: var(--fs-14);
    line-height: var(--lh-body);
    max-width: 40rem;
  }
  .callout {
    display: grid;
    grid-template-columns: 1.25rem 1fr;
    gap: var(--s-2);
    align-items: start;
    border: 1.5px solid var(--axis);
    border-left-width: 4px;
    border-radius: var(--r-2);
    padding: var(--s-3);
    background: var(--surface);
    line-height: var(--lh-body);
  }
  .callout svg {
    width: 1.25rem;
    height: 1.25rem;
    margin-top: 0.1rem;
  }
  .callout.serious {
    border-color: var(--status-serious);
  }
</style>
