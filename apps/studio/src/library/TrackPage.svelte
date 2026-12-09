<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // One track's page, beside the list (1.5; the design's section 3.2): Listen, the facts, the
  // words to change, On or Off, and Delete track…. A presenter reads it. Changing the category
  // or On/Off changes what plays, so a preparing window may change the other words only.
  // Listening plays on this computer only: it never enters the desk, a mix or the stream.
  // Panel name `library.track` (ADR-0070).
  import { untrack } from 'svelte';
  import { hear, seek, soundingKey } from '../lib/hear.svelte.ts';
  import * as lib from '../lib/library.ts';
  import { changeTrack, ls } from '../lib/library.svelte.ts';
  import type { Track } from '../lib/libraryApi.ts';
  import { studio } from '../lib/studio.svelte.ts';

  let {
    track,
    mayChange,
    offline,
    preparing,
    zone,
    cats,
    onclose,
    ondelete,
    onlisten,
  }: {
    track: Track;
    mayChange: boolean;
    offline: boolean;
    preparing: boolean;
    zone: string;
    cats: { name: string; tracks: number }[];
    onclose: () => void;
    ondelete: (t: Track) => void;
    onlisten: (t: Track) => void;
  } = $props();

  const key = $derived(`track:${track.id}`);
  const sounding = $derived(soundingKey(key));
  const mine = $derived(hear.key === key);
  const atMs = $derived(mine ? hear.atMs : 0);
  const ofMs = $derived(mine && hear.ofMs ? hear.ofMs : track.duration_ms);
  const pct = $derived(ofMs > 0 ? Math.min(100, (atMs / ofMs) * 100) : 0);
  /** A source is open at the desk (ON AIR, or OPEN with playout down): a line more under Listen. */
  const deskLive = $derived(!!studio.view?.desk.reachable && (studio.view?.sources ?? []).some((s) => s.on_air && !s.mute));
  const whyNot = $derived(offline ? lib.OFFLINE_WHY : preparing ? lib.PREPARING_WHY : undefined);
  const held = $derived(offline || preparing);

  // ---- the words ----
  const NEW = '\u0000new';
  let words = $state(untrack(() => lib.wordsOf(track)));
  let pick = $state(untrack(() => track.category));
  let fresh = $state('');
  let saving = $state(false);
  let problem = $state('');
  let problems = $state<Partial<Record<keyof lib.TrackWords, string>>>({});
  // Another track's page, or the station's answer: the form starts from the track again.
  let shown = untrack(() => `${track.id}`);
  $effect(() => {
    const t = track;
    untrack(() => {
      if (shown === t.id && ls.dirty) return;
      shown = t.id;
      words = lib.wordsOf(t);
      pick = t.category;
      fresh = '';
      problem = '';
      problems = {};
    });
  });
  const typed = $derived<lib.TrackWords>({ ...words, category: pick === NEW ? fresh : pick });
  const patch = $derived(lib.wordsPatch(track, typed));
  const dirty = $derived(Object.keys(patch).length > 0);
  $effect(() => {
    ls.dirty = dirty;
    if (!dirty) ls.blocked = false;
  });
  const catOptions = $derived([...new Set([track.category, ...cats.map((c) => c.name)])]);

  async function save(e?: Event) {
    e?.preventDefault();
    if (saving || !dirty || offline) return;
    problems = lib.wordsProblems(typed);
    if (Object.keys(problems).length) return;
    if (preparing && patch.category !== undefined) {
      problem = lib.PREPARING_WHY;
      return;
    }
    saving = true;
    problem = '';
    try {
      await changeTrack(track.id, patch);
      ls.dirty = false;
      ls.blocked = false;
      words = lib.wordsOf({ ...track, ...patch } as Track);
      pick = typed.category.trim();
      fresh = '';
    } catch (err) {
      problem = err instanceof Error ? err.message : 'The station did not answer. Try again.';
    } finally {
      saving = false;
    }
  }
  function discard() {
    words = lib.wordsOf(track);
    pick = track.category;
    fresh = '';
    problem = '';
    problems = {};
  }

  let switching = $state(false);
  let playProblem = $state('');
  async function setOn(on: boolean) {
    if (held || switching || track.enabled === on) return;
    switching = true;
    playProblem = '';
    try {
      await changeTrack(track.id, { enabled: on });
    } catch (err) {
      playProblem = err instanceof Error ? err.message : 'The station did not answer. Try again.';
    } finally {
      switching = false;
    }
  }

  // ---- the position: a slider by keyboard and by pointer ----
  let posEl = $state<HTMLDivElement | null>(null);
  function posKey(e: KeyboardEvent) {
    if (!mine) return;
    const step = e.shiftKey ? 30_000 : 5000;
    const to = e.key === 'ArrowRight' || e.key === 'ArrowUp' ? atMs + step : e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? atMs - step : e.key === 'Home' ? 0 : e.key === 'End' ? ofMs : null;
    if (to === null) return;
    e.preventDefault();
    e.stopPropagation();
    seek(key, to);
  }
  function posPoint(e: PointerEvent) {
    if (!mine || !posEl) return;
    const r = posEl.getBoundingClientRect();
    if (r.width <= 0) return;
    seek(key, Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * ofMs);
  }
