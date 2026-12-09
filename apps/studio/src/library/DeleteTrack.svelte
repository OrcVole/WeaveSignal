<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // Delete a track, asked first (1.5; the design's section 3.3): what the station deletes, how
  // often the track is planned in the next 24 hours, and Switch it off instead. Keep it has the
  // focus and is what Esc does; Delete track is the hollow danger button, never a red fill.
  // Panel name `library.delete` (ADR-0070).
  import { onMount } from 'svelte';
  import * as lib from '../lib/library.ts';
  import { changeTrack, deleteTrack } from '../lib/library.svelte.ts';
  import type { Track } from '../lib/libraryApi.ts';
  import { stopIf } from '../lib/hear.svelte.ts';

  let { track, onclose }: { track: Track; onclose: () => void } = $props();

  let el = $state<HTMLDialogElement | null>(null);
  let busy = $state(false);
  let problem = $state('');
  const w = $derived(lib.deleteWords(track));

  onMount(() => {
    el?.showModal();
  });

  async function act(what: 'off' | 'delete') {
    if (busy) return;
    busy = true;
    problem = '';
    try {
      if (what === 'off') await changeTrack(track.id, { enabled: false });
      else {
        stopIf(`track:${track.id}`);
        await deleteTrack(track.id);
      }
      onclose();
    } catch (e) {
      problem = e instanceof Error ? e.message : 'The station did not answer. Try again.';
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={el} class="kdialog narrow" data-panel="library.delete" aria-labelledby="ld-h" oncancel={(e) => { e.preventDefault(); if (!busy) onclose(); }}>
  <h2 id="ld-h" data-panel-title>{w.title}</h2>
  {#each w.lines as line (line)}<p class="lead">{line}</p>{/each}
  {#if problem}<p class="err" role="alert">{problem}</p>{/if}
  <div class="acts">
    <!-- svelte-ignore a11y_autofocus -->
    <button type="button" class="btn" autofocus onclick={onclose} disabled={busy}>Keep it</button>
    {#if w.offer}<button type="button" class="btn" onclick={() => act('off')} disabled={busy}>Switch it off instead</button>{/if}
    <button type="button" class="btn danger-hollow" onclick={() => act('delete')} disabled={busy}>Delete track</button>
  </div>
</dialog>
