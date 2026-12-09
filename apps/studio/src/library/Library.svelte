<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // The Library tab (1.5; ⌃7; docs/reference/design/1-5-library-publishing.md): the station's
  // music, which automation plays between shows. A toolbar, the list with its search, filters
  // and sorts, a side column that is Play between shows or the chosen track's page, and a foot
  // that says how much space is left. An admin and a producer add and change tracks; a
  // presenter looks and listens; a screener has no tab.
  //
  // Not carts (fired by key, the Carts tab) and not a published episode (the Schedule tab).
  // Nothing here is a lamp: the library is never the air. Every limit shown is the station's.
  // Panel names `library.toolbar`, `library.list`, `library.space`, `library.unready`
  // (ADR-0070); the others are their own components'.
  import { onMount, tick, untrack } from 'svelte';
  import { account } from '../lib/account.svelte.ts';
  import { FieldError, chooseFiles, chosenFromFile, packaged } from '../lib/api.ts';
  import { hear, soundingKey, stopIf, toggle } from '../lib/hear.svelte.ts';
  import * as lib from '../lib/library.ts';
  import { categories, closeTrack, filtered, libraryUi, ls, moreTracks, openTrack, refreshLibrary, selectedTrack } from '../lib/library.svelte.ts';
  import { listenTrack, type Track, type TrackSort } from '../lib/libraryApi.ts';
  import { preparing } from '../lib/prepare.svelte.ts';
  import { say, studio } from '../lib/studio.svelte.ts';
  import { addTracks, trackJobs, uploads } from '../lib/uploads.svelte.ts';
  import { hm } from '../schedule/model.ts';
  import DeleteTrack from './DeleteTrack.svelte';
  import PlayBetween from './PlayBetween.svelte';
  import TrackPage from './TrackPage.svelte';
  import Upload from './Upload.svelte';

  const zone = $derived(studio.zone || Intl.DateTimeFormat().resolvedOptions().timeZone);
  const role = $derived(lib.libraryRole(account.me));
  const mayChange = $derived(role === 'change');
  const offline = $derived(studio.link !== 'live');
  const prep = $derived(preparing());
  const selected = $derived(selectedTrack());
  const cats = $derived(categories());
  const unplayed = $derived(new Set((ls.between?.categories ?? []).filter((c) => !lib.played(c)).map((c) => c.name)));
  const space = $derived(lib.spaceWords(ls.space, ls.ready === 'ok' ? ls.all : null));
  const countLine = $derived(lib.countLine({ matching: ls.matching, all: ls.all, all_ms: ls.allMs, switched_off: ls.switchedOff, shown: ls.tracks.length, filtered: filtered() }));
  const rows = $derived(trackJobs());

  // The first read waits until the station has said who this is: an account with no Library is
  // told so here, not refused by the station.
  let started = false;
  $effect(() => {
    if (started || !account.loaded) return;
    started = true;
    untrack(() => {
      if (!account.me) ls.ready = lib.unreadyOf(new FieldError(401, '', null));
      else if (role === 'none') ls.ready = lib.unreadyOf(new FieldError(403, '', null));
      else void refreshLibrary();
    });
  });

  // A track was added, or the link came back: the list is the station's, so it is read again.
  let seenAdded = untrack(() => uploads.addedTick);
  let wasOffline = untrack(() => offline);
  let again: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const added = uploads.addedTick;
    const off = offline;
    untrack(() => {
      const back = wasOffline && !off;
      wasOffline = off;
      if (added === seenAdded && !back) return;
      seenAdded = added;
      clearTimeout(again);
      again = setTimeout(() => void refreshLibrary(), back ? 0 : 600);
    });
  });

  // After a batch: what was added, and whether its category plays.
  let batchSeen = 0;
  $effect(() => {
    const going = rows.some((r) => lib.going(r.state));
    const added = rows.filter((r) => r.state === 'added' && r.track).map((r) => r.track!.category);
    untrack(() => {
      if (going || added.length === 0 || added.length === batchSeen) {
        if (going) batchSeen = -1;
        return;
      }
      batchSeen = added.length;
      ls.note = lib.batchNote(added, ls.between);
    });
  });

  // Leaving the tab stops what sounds (the rule: it stops when the tab is left).
  onMount(() => () => {
    clearTimeout(again);
    clearTimeout(typing);
    stopIf('track:');
  });

  // ---- the filter and the sort ----
  let searchEl = $state<HTMLInputElement | null>(null);
  let typing: ReturnType<typeof setTimeout> | undefined;
  function filterNow() {
    clearTimeout(typing);
    at = 0;
    void refreshLibrary();
  }
  function filterSoon() {
    clearTimeout(typing);
    typing = setTimeout(() => filterNow(), 250);
  }
  function clearFilter() {
    ls.filter = { q: '', category: '', length: '', loudness: '', playing: '' };
    filterNow();
  }
  function sortBy(s: TrackSort) {
    if (ls.sort === s) return;
    ls.sort = s;
    filterNow();
  }

  // ---- adding ----
  let fileEl = $state<HTMLInputElement | null>(null);
  async function add() {
    if (!mayChange) {
      say('warning', lib.READ_ONLY_ADD.title, lib.READ_ONLY_ADD.message, 6000);
      return;
    }
    if (ls.ready !== 'ok' || offline) return;
    if (lib.spaceState(ls.space) === 'none') {
      uploads.open = 'noroom';
      return;
    }
    if (!uploads.category || !rows.length) uploads.category = ls.filter.category || (cats.some((c) => c.name === 'music') || !cats.length ? 'music' : cats[0].name);
    // The first press opens Adding tracks, which says what the station takes; with the panel
    // there already, the press goes straight to the chooser.
    if (!rows.length && uploads.open !== 'choose') {
      uploads.open = 'choose';
      return;
    }
    await pick();
  }
  async function pick() {
    if (ls.ready !== 'ok' || offline) return;
    if (packaged()) {
      try {
        addTracks(await chooseFiles('audio'));
      } catch (e) {
        say('warning', 'The files could not be chosen', e instanceof Error ? e.message : String(e), 8000);
      }
    } else fileEl?.click();
  }
  function chosen(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    addTracks([...(input.files ?? [])].map(chosenFromFile));
    input.value = '';
  }

  // Files dragged over the tab (a browser; the packaged window's webview takes a drop itself,
  // and gives the page no file, so the app offers the chooser only).
  let over = $state(false);
  let overs = 0;
  const droppable = $derived(mayChange && ls.ready === 'ok' && !offline && !packaged());
  const hasFiles = (e: DragEvent) => !!e.dataTransfer && [...e.dataTransfer.types].includes('Files');
  function dragenter(e: DragEvent) {
    if (!droppable || !hasFiles(e)) return;
    overs += 1;
    over = true;
  }
  function dragleave(e: DragEvent) {
    if (!droppable || !hasFiles(e)) return;
    overs = Math.max(0, overs - 1);
    if (!overs) over = false;
  }
  function dragover(e: DragEvent) {
    if (hasFiles(e)) e.preventDefault();
  }
  function drop(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    overs = 0;
    over = false;
    if (!droppable) return;
    if (lib.spaceState(ls.space) === 'none') {
      uploads.open = 'noroom';
      return;
    }
    addTracks([...(e.dataTransfer?.files ?? [])].map(chosenFromFile));
  }

  // ---- the list's own keys: one tab stop, ↑ ↓ move the row, ⏎ opens it, Space listens ----
  let listEl = $state<HTMLDivElement | null>(null);
  let at = $state(0);
  const cursor = $derived(Math.min(at, Math.max(0, ls.tracks.length - 1)));
  function move(by: number) {
    if (!ls.tracks.length) return;
    at = Math.max(0, Math.min(ls.tracks.length - 1, cursor + by));
    void tick().then(() => listEl?.querySelector('tr.at')?.scrollIntoView({ block: 'nearest' }));
  }
  function listen(t: Track) {
    if (offline) return;
    toggle(`track:${t.id}`, () => listenTrack(t.id), t.duration_ms);
  }
  async function open(t: Track, focus = false) {
    const i = ls.tracks.findIndex((x) => x.id === t.id);
    if (!openTrack(t)) {
      await tick();
      (document.querySelector('[data-panel="library.track"] .btn.primary') as HTMLElement | null)?.focus();
      return;
    }
    if (i >= 0) at = i;
    if (focus) {
      await tick();
      (document.querySelector('[data-panel="library.track"]') as HTMLElement | null)?.focus();
    }
  }
  function close() {
    if (!closeTrack()) {
      (document.querySelector('[data-panel="library.track"] .btn.primary') as HTMLElement | null)?.focus();
      return;
    }
    stopIf('track:');
    listEl?.focus();
  }

  // The keymap's presses, each acted on once.
  const seen = untrack(() => ({ ...libraryUi }));
  $effect(() => {
    const now = { ...libraryUi };
    untrack(() => {
      const pressed = (k: keyof typeof now) => {
        const yes = now[k] !== seen[k];
        seen[k] = now[k];
        return yes;
      };
      if (pressed('add')) void add();
      if (pressed('search') && ls.ready === 'ok') searchEl?.focus();
      if (pressed('up')) move(-1);
      if (pressed('down')) move(1);
      if (pressed('open') && ls.tracks[cursor]) void open(ls.tracks[cursor], true);
      if (pressed('listen')) {
        const inPage = !!document.activeElement?.closest?.('[data-panel="library.track"]');
        const t = inPage ? selected : ls.tracks[cursor];
        if (t) listen(t);
      }
      if (pressed('close') && ls.selected) close();
    });
  });

  // ---- deleting ----
  let deleting = $state<Track | null>(null);

  function showInList(t: Track) {
    ls.filter = { q: '', category: '', length: '', loudness: '', playing: '' };
    ls.sort = 'added';
    ls.selected = null;
    ls.one = null;
    void refreshLibrary().then(() => open(ls.tracks.find((x) => x.id === t.id) ?? t, true));
  }

  function tickIt(category: string) {
    ls.note = null;
    libraryAsk = category;
  }
  /** A category the note asked to be ticked under Play between shows. */
  let libraryAsk = $state<string | null>(null);

  const SORTS: { key: TrackSort; label: string; cls?: string }[] = [
    { key: 'title', label: 'Title' },
    { key: 'artist', label: 'Artist' },
    { key: 'category', label: 'Category' },
    { key: 'length', label: 'Length', cls: 'n' },
    { key: 'loudness', label: 'Loudness', cls: 'n' },
    { key: 'added', label: 'Added', cls: 'col-added' },
  ];
  const offlineWhy = 'Not connected. Adding tracks waits for the link.';
