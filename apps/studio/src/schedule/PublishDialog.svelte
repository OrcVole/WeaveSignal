<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // Publish as a podcast episode, or Replace the published file (1.5; the design's section
  // 9.1): choose the finished MP3 or M4A and, if wanted, an Opus copy; say whether a caller is
  // heard; the reminder about music; Upload and publish. The limits printed are the station's
  // (`PodcastView.limits`), an MP3's and an M4A's each. What the station says of callers
  // decides the question: asked; not asked, because it saw callers on air; or refused, because
  // callers here are told their call is kept only until the show ends.
  //
  // The dialog closes when the upload starts: nothing modal holds the window while a large file
  // goes. Panel name `calendar.episode-publish.file` (ADR-0070).
  import { onMount, tick } from 'svelte';
  import { chooseFile, chosenFromFile, forgetFiles, packaged, type ChosenFile } from '../lib/api.ts';
  import * as lib from '../lib/library.ts';
  import type { PodcastView } from '../lib/libraryApi.ts';
  import type { WeekEpisode } from '../lib/schedule.ts';
  import { addEpisode } from '../lib/uploads.svelte.ts';
  import { dayWords, parts } from './model.ts';

  let { item, zone, view, replace, onclose, onstarted }: { item: WeekEpisode; zone: string; view: PodcastView; replace: boolean; onclose: () => void; onstarted: () => void } = $props();

  let el = $state<HTMLDialogElement | null>(null);
  let fileEl = $state<HTMLInputElement | null>(null);
  let opusEl = $state<HTMLInputElement | null>(null);
  let chooseEl = $state<HTMLButtonElement | null>(null);
  let groupEl = $state<HTMLFieldSetElement | null>(null);
  let file = $state<ChosenFile | null>(null);
  let opus = $state<ChosenFile | null>(null);
  let caller = $state<'yes' | 'no' | null>(null);
  let pressed = $state(false);
  let over = $state(false);
  let chooseProblem = $state('');

  onMount(() => {
    el?.showModal();
  });

  const l = $derived(view.limits);
  const rule = $derived(lib.callerRule(view));
  const fileProblem = $derived(file ? lib.episodeFileProblem(file.name, file.size, l) : pressed ? lib.PUBLISH.chooseFirst : null);
  const opusProblem = $derived(opus ? lib.opusFileProblem(opus.name, opus.size, l) : null);
  const callerMissing = $derived(pressed && rule.kind === 'ask' && caller === null);
  /** A caller, and nothing is kept after the show: this file cannot be published. */
  const notKept = $derived(rule.kind === 'refused' || (rule.kind === 'ask' && rule.nothingKept && caller === 'yes'));
  const kept = $derived(lib.keptSentence(view, zone));
  const blocked = $derived(notKept || (!!file && !!fileProblem) || !!opusProblem);
  const aired = $derived(item.episode.aired_at ? `${dayWords(item.episode.aired_at * 1000, zone)} ${parts(item.episode.aired_at * 1000, zone).y}` : '');
  const sub = $derived(lib.episodeLine({ show: item.resolved.show, series: item.series.number, episode: item.episode.number, title: item.episode.title ?? '', aired }));

  async function choose(which: 'file' | 'opus') {
    chooseProblem = '';
    if (!packaged()) {
      (which === 'file' ? fileEl : opusEl)?.click();
      return;
    }
    try {
      const c = await chooseFile(which === 'file' ? 'podcast' : 'opus');
      if (c) take(which, c);
    } catch (e) {
      chooseProblem = e instanceof Error ? e.message : String(e);
    }
  }
  function take(which: 'file' | 'opus', c: ChosenFile) {
    const old = which === 'file' ? file : opus;
    if (old) void forgetFiles([old]);
    if (which === 'file') file = c;
    else opus = c;
  }
  function picked(which: 'file' | 'opus', e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const f = input.files?.[0];
    if (f) take(which, chosenFromFile(f));
    input.value = '';
  }
  function drop(e: DragEvent) {
    e.preventDefault();
    over = false;
    if (packaged()) return;
    for (const f of e.dataTransfer?.files ?? []) take(/\.opus$/i.test(f.name) ? 'opus' : 'file', chosenFromFile(f));
  }

  function close() {
    void forgetFiles([file, opus].filter((x): x is ChosenFile => !!x));
    onclose();
  }

  async function go(e: Event) {
    e.preventDefault();
    if (blocked) return;
    pressed = true;
    await tick();
    if (!file) {
      chooseEl?.focus();
      return;
    }
    if (fileProblem || opusProblem) return;
    if (rule.kind === 'ask' && caller === null) {
      (groupEl?.querySelector('input') as HTMLElement | null)?.focus();
      return;
    }
    addEpisode({ show: item.show.slug, series: item.series.number, episode: item.episode.number }, file, opus, rule.kind === 'ask' ? caller : null, replace, l);
    onstarted();
  }
</script>

<dialog
  bind:this={el}
  class="kdialog"
  data-panel="calendar.episode-publish.file"
  aria-labelledby="pf-h"
  oncancel={(e) => { e.preventDefault(); close(); }}
  ondragover={(e) => { if (!packaged()) { e.preventDefault(); over = true; } }}
  ondragleave={() => (over = false)}
  ondrop={drop}
