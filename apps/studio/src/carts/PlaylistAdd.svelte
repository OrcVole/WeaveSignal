<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // Add carts to the playlist on the desk (1.4; ADR-0304): tick them bank by bank, or take a
  // whole bank in key order; they go at the end of the list in the order chosen. Opened by
  // Add… in the playlist's column. Panel name `carts.playlist-add` (ADR-0070).
  //
  // A pad never adds to a list: on air a pad fires. So adding is a dialog of ticks, and nothing
  // in it starts a sound. A station playlist takes the station's carts only; a show's takes its
  // own and the station's. The same cart may be in a list more than once: add it again.
  import { untrack } from 'svelte';
  import { cartKey } from '../../../../packages/ui/keymap.ts';
  import { bankAt, bankOwner, cartsAt, type Cart } from '../../../../packages/ui/carts.ts';
  import { addListCarts, type WindowDesk } from '../lib/playlistDesk.ts';
  import { dur } from '../lib/format.ts';
  import { reloadPlaylists, say, studio, takePlaylists } from '../lib/studio.svelte.ts';
  import { dialogKeys } from '../schedule/rule/keys.ts';

  interface Props {
    desk: WindowDesk | null;
  }
  const { desk: d }: Props = $props();

  let dialogEl = $state<HTMLDialogElement | null>(null);
  let busy = $state(false);
  let error = $state('');
  let tab = $state(1);
  /** The carts chosen, in the order they were ticked: the order they are added in. */
  let picks = $state<string[]>([]);

  const cat = $derived(studio.catalogue);
  const list = $derived(d?.list ?? null);
  const room = $derived(Math.max(0, (studio.playlists?.max_rows ?? 200) - (list?.rows.length ?? 0)));
  const carts = $derived([...cartsAt(cat, tab)].sort((a, b) => a.slot - b.slot));
  /** A station playlist takes the station's carts only. */
  const fits = (c: Cart) => d?.owner !== null || (c.show ?? null) === null;
  const chosen = $derived(picks.map((id) => cat?.carts.find((c) => c.id === id)).filter((c): c is Cart => !!c));

  $effect(() => {
    const open = studio.playlistDialog === 'add' && !!list;
    if (!dialogEl) return;
    untrack(() => {
      if (open && !dialogEl!.open) {
        error = '';
        picks = [];
        tab = studio.bank;
        dialogEl!.showModal();
      } else if (!open && dialogEl!.open) dialogEl!.close();
    });
  });

  function leave() {
    if (busy) return;
    studio.playlistDialog = null;
  }
  function toggle(c: Cart) {
    error = '';
    if (picks.includes(c.id)) picks = picks.filter((x) => x !== c.id);
    else if (picks.length < room) picks = [...picks, c.id];
    else error = `A playlist holds ${studio.playlists?.max_rows ?? 200} tracks at most: there is room for ${room} more.`;
  }
  function wholeBank() {
    error = '';
    const more = carts.filter((c) => fits(c) && !picks.includes(c.id)).map((c) => c.id);
    const taken = more.slice(0, Math.max(0, room - picks.length));
    picks = [...picks, ...taken];
    if (taken.length < more.length) error = `There was room for ${taken.length} of this bank’s ${more.length}: a playlist holds ${studio.playlists?.max_rows ?? 200} tracks at most.`;
  }
  async function save() {
    if (!list || !picks.length || busy) return;
    busy = true;
    error = '';
    try {
      const n = picks.length;
      takePlaylists(await addListCarts(list, picks));
      say('good', n === 1 ? 'Track added' : `${n} tracks added`, `At the end of “${list.name}”. Move one with the arrows on its row.`);
      studio.playlistDialog = null;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      if ((e as { status?: number } | null)?.status === 409) void reloadPlaylists();
    } finally {
      busy = false;
    }
  }
  function onKeys(e: KeyboardEvent) {
    if (!dialogEl) return;
    dialogKeys(e, dialogEl, leave, () => void save());
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dialogEl}
  class="wz carts pldlg"
  data-panel="carts.playlist-add"
  aria-labelledby="pa-h"
  tabindex="-1"
  onkeydown={onKeys}
  oncancel={(e) => {
    e.preventDefault();
    leave();
  }}
  onclose={() => (studio.playlistDialog === 'add' ? (studio.playlistDialog = null) : undefined)}
>
  {#if studio.playlistDialog === 'add' && list}
    <div class="head">
      <h2 id="pa-h" data-panel-title tabindex="-1">Add to <span class="of">“{list.name}”</span></h2>
      <p class="small">
        Tick carts from the wall, or take a whole bank in key order. They go at the end of the list, in the order you choose them.
        {d?.owner === null ? 'A station playlist takes the station’s carts only.' : ''}
      </p>
      <p class="f8"><svg aria-hidden="true" width="14" height="14"><use href="#g-hold" /></svg>While this is open, <kbd>F8</kbd> does nothing.</p>
    </div>

    <form
      onsubmit={(e) => {
        e.preventDefault();
        void save();
      }}
      novalidate
      aria-busy={busy || undefined}
    >
      <div class="tabs" role="group" aria-label="Bank">
        {#each [1, 2, 3, 4, 5] as n (n)}
          {@const b = bankAt(cat, n)}
          {#if b}
            <button type="button" aria-pressed={tab === n} style="--bank-colour:var(--cart-{b.colour_slot})" disabled={busy} onclick={() => (tab = n)}
              ><span class="band" aria-hidden="true"></span>{b.name}<span class="small">{bankOwner(b)}</span></button
            >
          {/if}
        {/each}
        <button type="button" class="whole" disabled={busy || !carts.some((c) => fits(c) && !picks.includes(c.id))} onclick={wholeBank}><span class="band" aria-hidden="true"></span>Take the whole bank, in key order</button>
      </div>

      {#if carts.length}
        <ul class="pick" aria-label="Carts of {bankAt(cat, tab)?.name ?? `bank ${tab}`}">
          {#each carts as c (c.id)}
            {@const ok = fits(c)}
            {@const at = picks.indexOf(c.id)}
            <li>
              <label class:off={!ok} title={ok ? undefined : 'A station playlist takes the station’s carts only'}>
                <input type="checkbox" checked={at >= 0} disabled={busy || !ok} onchange={() => toggle(c)} />
                <kbd>{cartKey(c.slot)}</kbd>
                <span class="lb">{c.label}{#if c.missing}{' '}<span class="small">· file missing</span>{/if}</span>
                <span class="du num">{at >= 0 ? `${at + 1}` : c.mode === 'bed' ? 'loop' : dur(c.duration_ms + 999)}</span>
              </label>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="none">This bank holds no carts yet.</p>
      {/if}

      <p class="picked" role="status">
        {#if chosen.length}<b>{chosen.length} chosen:</b> {chosen.map((c) => c.label).join(', ')}{:else}Nothing chosen yet.{/if}
      </p>
      {#if error}<p class="err" role="alert" data-testid="pa-problem"><b>Not done.</b> {error}</p>{/if}

      <div class="acts">
        <button type="button" class="btn quiet" onclick={leave} disabled={busy}>Cancel <kbd>Esc</kbd></button>
        <button type="submit" class="btn primary" disabled={busy || !picks.length} aria-busy={busy || undefined}>{busy ? 'Adding…' : picks.length > 1 ? `Add ${picks.length} tracks` : picks.length ? 'Add 1 track' : 'Add'} <kbd>⏎</kbd></button>
      </div>
    </form>
  {/if}
</dialog>