</script>

{#snippet arrow()}
  <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M5 2v6M2.5 4.5 5 2l2.5 2.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" /></svg>
{/snippet}

<div class="library" class:over data-surface="library" role="presentation" ondragenter={dragenter} ondragleave={dragleave} ondragover={dragover} ondrop={drop}>
  {#if ls.ready === 'loading'}
    <div class="center"><p role="status" class="small">Reading the library…</p></div>
  {:else if ls.ready !== 'ok'}
    {@const u = ls.ready}
    <div class="center">
      <section class="unready" data-panel="library.unready" aria-labelledby="lx-h">
        <svg class="big" aria-hidden="true"><use href="#g-disc" /></svg>
        <h2 id="lx-h" data-panel-title>{u.title}</h2>
        <p>{u.body}</p>
        {#if u.said}<p class="said mono">{u.said}</p>{/if}
        {#if u.retry}<button type="button" class="btn" onclick={() => { ls.ready = 'loading'; void refreshLibrary(); }}>Try again</button>{/if}
      </section>
    </div>
  {:else}
    <div class="toolbar" data-panel="library.toolbar">
      <h1 data-panel-title>Library <span class="sub">the station’s music</span></h1>
      {#if mayChange}
        <span class="spacer"></span>
        <button type="button" class="btn primary" onclick={add} aria-disabled={offline || undefined} title={offline ? offlineWhy : undefined}>Add tracks… <kbd>N</kbd></button>
        <input bind:this={fileEl} type="file" multiple hidden accept=".wav,.flac,.mp3,.ogg,.oga,.opus,.m4a,.aac,audio/*" onchange={chosen} />
      {:else}
        <span class="readonly">{lib.READ_ONLY}</span>
      {/if}
    </div>

    <div class="body" class:with-page={!!selected}>
      <div class="main">
        {#if offline}
          <div class="band warn" role="status">
            <span><svg class="g-warning" aria-hidden="true"><use href="#g-fault" /></svg></span>
            <div><p><strong>Not connected.</strong> This is the library as it was at {hm(ls.readAt || studio.now || Date.now(), zone)}; changes and listening wait for the link.</p></div>
          </div>
        {/if}
        {#if ls.note}
          <p class="noteline" role="status">
            <svg class="g-good" aria-hidden="true"><use href="#g-good" /></svg>
            <span>{ls.note.text}</span>
            {#if ls.note.unplayed}
              {#if lib.mayPlayBetween(account.me)}
                <button type="button" class="btn sm" onclick={() => tickIt(ls.note!.unplayed!)}>Tick it under Play between shows</button>
              {:else}
                <span class="quiet">An admin ticks it under Play between shows.</span>
              {/if}
            {/if}
            <button type="button" class="btn sm quiet" onclick={() => (ls.note = null)}>Dismiss</button>
          </p>
        {/if}

        {#if mayChange && (rows.length || uploads.open)}
          <Upload {cats} {offline} onpick={pick} onshow={showInList} />
        {/if}

        <section class="panel list" data-panel="library.list" aria-labelledby="ll-h">
          <div class="ph">
            <h2 id="ll-h" data-panel-title>{over ? 'Drop to add to the library' : ls.filter.category || 'Every track'}</h2>
            <span class="small">{countLine}</span>
            {#if filtered()}<button type="button" class="btn sm quiet" onclick={clearFilter}>Clear the filter</button>{/if}
            {#if ls.all > 0}
              <span class="spacer"></span>
              <div class="filters" role="group" aria-label="Narrow the list">
                <label class="search">
                  <span class="sr-only">Search a title, an artist or an album</span>
                  <input bind:this={searchEl} type="search" placeholder="Search a title, artist or album" bind:value={ls.filter.q} oninput={filterSoon} onkeydown={(e) => e.key === 'Enter' && filterNow()} />
                  <kbd aria-hidden="true">/</kbd>
                </label>
                <label class="pick">
                  <span class="sr-only">Category</span>
                  <select bind:value={ls.filter.category} onchange={filterNow}>
                    <option value="">Every category</option>
                    {#each cats as c (c.name)}<option value={c.name}>{c.name} ({c.tracks.toLocaleString('en-GB')})</option>{/each}
                  </select>
                </label>
                <label class="pick">
                  <span class="sr-only">Length</span>
                  <select bind:value={ls.filter.length} onchange={filterNow}>
                    <option value="">Any length</option>
                    <option value="short">Under 1 minute</option>
                    <option value="mid">1 to 10 minutes</option>
                    <option value="long">Over 10 minutes</option>
                  </select>
                </label>
                <label class="pick">
                  <span class="sr-only">Loudness</span>
                  <select bind:value={ls.filter.loudness} onchange={filterNow}>
                    <option value="">Any loudness</option>
                    <option value="near">Near the station’s level</option>
                    <option value="quieter">Came in quieter</option>
                    <option value="louder">Came in louder</option>
                    <option value="unmeasured">Not measured</option>
                  </select>
                </label>
                <label class="pick">
                  <span class="sr-only">Playing</span>
                  <select bind:value={ls.filter.playing} onchange={filterNow}>
                    <option value="">On and off</option>
                    <option value="on">On</option>
                    <option value="off">Switched off</option>
                  </select>
                </label>
              </div>
            {/if}
          </div>

          {#if ls.all === 0}
            <div class="empty">
              <p>
                <strong>No tracks yet.</strong> The library is the station’s music: what automation plays when no show is on air.
                {#if mayChange}Add tracks, tick their category under Play between shows, and the station plays them.{/if}
              </p>
              {#if mayChange}
                <div class="row"><button type="button" class="btn primary" onclick={add} aria-disabled={offline || undefined} title={offline ? offlineWhy : undefined}>Add tracks… <kbd>N</kbd></button></div>
              {:else}
                <p>A producer or an admin adds tracks.</p>
              {/if}
              <p class="small">Idents and stingers you fire by key are carts, on the Carts tab. A finished show for the podcast feed is published from its episode, on the Schedule tab.</p>
            </div>
          {:else if ls.tracks.length === 0}
            <p class="empty">No track matches. Change the search or the filters, or clear them.</p>
          {:else}
            <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
            <div class="table-wrap" bind:this={listEl} tabindex="0" data-library-keys role="group" aria-label="Tracks. Up and down move a row, Enter opens it, Space listens.">
              <table>
                <caption class="sr-only">Tracks: title, artist, category, length, loudness, when added and whether it plays</caption>
                <thead>
                  <tr>
                    <th scope="col"><span class="sr-only">Listen</span></th>
                    {#each SORTS as s (s.key)}
                      <th scope="col" class={s.cls} aria-sort={ls.sort === s.key ? lib.SORT_DIRECTION[s.key] : undefined}>
                        <button type="button" class="sort" tabindex="-1" title="Sort by {s.label.toLowerCase()}, {lib.SORT_WORD[s.key]}" onclick={() => sortBy(s.key)}>{s.label}{@render arrow()}</button>
                      </th>
                    {/each}
                    <th scope="col">Playing</th>
                  </tr>
                </thead>
                <tbody>
                  {#each ls.tracks as t, i (t.id)}
                    {@const sounding = soundingKey(`track:${t.id}`)}
                    <tr class:off={!t.enabled} class:sel={ls.selected === t.id} class:at={i === cursor}>
                      <td>
                        {#if !offline}
                          <button type="button" class="hear" tabindex="-1" data-sounding={sounding || undefined} aria-label={lib.listenName(t, sounding)} onclick={() => { at = i; listen(t); }}>
                            {#if sounding}<span class="pause" aria-hidden="true"><i></i><i></i></span>{:else}<svg aria-hidden="true"><use href="#g-play" /></svg>{/if}
                          </button>
                        {/if}
                      </td>
                      <th scope="row">
                        <button type="button" class="rowbtn" tabindex="-1" aria-current={ls.selected === t.id ? 'true' : undefined} onclick={() => open(t, true)}>{t.title}</button>
                        {#if t.album}<span class="small block album">{t.album}</span>{/if}
                      </th>
                      <td>{t.artist}</td>
                      <td>{t.category}{#if unplayed.has(t.category)}<span class="small block">not played between shows</span>{/if}</td>
                      <td class="n num">{lib.lengthWords(t.duration_ms)}</td>
                      <td class="n num">{lib.lufsWords(t.loudness_lufs)}<span class="small block">{lib.gainWords(t.gain_db)}</span></td>
                      <td class="col-added num">{#if t.added_ms}{lib.dateWords(t.added_ms, zone)}{#if t.added_by}<span class="small block">by {t.added_by}</span>{/if}{:else}<span class="small">before 1.5</span>{/if}</td>
                      <td>
                        {#if t.enabled}On{:else}<span title="Switched off: kept, and never picked"><span class="sr-only">Switched off</span><span aria-hidden="true"><span class="state sm hollow hollow-off"><svg aria-hidden="true"><use href="#g-muted" /></svg>OFF</span></span></span>{/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
            {#if hear.problem && hear.problemKey?.startsWith('track:') && !selected}<p class="err" role="alert">{hear.problem}</p>{/if}
            {#if ls.tracks.length < ls.matching}
              <div class="more"><button type="button" class="btn" onclick={moreTracks} disabled={ls.loadingMore}>{ls.loadingMore ? 'Reading…' : `Show more (${(ls.matching - ls.tracks.length).toLocaleString('en-GB')} left)`}</button></div>
            {/if}
          {/if}
        </section>
      </div>

      {#if selected}
        <TrackPage track={selected} {mayChange} {offline} preparing={prep} {zone} {cats} onclose={close} ondelete={(t) => (deleting = t)} onlisten={listen} />
      {:else}
        <PlayBetween {offline} preparing={prep} bind:ask={libraryAsk} />
      {/if}
    </div>

    <footer class="space" data-panel="library.space" aria-label="Space">
      <span data-panel-title><b>Library:</b> {space.library}</span>
      {#if space.bar}
        <span class="sbar" aria-hidden="true"><i class="lib" style:width="{space.bar.library}%"></i><i class="other" style:width="{space.bar.other}%"></i></span>
      {/if}
      {#if space.chip === 'SPACE LOW'}
        <span class="state sm hollow hollow-warning"><svg aria-hidden="true"><use href="#g-fault" /></svg>SPACE LOW</span>
      {:else if space.chip === 'NO ROOM'}
        <span class="state sm hollow hollow-serious"><svg aria-hidden="true"><use href="#g-playout" /></svg>NO ROOM</span>
      {/if}
      <span role="status">{#if space.free}<b>{space.free}</b>{' '}{/if}{space.rest}</span>
    </footer>

    {#if deleting}
      <DeleteTrack track={deleting} onclose={() => (deleting = null)} />
    {/if}
  {/if}
</div>
