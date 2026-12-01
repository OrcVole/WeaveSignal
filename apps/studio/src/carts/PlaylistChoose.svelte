<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // The playlists (1.4; ADR-0304): the show's own and the station's shared ones; make one, put
  // one on the desk, start it from the top, take it off, rename or delete. Opened by Playlist…
  // in the bank strip. Panel name `carts.playlist-choose` (ADR-0070).
  //
  // Each owner, the station and each show, has one list on its desk at most. F8 plays the show's
  // own while that show has the air, and the station's otherwise, so the dialog says which desk a
  // list goes on. Nothing here starts a sound, and nothing goes on a desk by itself. A dialog
  // owns the keyboard, so F8 does nothing while it is open, and it says so.
  import { tick, untrack } from 'svelte';
  import type { ListedPlaylist } from '../../../../packages/ui/playlist.ts';
  import { account } from '../lib/account.svelte.ts';
  import * as api from '../lib/api.ts';
  import { NOT_YOURS, mayChange } from '../lib/cartEdit.ts';
  import { cartShowName } from '../lib/cartEdit.svelte.ts';
  import { listLength, listNameProblem, listsOf, renameList, runOf } from '../lib/playlistDesk.ts';
  import { preparing } from '../lib/prepare.svelte.ts';
  import { reloadPlaylists, studio, takePlaylists } from '../lib/studio.svelte.ts';
  import { dialogKeys } from '../schedule/rule/keys.ts';

  type Owner = string | null;
  let dialogEl = $state<HTMLDialogElement | null>(null);
  let busy = $state(false);
  let error = $state('');
  /** The list being renamed or asked about, and the name being typed. */
  let renaming = $state<string | null>(null);
  let removing = $state<string | null>(null);
  let name = $state('');
  /** A new list's name, by owner (`''` is the station). */
  let fresh = $state<Record<string, string>>({});

  const cat = $derived(studio.playlists);
  const show = $derived(studio.cartShow);
  const showName = $derived(cartShowName() ?? 'The show');
  const prep = $derived(preparing());
  /** The owners this window lists: its show's own first, then the station's. */
  const owners = $derived<Owner[]>(show === null ? [null] : [show, null]);
  const onAirShow = $derived(studio.view?.step?.show?.slug ?? null);
  const may = (o: Owner) => mayChange(o, account.me, studio.view?.step, prep);
  const whose = (o: Owner) => (o === null ? 'The station’s' : `${showName}’s own`);
  const key = (o: Owner) => o ?? '';

  $effect(() => {
    const open = studio.playlistDialog === 'choose';
    if (!dialogEl) return;
    untrack(() => {
      if (open && !dialogEl!.open) {
        error = '';
        renaming = removing = null;
        fresh = {};
        dialogEl!.showModal();
        void reloadPlaylists();
      } else if (!open && dialogEl!.open) dialogEl!.close();
    });
  });

  function leave() {
    if (busy) return;
    studio.playlistDialog = null;
  }

  async function act(p: Promise<unknown>): Promise<boolean> {
    busy = true;
    error = '';
    try {
      const r = (await p) as api.PlaylistAnswer;
      takePlaylists('catalogue' in r ? r.catalogue : r);
      return true;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      if ((e as { status?: number } | null)?.status === 409) void reloadPlaylists();
      return false;
    } finally {
      busy = false;
    }
  }

  async function make(o: Owner) {
    const n = (fresh[key(o)] ?? '').trim();
    const problem = listNameProblem(n, listsOf(cat, o));
    if (problem) return void (error = problem);
    if (await act(api.makePlaylist(n, o))) {
      fresh = { ...fresh, [key(o)]: '' };
      await tick();
      const made = listsOf(studio.playlists, o).find((l) => l.name === n);
      if (made) dialogEl?.querySelector<HTMLElement>(`[data-list="${made.id}"] [data-do="put"]`)?.focus();
    }
  }
  function askRename(l: ListedPlaylist) {
    removing = null;
    renaming = l.id;
    name = l.name;
    error = '';
    void tick().then(() => dialogEl?.querySelector<HTMLInputElement>('#pc-rename')?.select());
  }
  async function rename(l: ListedPlaylist) {
    const problem = listNameProblem(name, listsOf(cat, l.show ?? null).filter((x) => x.id !== l.id));
    if (problem) return void (error = problem);
    if (name.trim() === l.name || (await act(renameList(l, name.trim())))) renaming = null;
  }
  async function remove(l: ListedPlaylist) {
    if (await act(api.deletePlaylist(l.id, l.version))) removing = null;
  }
  const put = (l: ListedPlaylist, restart = false) => act(api.runPlaylist({ show: l.show ?? null, playlist: l.id, restart }));
  const takeOff = (o: Owner) => act(api.runPlaylist({ show: o, playlist: null }));

  function onKeys(e: KeyboardEvent) {
    if (!dialogEl) return;
    dialogKeys(e, dialogEl, leave, () => {});
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dialogEl}
  class="wz carts pldlg"
  data-panel="carts.playlist-choose"
  aria-labelledby="pc-h"
  tabindex="-1"
  onkeydown={onKeys}
  oncancel={(e) => {
    e.preventDefault();
    leave();
  }}
  onclose={() => (studio.playlistDialog === 'choose' ? (studio.playlistDialog = null) : undefined)}
