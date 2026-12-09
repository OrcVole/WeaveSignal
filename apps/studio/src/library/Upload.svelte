<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // The files being added to the library (1.5; the design's section 5), one row each: waiting,
  // sending with its progress and Stop, the station checking it, added, needs a title or an
  // artist, refused with the reason, stopped, or the link lost. Files go one at a time, in the
  // order shown, and go on when the tab is left (lib/uploads.svelte.ts is the window's queue).
  // Stop is one press and the station keeps nothing; Send again is its undo. Every figure in a
  // refusal is the station's. Panel name `library.upload` (ADR-0070).
  import { packaged } from '../lib/api.ts';
  import * as lib from '../lib/library.ts';
  import { ls } from '../lib/library.svelte.ts';
  import type { Track } from '../lib/libraryApi.ts';
  import { addWithWords, again, done, leftAll, remove, rowNote, stop, stopAll, trackJobs, uploads, type Job } from '../lib/uploads.svelte.ts';
  import { studio } from '../lib/studio.svelte.ts';

  let { cats, offline, onpick, onshow }: { cats: { name: string; tracks: number }[]; offline: boolean; onpick: () => void; onshow: (t: Track) => void } = $props();

  const NEW = '\u0000new';
  const rows = $derived(trackJobs());
  const t = $derived(lib.tally(rows.map((r) => r.state)));
  const now = $derived(studio.now || Date.now());
  const said = $derived(lib.tallyWords(t, { waitingForLink: uploads.waitingForLink || offline, left: leftAll(now) }));
  // What a screen reader hears: when a file ends or is refused, not every figure. The time left
  // is part of the line drawn, and is left out of the line spoken.
  const spoken = $derived(lib.tallyWords(t, { waitingForLink: uploads.waitingForLink || offline, left: '' }));
  const catOptions = $derived([...new Set(['music', ...cats.map((c) => c.name), ...(uploads.category && uploads.category !== NEW ? [uploads.category] : [])])]);
  let pick = $state(uploads.category);
  let fresh = $state('');
  let asking = $state(false);
  let problems = $state<Record<number, string>>({});

  function setCategory() {
    const name = pick === NEW ? lib.categoryName(fresh) : pick;
    if (!name) return;
    uploads.category = name;
    // Each row not yet sent takes the batch's category.
    for (const r of rows) if (r.state === 'waiting' || r.state === 'details' || r.state === 'stopped' || r.state === 'lost') r.category = name;
  }
  function addNow(r: Job) {
    const p = addWithWords(r.id);
    if (p) problems[r.id] = p;
    else delete problems[r.id];
  }
  const pct = (r: Job) => (r.size > 0 ? Math.min(100, Math.round((r.sent / r.size) * 100)) : 0);
  const sendingWords = (r: Job) => lib.sendingLine(r.sent, r.size, lib.secondsLeft(r.sent, r.size, now - r.startedAt));
</script>

