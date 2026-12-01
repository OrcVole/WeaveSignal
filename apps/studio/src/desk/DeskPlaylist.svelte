<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // The playlist on the Desk tab (1.4; ADR-0304): two lines under the six carts, what plays
  // with its time left and NEXT, the row F8 plays, always with its key. Drawn only while a
  // playlist is on this window's desk. Panel name `desk.playlist` (ADR-0070): it sits inside
  // the carts panel, so the right column keeps its rows and its height budget.
  //
  // `bar`: the same two facts as one item of the desk's status bar, for the one-column desk
  // (a window at most 1,400 px wide, or a large text size), where the carts are below the
  // fold and the status bar stays in sight.
  //
  // NEXT here is the playlist's row; `desk.next` is the next DJ's seat. The word is drawn only
  // inside the playlist's own two panels, and never without F8.
  //
  // `rehearsal`: the same two lines under the rehearsal desk's carts (panel `rehearsal.playlist`),
  // for the rehearsed show's list on the rehearsal's own mark. Its press goes to the rehearsal
  // (never to the live desk), a window that only watches has it switched off with the reason,
  // and the station's own sentence says that nothing follows a track there.
  import { heldWhy, listChip } from '../../../../packages/ui/playlist.ts';
  import { run } from '../lib/actions.ts';
  import { rowTime, type WindowDesk } from '../lib/playlistDesk.ts';
  import { preparing } from '../lib/prepare.svelte.ts';
  import { OFF_WHY } from '../lib/prepare.ts';

  interface Props {
    desk: WindowDesk;
    bar?: boolean;
    /** At the rehearsal desk: what Next does there, why it is off (a window that watches), and
     *  the station's sentence for a list in rehearsal. */
    rehearsal?: { next: () => void; off: string | null; words: string } | null;
  }
  const { desk: d, bar = false, rehearsal = null }: Props = $props();

  /** A preparing window drives a rehearsal as a live one does: its own rule is the live desk's. */
  const prep = $derived(rehearsal ? !!rehearsal.off : preparing());
  const offWhy = $derived(rehearsal ? (rehearsal.off ?? '') : OFF_WHY);
  const chip = $derived(listChip(d.state));
  const playing = $derived(d.rows.find((r) => r.state === 'playing' || r.state === 'ending' || r.state === 'stopping') ?? null);
  const next = $derived(d.rows.find((r) => r.next) ?? null);
  const why = $derived(d.state === 'held' ? heldWhy(d.held) : '');
  const says = $derived(
    `Playlist ${d.name}, ${chip.word}. ${playing ? `Playing ${playing.row.label}${playing.leftMs === null ? ', looping' : `, ${rowTime(playing).replace('−', '')} left`}. ` : ''}${next ? `Next, F8: ${next.row.label}.` : d.state === 'ended' ? 'The list has ended.' : ''}`,
  );
</script>

{#if bar}
  <span class="item plbar" data-testid="playlist-bar" title={says}
    ><svg aria-hidden="true"><use href="#{playing ? 'g-play' : 'g-next'}" /></svg>Playlist{' '}{#if playing}<b>{playing.row.label}</b>{' '}<span class="num">{rowTime(playing)}</span>{' '}{:else if why}<b>held</b>{' '}{/if}{#if next}<span class="nx">· next <kbd>F8</kbd></span>{' '}<b>{next.row.label}</b>{:else if d.state === 'ended'}<span>· ended</span>{/if}</span
  >
{:else}
  <div class="dplist" data-panel={rehearsal ? 'rehearsal.playlist' : 'desk.playlist'} data-state={d.state} role="group" aria-label={rehearsal ? `In the rehearsal. ${says} ${rehearsal.words}` : says}>
    <div class="dh">
      <!-- The list's name is the panel's title: the carts panel it sits in has no room for a label
           beside it and the list's word (the design's own head is "Friday set · PLAYS THROUGH"). -->
      <span class="sr-only">Playlist</span><b data-panel-title title={d.owner === null ? 'The station’s playlist' : 'The show’s own playlist'}>{d.name}</b>
      <span class="state sm {chip.cls}" title={rehearsal?.words || undefined}><svg class={chip.glyphCls} aria-hidden="true"><use href="#{chip.glyph}" /></svg>{chip.word}</span>
    </div>
    {#if playing}
      <div class="dl {playing.state === 'ending' ? 'playing ending' : 'playing'}" data-testid="playlist-playing">
        <svg aria-hidden="true"><use href="#g-play" /></svg>
        <span class="w">{playing.n} {playing.row.label}{#if playing.row.detail}{' '}<small>· {playing.row.detail}</small>{/if}</span>{' '}
        <span class="t num">{rowTime(playing)}</span>
      </div>
    {:else if why}
      <p class="heldwhy" role="status">{why}</p>
    {:else}
      <!-- In rehearsal the station's own sentence stands here: nothing follows a track there,
           whatever the list's setting. -->
      <div class="dl quiet"><span></span><span class="w">{rehearsal ? rehearsal.words || 'Nothing from the list is playing' : d.live ? 'Nothing from the list is playing' : 'This window is preparing: the list plays nothing from here'}</span><span></span></div>
    {/if}
    {#if next}
      <button
        type="button"
        class="dl"
        data-testid="playlist-next"
        disabled={prep}
        title={prep ? offWhy : rehearsal ? 'Play it now into the rehearsal (F8); the track that plays fades out. The live list does not move.' : 'Play it now (F8); the track that plays fades out'}
        aria-label="Next, F8: play {next.n}, {next.row.label}{rehearsal ? ', into the rehearsal' : ''}"
        onclick={() => (rehearsal ? rehearsal.next() : run({ type: 'playlist-next' }))}
      >
        <svg class="g-accent" aria-hidden="true"><use href="#g-next" /></svg>
        <span class="w"><span class="nx">Next <kbd>F8</kbd></span>{' '}{next.n} {next.row.label}</span>{' '}
        <span class="t num">{rowTime(next)}</span>
      </button>
    {:else}
      <div class="dl quiet"><span></span><span class="w">{d.list && !d.rows.length ? 'No tracks yet: Add… on the Carts tab' : d.list ? 'The list has ended' : 'Reading the list…'}</span><span></span></div>
    {/if}
  </div>
{/if}