>
  {#if studio.playlistDialog === 'choose'}
    <div class="head">
      <h2 id="pc-h" data-panel-title tabindex="-1">Playlists</h2>
      <p class="small">
        A playlist is a running order of carts from the wall. One is on the desk at a time: <kbd>F8</kbd> plays its next track{#if show !== null}; {showName}’s own while {showName} has the air, and the station’s otherwise{/if}.
      </p>
      <p class="f8"><svg aria-hidden="true" width="14" height="14"><use href="#g-hold" /></svg>While this is open, <kbd>F8</kbd> does nothing.</p>
    </div>

    <div class="body" aria-busy={busy || undefined}>
      {#if !cat}
        <p class="none">Reading the playlists…</p>
      {:else}
        {#each owners as o (key(o))}
          {@const lists = listsOf(cat, o)}
          {@const run = runOf(cat, o)}
          {@const can = may(o)}
          <section class="owner" aria-labelledby="pc-o-{key(o) || 'station'}">
            <h3 id="pc-o-{key(o) || 'station'}">
              {whose(o)}
              <small>{o === null ? 'any show may use them; any member of staff changes them' : `changed by an admin, a producer or ${showName}’s presenter`}{#if o !== null && onAirShow === o}{' · on air now'}{/if}</small>
            </h3>
            {#if !lists.length}<p class="none">None yet.</p>{/if}
            <ul class="lists">
              {#each lists as l (l.id)}
                {@const on = run?.playlist === l.id}
                <li class:on data-list={l.id}>
                  <span class="nm">
                    <b>{l.name}</b>
                    <span
                      >{listLength(l)} · {l.play_through ? 'plays through' : 'waits for Next'}{#if on}{' '}<span class="state sm hollow hollow-accent"><svg class="g-accent" aria-hidden="true"><use href="#g-next" /></svg>On the desk</span>{/if}</span
                    >
                  </span>
                  <span class="do">
                    {#if on}
                      <button type="button" class="btn sm" disabled={busy || !can || !l.rows.length} title={can ? 'Put the mark back on the first track and forget what has played. Nothing starts.' : NOT_YOURS(showName)} onclick={() => put(l, true)}>From the top</button>
                      <button type="button" class="btn sm" disabled={busy || !can} title={can ? 'Take it off the desk. A track that is playing plays out; nothing follows it.' : NOT_YOURS(showName)} onclick={() => takeOff(o)}>Take off the desk</button>
                    {:else}
                      <button type="button" class="btn sm primary" data-do="put" disabled={busy || !can} title={can ? 'Put it on the desk, in place of the one there. Nothing starts.' : NOT_YOURS(showName)} onclick={() => put(l)}>Put on the desk</button>
                    {/if}
                    <button type="button" class="btn sm quiet" disabled={busy || !can} onclick={() => askRename(l)}>Rename</button>
                    <button
                      type="button"
                      class="btn sm quiet"
                      disabled={busy || !can}
                      onclick={() => {
                        renaming = null;
                        removing = l.id;
                        error = '';
                      }}>Delete…</button
                    >
                  </span>
                  {#if renaming === l.id}
                    <form
                      class="inl"
                      onsubmit={(e) => {
                        e.preventDefault();
                        void rename(l);
                      }}
                    >
                      <div class="rowf">
                        <label class="sr-only" for="pc-rename">New name for {l.name}</label>
                        <input id="pc-rename" type="text" bind:value={name} maxlength="80" autocomplete="off" disabled={busy} />
                        <button type="submit" class="btn sm primary" disabled={busy}>Save name</button>
                        <button type="button" class="btn sm quiet" disabled={busy} onclick={() => (renaming = null)}>Cancel</button>
                      </div>
                    </form>
                  {:else if removing === l.id}
                    <div class="inl ask" role="group" aria-label="Delete {l.name}?">
                      <span><b>Delete “{l.name}”?</b> {l.rows.length === 0 ? 'It is empty.' : `Its ${l.rows.length === 1 ? 'track goes' : `${l.rows.length} tracks go`} from the list; the carts stay on the wall.`}{on ? ' It is on the desk: a track that is playing plays out, and nothing follows it.' : ''} This cannot be undone.</span>
                      <div class="rowf">
                        <button type="button" class="btn sm primary" disabled={busy} onclick={() => (removing = null)}>Keep it</button>
                        <button type="button" class="btn sm danger-hollow" disabled={busy} onclick={() => remove(l)}>Delete playlist</button>
                      </div>
                    </div>
                  {/if}
                </li>
              {/each}
            </ul>
            {#if can}
              <form
                class="newl"
                onsubmit={(e) => {
                  e.preventDefault();
                  void make(o);
                }}
              >
                <label class="sr-only" for="pc-new-{key(o) || 'station'}">A new playlist of {o === null ? 'the station’s' : `${showName}’s own`}: its name</label>
                <input id="pc-new-{key(o) || 'station'}" type="text" maxlength="80" autocomplete="off" placeholder={o === null ? 'A new station playlist: its name' : `A new playlist for ${showName}: its name`} bind:value={fresh[key(o)]} disabled={busy || lists.length >= cat.max_lists} />
                <button type="submit" class="btn sm" disabled={busy || lists.length >= cat.max_lists || !(fresh[key(o)] ?? '').trim()}>New playlist</button>
                {#if lists.length >= cat.max_lists}<span class="small">{cat.max_lists} at most.</span>{/if}
              </form>
            {:else}
              <p class="none">{NOT_YOURS(showName).replace('its own bank', 'its playlists')}</p>
            {/if}
          </section>
        {/each}
      {/if}
      {#if error}<p class="err" role="alert" data-testid="pc-problem"><b>Not done.</b> {error}</p>{/if}
    </div>

    <div class="acts">
      <button type="button" class="btn primary" onclick={leave} disabled={busy}>Done <kbd>Esc</kbd></button>
    </div>
  {/if}
</dialog>
