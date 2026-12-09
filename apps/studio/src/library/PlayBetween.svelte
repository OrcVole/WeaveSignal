<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // Play between shows (1.5; the design's section 6): the categories automation plays when no
  // show is on air, ticked or not, saved with a button. An admin's (and the station key's) to
  // change; a producer and a presenter read it, and so does a preparing window, since this
  // changes what plays. Where the station's default clock was set another way (the API), the
  // panel asks before it replaces it. The order within an hour is the station's, and nothing
  // here promises one. Panel name `library.play-between` (ADR-0070).
  import { untrack } from 'svelte';
  import { account } from '../lib/account.svelte.ts';
  import * as lib from '../lib/library.ts';
  import { ls, refreshBetween, refreshLibrary, saveBetween } from '../lib/library.svelte.ts';

  let { offline, preparing, ask = $bindable(null) }: { offline: boolean; preparing: boolean; /** A category another part of the tab asked to be ticked. */ ask?: string | null } = $props();

  const b = $derived(ls.between);
  const admin = $derived(lib.mayPlayBetween(account.me));
  const api = $derived(!!b?.default_set_elsewhere);
  const readOnly = $derived(!admin || preparing || api);
  /** The ticks as the person left them, by category; a name not in here is as the station has it. */
  let mine = $state<Record<string, boolean>>({});
  let saving = $state(false);
  let saved = $state(false);
  let problem = $state('');
  let asking = $state(false);
  let gaps = $state<string[]>([]);

  const rows = $derived((b?.categories ?? []).map((c) => ({ c, on: mine[c.name] ?? c.ticked, changed: mine[c.name] !== undefined && mine[c.name] !== c.ticked, w: lib.categoryWords(c) })));
  const changed = $derived(rows.some((r) => r.changed));
  const none = $derived(rows.length > 0 && rows.every((r) => !r.on));

  function tick(name: string, on: boolean) {
    mine[name] = on;
    saved = false;
    problem = '';
  }
  // The note above the list asked for a category to be ticked.
  $effect(() => {
    const want = ask;
    if (!want) return;
    untrack(() => {
      ask = null;
      if (!readOnly && b?.categories.some((c) => c.name === want)) tick(want, true);
    });
  });

  async function save(replace = false) {
    if (saving || offline) return;
    saving = true;
    problem = '';
    try {
      // In place of a default clock set another way go the categories some clock already plays,
      // so the station sounds as it did; where none is named, every category with a track on.
      const all = b?.categories ?? [];
      const playedNow = all.filter((c) => c.clocks.length > 0);
      const instead = (playedNow.length ? playedNow : all.filter((c) => c.tracks_on > 0)).map((c) => c.name);
      await saveBetween(replace ? instead : rows.filter((r) => r.on).map((r) => r.c.name), replace);
      gaps = ls.between?.gaps ?? [];
      mine = {};
      saved = true;
      asking = false;
      void refreshLibrary();
    } catch (e) {
      problem = e instanceof Error ? e.message : 'The station did not answer. Try again.';
    } finally {
      saving = false;
    }
  }
  function discard() {
    mine = {};
    problem = '';
  }
</script>

