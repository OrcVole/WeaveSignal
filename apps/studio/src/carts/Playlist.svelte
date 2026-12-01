<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // The playlist on the desk (1.4; ADR-0304; design note 1-4-dj-playlist.md section 3): a
  // column right of the cart wall, drawn only while a playlist is on this window's desk. Its
  // rows in order; the one that plays, with its time left; the mark NEXT, always with its key;
  // what is left and about when it ends; and Next, Stop, Cue and Add…. Panel name
  // `carts.playlist` (ADR-0070).
  //
  // The list is the station's, not the window's: every live window sees the same rows, mark
  // and times, and what is drawn here comes from the view (lib/playlistDesk.ts). A preparing
  // window is shown its own show's list, sets it up, and plays nothing.
  //
  // Keys. F8, F9 and ⇧F8 are the keymap's, on every tab. Inside the column nothing takes a
  // letter (on this tab every letter of the left hand is a cart): the rows are reached with
  // Tab, moved through with ↑ and ↓, and a row's tools are buttons. ⏎ on a row does nothing, so
  // it never means "fire" in one panel and "mark" in the other.
  import { tick } from 'svelte';
  import { CHIP } from '../../../../packages/ui/states.ts';
  import { LIST_WHY, PLAYLIST_CHIP, heldWhy, listChip, listLeft, placeOf, type RowNow } from '../../../../packages/ui/playlist.ts';
  import { run } from '../lib/actions.ts';
  import { account } from '../lib/account.svelte.ts';
  import * as api from '../lib/api.ts';
  import { NOT_YOURS, mayChange } from '../lib/cartEdit.ts';
  import { cartShowName } from '../lib/cartEdit.svelte.ts';
  import { changeLists, leftWords, moveListRow, removeListRow, rowAria, rowTime, rowWord, setPlayThrough, type WindowDesk } from '../lib/playlistDesk.ts';
  import { preparing } from '../lib/prepare.svelte.ts';
  import { OFF_WHY } from '../lib/prepare.ts';
  import { stationNow, studio } from '../lib/studio.svelte.ts';
  import { setup } from '../lib/wizard.svelte.ts';

  interface Props {
    desk: WindowDesk;
  }
  const { desk: d }: Props = $props();

  const prep = $derived(preparing());
  const now = $derived(stationNow());
  const chip = $derived(listChip(d.state));
  const place = $derived(placeOf(d.rows));
  const left = $derived(listLeft(d.rows));
  const leftSays = $derived(leftWords(left, now));
  /** Whose list it is, in words. */
  const ownerName = $derived(d.owner === null ? null : (setup.shows.find((s) => s.slug === d.owner)?.name ?? cartShowName() ?? 'the show'));
  const whose = $derived(ownerName === null ? 'The station’s playlist, which any show may use' : `${ownerName}’s own playlist`);
  /** This window may change the list, as far as it can tell; the station has the last word. */
  const canChange = $derived(mayChange(d.owner, account.me, studio.view?.step, prep));
  const notYours = $derived(NOT_YOURS(ownerName ?? 'the show').replace('its own bank', 'its playlists'));
  let busy = $state(false);
  /** The row Tab comes back to: the one the focus was last on. */
  let focus = $state<string | null>(null);
  /** The row whose tools are shown: the one the focus is on now. */
  let shown = $state<string | null>(null);
  let rowsEl = $state<HTMLElement | null>(null);
  let afterEl = $state<HTMLDetailsElement | null>(null);

  async function change(p: Promise<unknown>): Promise<boolean> {
    const keep = shown;
    busy = true;
    try {
      return await changeLists(p as Promise<never>);
    } finally {
      busy = false;
      // A button that was disabled while its save was on its way loses the focus. The focus
      // goes back to its row, so the tools are shown where the focus is and nowhere else.
      await tick();
      if (keep && rowsEl && !rowsEl.contains(document.activeElement)) {
        const row = rowsEl.querySelector<HTMLElement>(`[data-row="${keep}"]`);
        if (row) row.focus();
      }
    }
  }

  async function move(r: RowNow, by: -1 | 1) {
    if (!d.list) return;
    if (await change(moveListRow(d.list, r.n - 1, by))) {
      await tick();
      rowsEl?.querySelector<HTMLElement>(`[data-row="${r.row.id}"]`)?.focus();
    }
  }
  async function remove(r: RowNow) {
    if (!d.list) return;
    const after = d.rows[r.n]?.row.id ?? d.rows[r.n - 2]?.row.id ?? null;
    if (await change(removeListRow(d.list, r.row.id))) {
      await tick();
      (after ? rowsEl?.querySelector<HTMLElement>(`[data-row="${after}"]`) : null)?.focus();
    }
  }
  const nextFromHere = (r: RowNow) => change(api.runPlaylist({ show: d.owner, playlist: d.id, next: r.row.id }));
  async function setAfter(through: boolean) {
    if (afterEl) afterEl.open = false;
    if (!d.list || through === d.playThrough) return;
    await change(setPlayThrough(d.list, through));
  }

  // ↑ and ↓ move through the rows while one has the focus; ⏎ and Space on a row do nothing.
  function rowKeys(e: KeyboardEvent, r: RowNow) {
    if (e.target !== e.currentTarget) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Home' || e.key === 'End') {
      e.preventDefault();
      const to = e.key === 'Home' ? d.rows[0] : e.key === 'End' ? d.rows.at(-1) : d.rows[r.n - 1 + (e.key === 'ArrowDown' ? 1 : -1)];
      if (to) rowsEl?.querySelector<HTMLElement>(`[data-row="${to.row.id}"]`)?.focus();
    } else if (e.key === 'Enter' || e.key === ' ') e.preventDefault();
  }

  // The list scrolls inside itself and keeps the playing row and NEXT in sight, unless the
  // person is among the rows themselves.
  const sight = $derived(`${d.playing?.row ?? ''}|${d.next ?? ''}`);
  $effect(() => {
    void sight;
    const list = rowsEl;
    if (!list || list.contains(document.activeElement)) return;
    // Only the list itself is scrolled, never the tab around it: where the list stands under
    // the wall (a narrow window), a start must not pull the page down and move the pads.
    for (const id of [d.rows.find((r) => r.next)?.row.id ?? d.next, d.playing?.row]) {
      const row = id ? list.querySelector<HTMLElement>(`[data-row="${id}"]`) : null;
      if (!row) continue;
      // The list is the rows' offset parent (styles/playlist.css), so this is the row's place in it.
      const top = row.offsetTop;
      if (top < list.scrollTop) list.scrollTop = top;
      else if (top + row.offsetHeight > list.scrollTop + list.clientHeight) list.scrollTop = top + row.offsetHeight - list.clientHeight;
    }
  });
  /** The row Tab lands on: the one last focused, else the playing row, NEXT, or the first. */
  const tabStop = $derived(focus && d.rows.some((r) => r.row.id === focus) ? focus : (d.playing?.row ?? d.next ?? d.rows[0]?.row.id ?? null));
