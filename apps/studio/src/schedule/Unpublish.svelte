<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // Unpublish this episode? (1.5; the design's section 9.2): it leaves the feed and the show's
  // page and the station deletes the file; copies people downloaded cannot be called back. Keep
  // it published has the focus and is what Esc does; the other is the hollow danger button.
  // Panel name `calendar.episode-publish.unpublish` (ADR-0070).
  import { onMount } from 'svelte';
  import * as lib from '../lib/library.ts';
  import { unpublish, type PodcastView } from '../lib/libraryApi.ts';
  import type { EpisodeRef } from '../lib/uploads.svelte.ts';

  let { ref, title, onclose, ondone }: { ref: EpisodeRef; title: string; onclose: () => void; ondone: (after: PodcastView) => void } = $props();

  let el = $state<HTMLDialogElement | null>(null);
  let busy = $state(false);
  let problem = $state('');
  onMount(() => {
    el?.showModal();
  });

  async function go() {
    if (busy) return;
    busy = true;
    problem = '';
    try {
      ondone(await unpublish(ref.show, ref.series, ref.episode));
    } catch (e) {
      problem = lib.actProblem(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={el} class="kdialog narrow" data-panel="calendar.episode-publish.unpublish" aria-labelledby="pu-h" oncancel={(e) => { e.preventDefault(); if (!busy) onclose(); }}>
  <h2 id="pu-h" data-panel-title>Unpublish this episode?</h2>
  <p class="lead">{title} leaves the show’s podcast feed and its page, and the station deletes the file.</p>
  <p class="lead"><b>Copies cannot be called back.</b> People who downloaded it keep it, and podcast apps and caches may go on serving their copy for a while.</p>
  <p class="lead">The aired episode stays in the schedule as broadcast. To publish it again, upload the file again.</p>
  {#if problem}<p class="err" role="alert">{problem}</p>{/if}
  <div class="acts">
    <!-- svelte-ignore a11y_autofocus -->
    <button type="button" class="btn" autofocus onclick={onclose} disabled={busy}>Keep it published</button>
    <button type="button" class="btn danger-hollow" onclick={go} disabled={busy}>{busy ? 'Unpublishing…' : 'Unpublish and delete the file'}</button>
  </div>
</dialog>