{#snippet list(ro: boolean)}
  <ul class="cats">
    {#each rows as r (r.c.name)}
      {@const on = ro ? lib.played(r.c) || r.c.ticked : r.on}
      <li>
        {#if ro}
          <span class="ro" class:not={!on}>
            <svg aria-hidden="true"><use href="#g-tick" /></svg>
            <span class="cn">
              <b>{r.c.name}{' '}<span class="word">{on ? 'played' : 'not played'}</span></b>
              <span class="small">{[r.w.line, ...r.w.notes].join(' · ')}</span>
              {#if r.w.dead && on}<span class="small nothing"><svg aria-hidden="true"><use href="#g-fault" /></svg>no tracks that are on</span>{/if}
            </span>
          </span>
        {:else}
          <label>
            <input type="checkbox" checked={r.on} aria-label={r.w.spoken} aria-describedby="pb-n-{r.c.name}" disabled={saving} onchange={(e) => tick(r.c.name, e.currentTarget.checked)} />
            <span class="cn">
              <b>{r.c.name}{#if r.changed}{' '}<span class="changed">not saved</span>{/if}</b>
              <span class="small" id="pb-n-{r.c.name}">{[r.w.line, ...r.w.notes].join(' · ')}{r.w.dead && r.on ? ' · no tracks that are on' : ''}</span>
              {#if r.w.dead && r.on}<span class="small nothing" aria-hidden="true"><svg aria-hidden="true"><use href="#g-fault" /></svg>no tracks that are on</span>{/if}
            </span>
          </label>
        {/if}
      </li>
    {/each}
  </ul>
{/snippet}

<aside class="side" data-panel="library.play-between" aria-labelledby="lp-h">
  <h2 id="lp-h" data-panel-title>{lib.PLAY_BETWEEN.title}</h2>
  <p class="lead">{lib.PLAY_BETWEEN.lead}</p>

  {#if !b}
    {#if ls.betweenProblem}
      <p class="err" role="alert">{lib.PLAY_BETWEEN.unread} {ls.betweenProblem}</p>
      <div><button type="button" class="btn sm" onclick={() => void refreshBetween()}>Try again</button></div>
    {:else}
      <p class="quiet" role="status">Reading…</p>
    {/if}
  {:else if rows.length === 0}
    <p class="quiet">{lib.PLAY_BETWEEN.noTracks}</p>
  {:else if api}
    {@const w = lib.apiClockWords(b)}
    <div class="band">
      <span><svg aria-hidden="true"><use href="#g-auto" /></svg></span>
      <div><p><strong>{w.lead}</strong> {w.body}</p></div>
    </div>
    {#if admin && !preparing}
      {#if asking}
        <div class="up">
          <div class="ask" role="group" aria-label={w.ask}>
            <span><b>{w.ask}</b></span>
            <!-- svelte-ignore a11y_autofocus -->
            <button type="button" class="btn sm" autofocus onclick={() => (asking = false)} disabled={saving}>Keep the clocks</button>
            <button type="button" class="btn sm danger-hollow" onclick={() => save(true)} disabled={saving} aria-disabled={offline || undefined} title={offline ? lib.OFFLINE_WHY : undefined}>Replace it</button>
          </div>
        </div>
      {:else}
        <div><button type="button" class="btn" onclick={() => (asking = true)}>Replace the default clock…</button></div>
      {/if}
    {:else}
      <p class="quiet">{#if preparing && admin}<b>This window is preparing.</b> Switch to Live to change what plays.{:else}{lib.PLAY_BETWEEN.admin}{/if}</p>
    {/if}
    {#if problem}<p class="err" role="alert">The station refused: “{problem.replace(/[.\s]+$/, '')}”.</p>{/if}
    {@render list(true)}
  {:else}
    {@render list(readOnly)}
    {#if none && !changed}
      <p class="warnline"><svg aria-hidden="true"><use href="#g-fault" /></svg><span>{lib.PLAY_BETWEEN.nothingSaved}</span></p>
    {/if}
    {#if readOnly}
      <p class="quiet">{#if preparing && admin}<b>This window is preparing.</b> Switch to Live to change what plays.{:else}{lib.PLAY_BETWEEN.admin}{/if}</p>
    {:else}
      {#if changed}
        <div class="row">
          <button type="button" class="btn primary" onclick={() => save()} disabled={saving} aria-disabled={offline || undefined} title={offline ? lib.OFFLINE_WHY : undefined}>{saving ? 'Saving…' : 'Save'}</button>
          <button type="button" class="btn quiet" onclick={discard} disabled={saving}>Discard changes</button>
        </div>
        <p class="quiet">{lib.PLAY_BETWEEN.saving}</p>
      {/if}
      {#if saved && !changed}
        <p class="noteline" role="status"><svg class="g-good" aria-hidden="true"><use href="#g-good" /></svg><span>{lib.PLAY_BETWEEN.saved}</span></p>
        {#each gaps as g (g)}<p class="warnline"><svg aria-hidden="true"><use href="#g-fault" /></svg><span>{g}</span></p>{/each}
      {/if}
      {#if problem}<p class="err" role="alert">The station refused: “{problem.replace(/[.\s]+$/, '')}”.</p>{/if}
      {#if !none}<p class="small">{lib.PLAY_BETWEEN.nothing}</p>{/if}
    {/if}
  {/if}
</aside>