</script>

<aside class="plist" data-panel="carts.playlist" data-state={d.state} aria-label="Playlist: {d.name}">
  <header class="plhead">
    <div class="l1">
      <span class="caps" data-panel-title>Playlist</span>
      <b class="name" title={whose}>{d.name}</b>
      {#if d.rows.length}<span class="count num" title="Where the list is: the track that plays, or the one Next plays">{place.at} of {place.of}</span>{/if}
    </div>
    <div class="l2">
      <details class="after" bind:this={afterEl}>
        <summary aria-label="{chip.word}. After each track: {d.playThrough ? 'play the next one' : 'wait for Next'}. Change it" title={d.state === 'held' ? LIST_WHY.held : LIST_WHY[d.playThrough ? 'plays_through' : 'waits_for_next']}>
          <span class="state sm {chip.cls}"><svg class={chip.glyphCls} aria-hidden="true"><use href="#{chip.glyph}" /></svg>{chip.word}</span><svg class="caret" viewBox="0 0 10 10" aria-hidden="true"><path d="M2 3.5 5 6.5 8 3.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" /></svg>
        </summary>
        <div class="choice" role="group" aria-label="After each track">
          <span class="caps">After each track</span>
          <button type="button" class="opt" aria-pressed={!d.playThrough} disabled={busy || !canChange} onclick={() => setAfter(false)}><b>Wait for Next</b><span>Each track starts on <kbd>F8</kbd>.</span></button>
          <button type="button" class="opt" aria-pressed={d.playThrough} disabled={busy || !canChange} onclick={() => setAfter(true)}
            ><b>Play the next one</b><span>When a track runs out, the next starts by itself, until the show’s time ends. <kbd>F9</kbd> stops it.</span></button
          >
          {#if !canChange}<span class="small">{notYours}</span>{/if}
        </div>
      </details>
      <span class="whose small">{ownerName === null ? 'station' : 'show'}</span>
    </div>
    {#if d.state === 'held' && heldWhy(d.held)}
      <p class="why" role="status"><svg class="g-warning" aria-hidden="true"><use href="#g-hold" /></svg><span>{heldWhy(d.held)}</span></p>
    {:else if !d.live}
      <p class="why quiet keep"><span>This window is preparing: it sets the list up and plays nothing. The list goes on the desk with {ownerName ?? 'the show'}.</span></p>
    {:else if left.cannot}
      <p class="why quiet"><span>{left.cannot === 1 ? '1 track ahead cannot play and is' : `${left.cannot} tracks ahead cannot play and are`} passed over.</span></p>
    {/if}
  </header>

  {#if !d.list}
    <p class="empty">Reading the list…</p>
  {:else if !d.rows.length}
    <p class="empty"><b>No tracks yet.</b> Add… puts carts from the wall into the list. A pad never adds one: on air a pad fires.</p>
  {:else}
    <!-- A row's tools are shown while the focus is on it, and go when the focus leaves the list. -->
    <ol
      class="rows"
      bind:this={rowsEl}
      aria-label="{d.name}, {d.rows.length} {d.rows.length === 1 ? 'track' : 'tracks'}"
      onfocusout={(e) => {
        if (!(e.relatedTarget instanceof Node) || !e.currentTarget.contains(e.relatedTarget)) shown = null;
      }}
    >
      {#each d.rows as r (r.row.id)}
        {@const word = rowWord(r)}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <li
          class="row {r.state}"
          class:next={r.next}
          data-row={r.row.id}
          tabindex={tabStop === r.row.id ? 0 : -1}
          aria-label={rowAria(r)}
          aria-current={r.state === 'playing' || r.state === 'ending' ? 'true' : undefined}
          onfocusin={() => (focus = shown = r.row.id)}
          onkeydown={(e) => rowKeys(e, r)}
        >
          <span class="mark" aria-hidden="true"
            >{#if r.state === 'playing' || r.state === 'ending' || r.state === 'stopping'}<svg><use href="#g-play" /></svg>{:else if r.next}<svg class="g-accent"><use href="#g-next" /></svg>{/if}</span
          >
          <span class="n num" aria-hidden="true">{r.n}</span>
          <span class="what" aria-hidden="true">
            <b class="label">{r.row.label}</b>
            {#if r.state === 'removed'}
              <span class="sub"><span class="state sm {PLAYLIST_CHIP.removed.cls}"><svg aria-hidden="true"><use href="#{PLAYLIST_CHIP.removed.glyph}" /></svg>{PLAYLIST_CHIP.removed.word}</span>{' '}<span class="say">off the wall · passed over</span></span>
            {:else if r.state === 'missing'}
              <span class="sub"><span class="state sm {CHIP.fault.cls}"><svg class="g-critical" aria-hidden="true"><use href="#g-fault" /></svg>File missing</span>{' '}<span class="say">passed over</span></span>
            {:else if word}
              <span class="sub">{#if r.row.detail}<span class="say">{r.row.detail}</span>{' · '}{/if}<span class="word">{word}</span></span>
            {/if}
            {#if r.next}
              <span class="sub"><span class="state sm {PLAYLIST_CHIP.next.cls}"><svg class="g-accent" aria-hidden="true"><use href="#g-next" /></svg>{PLAYLIST_CHIP.next.word}</span>{' '}<kbd>F8</kbd></span>
            {/if}
          </span>
          <span class="t num" aria-hidden="true">{rowTime(r)}</span>
          {#if shown === r.row.id}
            <span class="tools" role="group" aria-label="{r.row.label}: move, remove, next from here">
              <button type="button" class="btn quiet sm ic" aria-label="Move {r.row.label} up" title={canChange ? 'Move up' : notYours} disabled={busy || !canChange || r.n === 1} onclick={() => move(r, -1)}><svg aria-hidden="true"><use href="#g-up" /></svg></button>
              <button type="button" class="btn quiet sm ic" aria-label="Move {r.row.label} down" title={canChange ? 'Move down' : notYours} disabled={busy || !canChange || r.n === d.rows.length} onclick={() => move(r, 1)}><svg aria-hidden="true"><use href="#g-down" /></svg></button>
              <button type="button" class="btn quiet sm" title={canChange ? 'Take it out of the list. Its cart stays on the wall.' : notYours} disabled={busy || !canChange} onclick={() => remove(r)}>Remove</button>
              {#if !r.next && r.state !== 'removed' && r.state !== 'missing'}
                <button type="button" class="btn quiet sm" title={canChange ? 'Put the mark here: F8 plays this track next. Nothing starts.' : notYours} disabled={busy || !canChange} onclick={() => nextFromHere(r)}>Next from here</button>
              {/if}
            </span>
          {/if}
        </li>
      {/each}
    </ol>
  {/if}

  <footer class="plfoot">
    {#if d.rows.length}
      <p class="left num" role="status" aria-live="off"><b>{d.state === 'ended' ? 'The list has ended' : leftSays.left}</b>{#if leftSays.ends && d.state !== 'ended' && (d.playing || d.playThrough)}{' '}<span>{leftSays.ends}</span>{/if}</p>
    {/if}
    <div class="acts">
      <button type="button" class="btn primary" disabled={prep || d.next === null} title={prep ? OFF_WHY : d.next === null ? 'The list has ended' : 'Play the NEXT track; the one playing fades out'} onclick={() => run({ type: 'playlist-next' })}>Next <kbd>F8</kbd></button>
      <button type="button" class="btn" disabled={prep || !d.playing} title={prep ? OFF_WHY : 'Fade the track the list is playing. The mark stays, and nothing else starts'} onclick={() => run({ type: 'playlist-stop' })}>Stop <kbd>F9</kbd></button>
      <button type="button" class="btn" disabled={prep || d.next === null} title={prep ? OFF_WHY : 'Hear the NEXT track in your headphones only; again takes it out'} onclick={() => run({ type: 'playlist-cue' })}>Cue <kbd>⇧F8</kbd></button>
      <button type="button" class="btn" aria-haspopup="dialog" disabled={!canChange || !d.list} title={canChange ? 'Add carts from the wall to the end of the list' : notYours} onclick={() => (studio.playlistDialog = 'add')}>Add…</button>
    </div>
  </footer>
</aside>