>
  <form onsubmit={go} novalidate>
    <h2 id="pf-h" data-panel-title>{replace ? 'Replace the published file' : 'Publish as a podcast episode'}</h2>
    <p class="sub">{sub}</p>
    <p class="lead">
      {#if replace}
        The new file takes the place of the one published{view.published_ms ? ` on ${lib.dateWords(view.published_ms, zone)}` : ''}, and the station deletes the old one. Until the new file is in, the old one stays public. Podcast apps that already downloaded the old file keep it.
      {:else}
        Choose the finished episode. When the upload ends it is <b>public</b>: in the show’s podcast feed and on its page, for anyone to play and download.
      {/if}
    </p>

    <div class="files">
      <div class="field">
        <span class="label" id="pf-l">The finished episode</span>
        <div class="filebox" class:over aria-labelledby="pf-l" role="group">
          {#if file}
            <span class="fname">{file.name}</span>{' '}<span class="sz">{lib.sizeWords(file.size)}</span>
            <button type="button" class="btn sm" bind:this={chooseEl} onclick={() => choose('file')}>Change…</button>
          {:else}
            <button type="button" class="btn" bind:this={chooseEl} aria-describedby={fileProblem ? 'pf-e pf-hint' : 'pf-hint'} onclick={() => choose('file')}>Choose a file…</button>
            {#if !packaged()}<span class="sub">or drop it here</span>{/if}
          {/if}
        </div>
        {#if fileProblem}<p class="err" role="alert" id="pf-e">{fileProblem}</p>{/if}
        {#if chooseProblem}<p class="err" role="alert">{chooseProblem}</p>{/if}
        <span class="hint" id="pf-hint">{lib.publishHint(l)}</span>
        <input bind:this={fileEl} type="file" hidden accept=".mp3,.m4a,audio/mpeg,audio/mp4" onchange={(e) => picked('file', e)} />
      </div>
      <div class="field">
        <span class="label" id="po-l">An Opus copy <span class="opt">(optional)</span></span>
        <div class="filebox" aria-labelledby="po-l" role="group">
          {#if opus}
            <span class="fname">{opus.name}</span>{' '}<span class="sz">{lib.sizeWords(opus.size)}</span>
            <button type="button" class="btn sm" onclick={() => choose('opus')}>Change…</button>
            <button type="button" class="btn sm quiet" onclick={() => { if (opus) void forgetFiles([opus]); opus = null; }}>Leave it out</button>
          {:else}
            <button type="button" class="btn sm" aria-describedby="po-hint" onclick={() => choose('opus')}>Choose a file…</button>
          {/if}
          <span class="hint" id="po-hint">{lib.opusHint(l)}</span>
        </div>
        {#if opusProblem}<p class="err" role="alert">{opusProblem}</p>{/if}
        <input bind:this={opusEl} type="file" hidden accept=".opus,audio/ogg" onchange={(e) => picked('opus', e)} />
      </div>
    </div>

    {#if rule.kind === 'seen'}
      <div class="note accent">
        <span><svg aria-hidden="true"><use href="#g-hold" /></svg></span>
        <div><b>{lib.seenWords(rule.seen)},</b> so it is treated as having a caller, even if you cut them out. {kept}</div>
      </div>
    {:else if rule.kind === 'refused'}
      <div class="note stop" role="alert">
        <span><svg aria-hidden="true"><use href="#g-fault" /></svg></span>
        <div><b>{lib.NOT_KEPT.lead}</b> {lib.seenWords(rule.seen)}. {lib.NOT_KEPT.body}</div>
      </div>
    {:else}
      <fieldset bind:this={groupEl} role="radiogroup" aria-labelledby="pc-l" aria-required="true" aria-invalid={callerMissing ? 'true' : undefined} aria-describedby={callerMissing ? 'pc-e' : undefined}>
        <legend id="pc-l">{replace ? 'Is a caller heard in the new file?' : 'Is a caller heard in this file?'}</legend>
        <label class="choice"><input type="radio" name="caller" value="no" bind:group={caller} />No. Nobody who called in is heard.</label>
        <label class="choice"><input type="radio" name="caller" value="yes" bind:group={caller} />Yes. A caller is heard.</label>
        <span class="hint">{lib.PUBLISH.callerHint}</span>
        {#if callerMissing}<p class="err" role="alert" id="pc-e">{lib.PUBLISH.sayCaller}</p>{/if}
      </fieldset>
      {#if caller === 'yes' && notKept}
        <div class="note stop" role="alert">
          <span><svg aria-hidden="true"><use href="#g-fault" /></svg></span>
          <div><b>{lib.NOT_KEPT.lead}</b> {lib.NOT_KEPT.body}</div>
        </div>
      {:else if caller === 'yes' && kept}
        <div class="note accent" aria-live="polite">
          <span><svg aria-hidden="true"><use href="#g-hold" /></svg></span>
          <div>{kept}{view.comes_down_ms ? ' You do not have to remember.' : ''}</div>
        </div>
      {/if}
    {/if}

    {#if view.commercial_music}
      <div class="note warn">
        <span><svg aria-hidden="true"><use href="#g-fault" /></svg></span>
        <div><b>{lib.PUBLISH.commercialLead}</b> {lib.PUBLISH.commercial}</div>
      </div>
    {:else}
      <p class="hint"><b>Music.</b> {lib.PUBLISH.music}</p>
    {/if}

    <p class="last">{lib.PUBLISH.last} <b>Unpublish</b> takes it out of the feed and deletes the station’s file.</p>
    <div class="acts">
      <button type="button" class="btn quiet" onclick={close}>Cancel</button>
      <button type="submit" class="btn primary" aria-disabled={blocked || undefined}>{replace ? 'Upload and replace' : 'Upload and publish'}</button>
    </div>
  </form>
</dialog>