<section class="panel up" data-panel="library.upload" aria-labelledby="lu-h">
  <div class="ph">
    <h2 id="lu-h" data-panel-title>Adding tracks</h2>
    {#if uploads.open === 'noroom' || (uploads.open === 'choose' && !rows.length)}
      <span class="spacer"></span>
      <button type="button" class="btn sm" onclick={() => (uploads.open = false)}>Close</button>
    {:else}
      <span class="tally"><b>{said.lead}</b>{said.rest ? ` · ${said.rest}` : ''}</span>
      <span class="sr-only" role="status">{spoken.lead}{spoken.rest ? `, ${spoken.rest.replaceAll(' · ', ', ')}` : ''}</span>
      <span class="spacer"></span>
      {#if t.going}<button type="button" class="btn sm" aria-haspopup="true" aria-expanded={asking} onclick={() => (asking = true)}>Stop all…</button>{/if}
      <button type="button" class="btn sm quiet" aria-expanded={!uploads.folded} onclick={() => (uploads.folded = !uploads.folded)}>{uploads.folded ? 'Show the files' : 'Hide the files'}</button>
      {#if !t.going}<button type="button" class="btn sm primary" onclick={done}>Done</button>{/if}
    {/if}
  </div>

  {#if uploads.open === 'noroom' && ls.space}
    {@const n = lib.noRoomNote(ls.space)}
    <div class="band serious" role="alert">
      <span><svg class="g-serious" aria-hidden="true"><use href="#g-fault" /></svg></span>
      <div>
        <p><strong>{n.lead}</strong> {n.body}</p>
        <p>{n.then}</p>
      </div>
    </div>
  {:else if uploads.open === 'choose' && !rows.length}
    <div class="dropzone">
      <!-- svelte-ignore a11y_autofocus -->
      <button type="button" class="btn primary" autofocus onclick={onpick}>Choose files…</button>
      <span>{packaged() ? '' : 'or drop sound files anywhere on this tab. '}{lib.takesWords(ls.space)}</span>
    </div>
    <p class="small">These become library tracks, for automation. A cart is added on the Carts tab; a podcast episode is published from its episode on the Schedule tab.</p>
  {:else}
    {#if asking && t.going}
      <div class="ask" role="group" aria-label="Stop all">
        <span><b>{lib.stopAllWords(t).split('?')[0]}?</b>{lib.stopAllWords(t).split('?')[1]}</span>
        <!-- svelte-ignore a11y_autofocus -->
        <button type="button" class="btn sm" autofocus onclick={() => (asking = false)}>Keep sending</button>
        <button type="button" class="btn sm danger-hollow" onclick={() => { asking = false; stopAll(); }}>Stop them</button>
      </div>
    {/if}
    {#if !uploads.folded}
      <div class="batch">
        <label for="lu-cat">Category for these files</label>
        <select id="lu-cat" bind:value={pick} onchange={setCategory}>
          {#each catOptions as c (c)}<option value={c}>{c}</option>{/each}
          <option value={NEW}>New category…</option>
        </select>
        {#if pick === NEW}
          <input type="text" aria-label="New category" aria-describedby="lu-cath" maxlength={lib.CATEGORY_MAX} bind:value={fresh} oninput={setCategory} />
          <span class="small" id="lu-cath">{lib.CATEGORY_HINT}</span>
        {:else}
          <span class="small">Files go one at a time. You can carry on working: leaving this tab does not stop them.</span>
        {/if}
      </div>
      <ul class="rows">
        {#each rows as r (r.id)}
          {@const c = lib.ROW_CHIP[r.state]}
          {@const note = rowNote(r)}
          <li>
            <span><span class="state sm {c.cls}"><svg aria-hidden="true"><use href="#{c.glyph}" /></svg>{c.word}</span></span>
            <div class="what">
              <span class="nm">
                {#if r.state === 'added' && r.track}{r.track.title} · {r.track.artist}{:else}{r.name}{' '}<span class="sz">{lib.sizeWords(r.size)}</span>{/if}
              </span>
              {#if r.state === 'waiting'}
                {#if r.naming}
                  <span class="tags">
                    <label>Title <input type="text" placeholder="from the file’s tags" maxlength={lib.WORDS_MAX} bind:value={r.title} /></label>
                    <label>Artist <input type="text" placeholder="from the file’s tags" maxlength={lib.WORDS_MAX} bind:value={r.artist} /></label>
                  </span>
                  <span class="line">{note || lib.ROW_LINE.naming}</span>
                {:else}
                  <span class="line">{note || lib.ROW_LINE.waiting}</span>
                {/if}
              {:else if r.state === 'sending'}
                <div class="pbar" role="progressbar" aria-label="Sending {r.name}" aria-valuemin="0" aria-valuemax="100" aria-valuenow={pct(r)} aria-describedby="lu-l{r.id}"><i style:width="{pct(r)}%"></i></div>
                <span class="line num" id="lu-l{r.id}">{sendingWords(r)}{note ? ` · ${note}` : ''}</span>
              {:else if r.state === 'checking'}
                <div class="pbar moving" role="progressbar" aria-label="The station is checking {r.name}" aria-describedby="lu-l{r.id}"><i></i></div>
                <span class="line" id="lu-l{r.id}">{lib.ROW_LINE.checking}</span>
              {:else if r.state === 'added' && r.track}
                <span class="line num">{lib.addedLine(r.track)}</span>
              {:else if r.state === 'details'}
                <span class="line no" role="alert">{r.lacks}</span>
                <span class="tags">
                  <label>Title <input type="text" maxlength={lib.WORDS_MAX} bind:value={r.title} aria-required="true" aria-describedby={r.fromName ? `ud-${r.id}` : undefined} oninput={() => (r.fromName = false)} /></label>
                  {#if r.fromName}<span class="from" id="ud-{r.id}">from the file’s name: check it</span>{/if}
                  <label>Artist <input type="text" maxlength={lib.WORDS_MAX} bind:value={r.artist} aria-required="true" /></label>
                  {#if problems[r.id]}<span class="err" role="alert">{problems[r.id]}</span>{/if}
                </span>
              {:else if r.state === 'refused' || r.state === 'lost'}
                <span class="line no" role="alert">{r.line}</span>
              {:else if r.state === 'stopped'}
                <span class="line">{r.line}</span>
              {/if}
            </div>
            <div class="acts">
              {#if r.state === 'waiting'}
                {#if !r.naming}<button type="button" class="btn sm quiet" aria-label="Type a title and an artist for {r.name}" onclick={() => (r.naming = true)}>Name it…</button>{/if}
                <button type="button" class="btn sm quiet" aria-label="Remove {r.name}" onclick={() => remove(r.id)}>Remove</button>
              {:else if r.state === 'sending' || r.state === 'checking'}
                <button type="button" class="btn sm" aria-label="{r.state === 'sending' ? 'Stop sending' : 'Stop checking'} {r.name}" onclick={() => stop(r.id)}>Stop</button>
              {:else if r.state === 'added' && r.track}
                <button type="button" class="btn sm quiet" onclick={() => onshow(r.track!)}>Show in the list</button>
              {:else if r.state === 'details'}
                <button type="button" class="btn sm primary" onclick={() => addNow(r)}>Add to the library</button>
                <button type="button" class="btn sm quiet" aria-label="Remove {r.name}" onclick={() => remove(r.id)}>Remove</button>
              {:else}
                {#if r.state !== 'refused' || r.again}<button type="button" class="btn sm" aria-label="{r.state === 'lost' ? 'Try again' : 'Send again'}: {r.name}" onclick={() => again(r.id)}>{r.state === 'lost' ? 'Try again' : 'Send again'}</button>{/if}
                <button type="button" class="btn sm quiet" aria-label="Remove {r.name}" onclick={() => remove(r.id)}>Remove</button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</section>