</script>

<aside class="side track" data-panel="library.track" aria-labelledby="lt-h" tabindex="-1">
  <div class="head">
    <div class="who">
      <h2 id="lt-h" data-panel-title>{track.title}</h2>
      <span class="by">{track.artist}</span>
    </div>
    {#if !track.enabled}<span title="Switched off: kept, and never picked"><span class="sr-only">Switched off</span><span aria-hidden="true"><span class="state sm hollow hollow-off"><svg aria-hidden="true"><use href="#g-muted" /></svg>OFF</span></span></span>{/if}
    <button type="button" class="btn sm quiet" onclick={onclose}>Close <kbd>Esc</kbd></button>
  </div>

  <div class="sect listen">
    <h3>Listen</h3>
    {#if offline}
      <p class="only">Not connected: the sound comes from the station, so listening waits for the link.</p>
    {:else}
      <div class="transport">
        <button type="button" class="btn" data-sounding={sounding || undefined} onclick={() => onlisten(track)}>
          {#if sounding}<span class="pause" aria-hidden="true"><i></i><i></i></span>Pause{:else}<svg aria-hidden="true"><use href="#g-play" /></svg>Listen{/if}
          <kbd>Space</kbd>
        </button>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div
          class="pos"
          bind:this={posEl}
          role="slider"
          tabindex="0"
          aria-label="Position in {track.title}"
          aria-valuemin="0"
          aria-valuemax={Math.round(ofMs / 1000)}
          aria-valuenow={Math.round(atMs / 1000)}
          aria-valuetext={lib.positionWords(atMs, ofMs)}
          aria-disabled={!mine || undefined}
          onkeydown={posKey}
          onpointerdown={posPoint}
        >
          <span class="slot"><i style:width="{pct}%"></i></span>
          <span class="knob" style:left="{pct}%"></span>
        </div>
        <span class="time">{lib.timeWords(atMs, ofMs, sounding)}</span>
      </div>
      <p class="only">Plays on this computer only. Listeners never hear it.</p>
      {#if deskLive}
        <p class="mind"><svg aria-hidden="true"><use href="#g-fault" /></svg><span>The desk is on air. Keep this in headphones if you are near an open microphone.</span></p>
      {/if}
      {#if hear.problem && hear.problemKey === key}<p class="err" role="alert">{hear.problem}</p>{/if}
    {/if}
  </div>

  <div class="sect">
    <h3>The facts</h3>
    <dl class="facts">
      <dt>Length</dt>
      <dd class="num">{lib.lengthWords(track.duration_ms)}</dd>
      <dt>Loudness</dt>
      <dd class="num">{#if track.loudness_lufs === null || track.loudness_lufs === undefined}not measured; {lib.gainWords(track.gain_db)}{:else}{lib.lufsWords(track.loudness_lufs)} as it came in; {lib.gainSentence(track.gain_db, ls.lufs)}{/if}</dd>
      <dt>True peak</dt>
      <dd class="num">{track.true_peak_dbtp === null || track.true_peak_dbtp === undefined ? 'not measured' : `${lib.lufsWords(track.true_peak_dbtp).replace(' LUFS', '')} dBTP`}</dd>
      <dt>Added</dt>
      <dd>{track.added_ms ? `${lib.dateWords(track.added_ms, zone)}${track.added_by ? ` by ${track.added_by}` : ''}` : 'before WeaveSignal 1.5'}</dd>
      <dt>In the log</dt>
      <dd>{lib.plannedWords(track.planned_uses)}</dd>
      {#if !mayChange}
        <dt>Title</dt>
        <dd>{track.title}</dd>
        <dt>Artist</dt>
        <dd>{track.artist}</dd>
        <dt>Album</dt>
        <dd>{track.album || '—'}</dd>
        <dt>Label</dt>
        <dd>{track.label || '—'}</dd>
        <dt>ISRC</dt>
        <dd class="mono">{track.isrc || '—'}</dd>
        <dt>Category</dt>
        <dd>{track.category}</dd>
        <dt>Playing</dt>
        <dd>{track.enabled ? 'On' : 'Switched off'}</dd>
      {/if}
    </dl>
  </div>

  {#if mayChange}
    <form class="sect words" onsubmit={save} novalidate>
      <h3>The words</h3>
      <div class="f">
        <label for="tw-t">Title</label>
        <input id="tw-t" type="text" bind:value={words.title} required maxlength={lib.WORDS_MAX} aria-invalid={problems.title ? 'true' : undefined} aria-describedby={problems.title ? 'tw-te' : undefined} />
        {#if problems.title}<span class="hint" id="tw-te">{problems.title}</span>{/if}
      </div>
      <div class="f">
        <label for="tw-a">Artist</label>
        <input id="tw-a" type="text" bind:value={words.artist} required maxlength={lib.WORDS_MAX} aria-invalid={problems.artist ? 'true' : undefined} aria-describedby={problems.artist ? 'tw-ae' : undefined} />
        {#if problems.artist}<span class="hint" id="tw-ae">{problems.artist}</span>{/if}
      </div>
      <div class="f"><label for="tw-al">Album</label><input id="tw-al" type="text" bind:value={words.album} maxlength={lib.WORDS_MAX} /></div>
      <div class="f"><label for="tw-l">Label</label><input id="tw-l" type="text" bind:value={words.label} maxlength={lib.WORDS_MAX} /></div>
      <div class="f">
        <label for="tw-i">ISRC</label>
        <input id="tw-i" type="text" class="mono" bind:value={words.isrc} aria-describedby="tw-ih" />
        <span class="hint" id="tw-ih">{lib.ISRC_HINT}</span>
      </div>
      <div class="f">
        <label for="tw-c">Category</label>
        <select id="tw-c" bind:value={pick} disabled={held} title={whyNot}>
          {#each catOptions as c (c)}<option value={c}>{c}</option>{/each}
          <option value={NEW}>New category…</option>
        </select>
      </div>
      {#if pick === NEW}
        <div class="f new">
          <label for="tw-n">New category</label>
          <input id="tw-n" type="text" bind:value={fresh} maxlength={lib.CATEGORY_MAX} aria-describedby="tw-nh" aria-invalid={problems.category ? 'true' : undefined} />
          <span class="hint" id="tw-nh">{lib.CATEGORY_HINT}</span>
        </div>
      {/if}
      {#if dirty}
        <div class="row">
          <button type="submit" class="btn primary" disabled={saving} aria-disabled={offline || undefined} title={offline ? lib.OFFLINE_WHY : undefined}>{saving ? 'Saving…' : 'Save'}</button>
          <button type="button" class="btn quiet" onclick={discard} disabled={saving}>Discard changes</button>
        </div>
        {#if ls.blocked}<p class="err" role="alert">Save or discard the changes to {track.title} first.</p>{/if}
      {/if}
      {#if problem}<p class="err" role="alert">{problem}</p>{/if}
    </form>

    <div class="sect">
      <h3>Playing</h3>
      <div class="row">
        <span class="onoff" role="group" aria-label="Playing">
          <button type="button" aria-pressed={track.enabled} aria-disabled={held || undefined} title={whyNot} onclick={() => setOn(true)}>On</button>
          <button type="button" aria-pressed={!track.enabled} aria-disabled={held || undefined} title={whyNot} onclick={() => setOn(false)}>Off</button>
        </span>
      </div>
      <p class="quiet">Off keeps the track and its words; automation never picks it.</p>
      {#if preparing}<p class="quiet"><b>This window is preparing.</b> Switch to Live to change what plays.</p>{/if}
      {#if playProblem}<p class="err" role="alert">{playProblem}</p>{/if}
      <div class="apart">
        <button type="button" class="btn danger-hollow" aria-haspopup="dialog" aria-disabled={held || undefined} title={whyNot} onclick={() => !held && ondelete(track)}>Delete track…</button>
      </div>
    </div>
  {/if}
</aside>
