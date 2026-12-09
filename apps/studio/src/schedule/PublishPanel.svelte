<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // Podcast, in an aired episode's foot (1.5; docs/reference/design/1-5-library-publishing.md,
  // section 9): whether the episode is published as a podcast episode, the file with its length
  // and size, who published it and when, when it comes down if a caller is heard, and Publish
  // as a podcast episode…, Listen, Replace… and Unpublish…. The state is the station's
  // (`PodcastView`): the studio never works out by itself what may be published.
  //
  // An upload joins the window's one queue (lib/uploads.svelte.ts) and goes on when another
  // episode or tab is opened; its progress is drawn here, with Stop. The lines are one live
  // region: a status, or an alert when a file did not arrive, never one inside the other.
  // Panel name `calendar.episode-publish` (ADR-0070).
  import { onMount, untrack } from 'svelte';
  import { account } from '../lib/account.svelte.ts';
  import { FieldError, sandboxed } from '../lib/api.ts';
  import { hear, soundingKey, stopIf, toggle } from '../lib/hear.svelte.ts';
  import { toWhoCanListen } from '../lib/keyedNav.ts';
  import { mayManageKeys } from '../lib/keys.ts';
  import * as lib from '../lib/library.ts';
  import { speaks15 } from '../lib/library.svelte.ts';
  import { listenPodcast, podcast, type PodcastView } from '../lib/libraryApi.ts';
  import type { WeekEpisode } from '../lib/schedule.ts';
  import { studio } from '../lib/studio.svelte.ts';
  import { ahead, episodeJob, episodeKey, forgetEpisode, stop, uploads } from '../lib/uploads.svelte.ts';
  import PublishDialog from './PublishDialog.svelte';
  import Unpublish from './Unpublish.svelte';

  let { item, zone, now, given = null }: { item: WeekEpisode; zone: string; now: number; /** The state, without asking the station for it (tests). */ given?: PodcastView | null } = $props();

  const ref = $derived({ show: item.show.slug, series: item.series.number, episode: item.episode.number });
  const key = $derived(episodeKey(ref));
  const hearKey = $derived(`episode:${key}`);
  const offline = $derived(studio.link !== 'live');
  const job = $derived(episodeJob(ref));
  const going = $derived(!!job && lib.going(job.state));

  /** `older`: the station has no publishing; `none`: this account reads nothing here. */
  let ready = $state<'loading' | 'ok' | 'older' | 'none' | 'problem'>(untrack(() => (given ? 'ok' : 'loading')));
  let view = $state<PodcastView | null>(untrack(() => given));
  let problem = $state('');
  let said = $state('');
  let dialog = $state<null | 'publish' | 'replace' | 'unpublish'>(null);
  let asked = 0;

  async function read() {
    const mine = ++asked;
    const forKey = key;
    try {
      if ((await speaks15()) === false) {
        if (mine === asked) ready = 'older';
        return;
      }
      const v = await podcast(ref.show, ref.series, ref.episode);
      if (mine !== asked || forKey !== key) return;
      view = v;
      ready = 'ok';
      problem = '';
    } catch (e) {
      if (mine !== asked) return;
      if (e instanceof FieldError && (e.status === 404 || e.status === 405)) ready = 'older';
      else if (e instanceof FieldError && e.status === 403) ready = 'none';
      else if (view && offline) ready = 'ok';
      else {
        ready = 'problem';
        problem = lib.actProblem(e);
      }
    }
  }

  // Another episode, a file of this episode that ended, or the link back: the state is read again.
  let seenKey = '';
  let seenTick = untrack(() => uploads.episodeTick);
  let wasOffline = untrack(() => offline);
  $effect(() => {
    const k = key;
    const t = uploads.episodeTick;
    const off = offline;
    untrack(() => {
      const back = wasOffline && !off;
      wasOffline = off;
      if (k !== seenKey) {
        seenKey = k;
        seenTick = t;
        view = null;
        said = '';
        dialog = null;
        ready = 'loading';
        stopIf('episode:');
        void read();
      } else if (t !== seenTick || back) {
        // A file of this episode ended: what was listened to may be the file it replaced.
        if (t !== seenTick && job?.state === 'added') stopIf('episode:');
        seenTick = t;
        void read();
      }
    });
  });
  onMount(() => () => stopIf('episode:'));

  // A file that arrived says so through the state the station answered with.
  const v = $derived(job?.state === 'added' && job.view ? job.view : view);
  const may = $derived(!!v?.may_change);
  const failed = $derived(!!job && (job.state === 'refused' || job.state === 'lost' || job.state === 'stopped'));
  const published = $derived(!!v?.enclosure);
  const sounding = $derived(soundingKey(hearKey));
  const soon = $derived(!!v && lib.comesDownSoon(v, now));
  const pct = $derived(job && job.size > 0 ? Math.min(100, Math.round((job.sent / job.size) * 100)) : 0);
  const sendingLine = $derived(job ? lib.sendingLine(job.sent, job.size, lib.secondsLeft(job.sent, job.size, now - job.startedAt)) : '');
  const whyNot = $derived(offline ? `Not connected. ${lib.PUBLISH.offline}` : undefined);
  const alerting = $derived(failed || !!job?.opusProblem || ready === 'problem');

  function listen() {
    if (!v?.enclosure || offline) return;
    toggle(hearKey, () => listenPodcast(ref.show, ref.series, ref.episode), v.enclosure.duration_ms);
  }
  function open(what: 'publish' | 'replace' | 'unpublish') {
    if (offline) return;
    said = '';
    dialog = what;
  }
  function started() {
    dialog = null;
    said = '';
  }
  function unpublished(after: PodcastView) {
    dialog = null;
    stopIf('episode:');
    forgetEpisode(ref);
    view = after;
    said = lib.PUBLISH.unpublished;
  }
</script>

{#snippet chip(cls: string, glyph: string, word: string)}
  <span class="state sm {cls}"><svg class={glyph === 'g-key' ? 'gk' : undefined} aria-hidden="true"><use href="#{glyph}" /></svg>{word}</span>
{/snippet}

{#snippet listenBtn()}
  <button type="button" class="btn" data-sounding={sounding || undefined} aria-disabled={offline || undefined} title={offline ? 'Not connected. Listening waits for the link.' : undefined} onclick={listen}>
    {#if sounding}<span class="pause" aria-hidden="true"><i></i><i></i></span>Pause{:else}<svg aria-hidden="true"><use href="#g-play" /></svg>Listen{/if}
  </button>
  {#if hear.key === hearKey && (sounding || hear.atMs > 0)}<span class="time">{lib.timeWords(hear.atMs, hear.ofMs || v?.enclosure?.duration_ms || 0, true)}</span>{/if}
{/snippet}

{#if !sandboxed()}
  <section class="publish" data-panel="calendar.episode-publish" aria-labelledby="pp-h">
    <div class="ph">
      <h3 id="pp-h" data-panel-title>{lib.PUBLISH.title}</h3>
      {#if ready === 'ok' && v}
        {#if going && job}
          {@const c = lib.ROW_CHIP[job.state]}
          {@render chip(c.cls, c.glyph, c.word)}
        {:else if v.state === 'held-back'}
          {@render chip('hollow hollow-standby', 'g-key', 'HELD BACK')}
        {:else if v.state === 'taken-down'}
          {@render chip('hollow hollow-standby dashed', 'g-standby', 'TAKEN DOWN')}
        {:else if published && soon && v.comes_down_ms}
          {@render chip('hollow hollow-warning', 'g-delay', lib.comesDownChip(v.comes_down_ms, zone))}
        {:else if published}
          {@render chip('hollow hollow-good', 'g-good', 'PUBLISHED')}
        {:else}
          {@render chip('hollow hollow-standby', 'g-standby', 'NOT PUBLISHED')}
        {/if}
      {/if}
    </div>

    <div class="lines" role={alerting ? undefined : 'status'}>
      {#if ready === 'loading'}
        <p>Reading…</p>
      {:else if ready === 'older'}
        <p>{lib.olderPublish(studio.stationVersion)}</p>
      {:else if ready === 'none'}
        <p>{lib.PUBLISH.whoCan}</p>
      {:else if ready === 'problem'}
        <p class="err" role="alert">The podcast state could not be read. {problem}</p>
      {:else if v}
        {#if going && job}
          {#if job.state === 'waiting'}
            <p>{lib.aheadWords(ahead(job))} <b>{lib.PUBLISH.notYet}</b></p>
          {:else if job.state === 'sending'}
            <div class="pbar" role="progressbar" aria-label="Sending {job.name}" aria-valuemin="0" aria-valuemax="100" aria-valuenow={pct}><i style:width="{pct}%"></i></div>
            <p class="num">{sendingLine}{sendingLine ? '. ' : ''}{#if job.onOpus}The Opus copy; the episode is already published.{:else}<b>{lib.PUBLISH.notYet}</b>{/if}</p>
          {:else}
            <div class="pbar moving" role="progressbar" aria-label="The station is checking {job.name}"><i></i></div>
            <p>{lib.PUBLISH.checking} {#if !job.onOpus}<b>{lib.PUBLISH.notYet}</b>{/if}</p>
          {/if}
        {:else}
          {#if published}
            <p class="fact">{lib.fileFact(v)}</p>
          {/if}
          {#if v.state === 'held-back'}
            <p>
              <b>{lib.PUBLISH.heldLead}</b>
              {#if published && v.published_ms}The file published on {lib.dateWords(v.published_ms, zone)} stays at the station and is served to nobody.{:else}{lib.PUBLISH.heldNothing}{/if}
            </p>
            {#if !published && mayManageKeys(account.me)}
              <p>{lib.PUBLISH.heldOpen} <button type="button" class="linkish" onclick={() => toWhoCanListen(ref.show)}>Who can listen</button></p>
            {/if}
          {:else if v.state === 'taken-down'}
            <p>{lib.takenDownWords(v, zone)}</p>
          {:else if v.state === 'cannot-publish'}
            <p><b>It cannot be published:</b> {(v.refusal?.error ?? '').replace(/^It cannot be published:\s*/, '') || lib.NOT_KEPT.body}</p>
          {:else if published}
            <p>Published{v.published_ms ? ` ${lib.dateWords(v.published_ms, zone)}` : ''}{v.published_by ? ` by ${v.published_by}` : ''}.{soon ? '' : ' In the feed and on the show’s page.'}</p>
            {#if v.caller_heard}
              <p class="comes">
                <svg aria-hidden="true"><use href="#g-hold" /></svg>
                <span>
                  <b>A caller is heard.</b>
                  {#if v.comes_down_ms}The station takes it down and deletes the file on <b>{lib.dateWords(v.comes_down_ms, zone)}</b>, when the time callers agreed to ends.{:else}Callers agreed to their call being kept with no end date, so it stays.{/if}
                </span>
              </p>
            {/if}
          {:else if !failed}
            <p>{lib.PUBLISH.notPublished}</p>
          {/if}
          {#if failed && job}
            <p class="err" role="alert">
              {#if job.episode?.replace && published}The new file did not arrive: {job.reason} The earlier file is still the published one.{:else}The file did not arrive: {job.reason} Nothing of it was kept and nothing was published.{/if}
            </p>
          {:else if job?.opusProblem}
            <p class="err" role="alert">The Opus copy did not arrive: {job.opusProblem}. The episode is published without it; Replace… sends both again.</p>
          {/if}
          {#if said}<p><b>{said}</b></p>{/if}
          {#if !may && v.state !== 'cannot-publish'}<p>{lib.PUBLISH.whoCan}</p>{/if}
          {#if offline}<p><b>Not connected.</b> {lib.PUBLISH.offline}</p>{/if}
          {#if hear.problem && hear.problemKey === hearKey}<p>{hear.problem}</p>{/if}
        {/if}
      {/if}
    </div>

    {#if ready === 'ok' && v}
      {#if going && job}
        <div class="r"><button type="button" class="btn" aria-label="Stop sending {job.name}" onclick={() => stop(job.id)}>Stop</button></div>
      {:else if may}
        <div class="r">
          {#if published}
            {@render listenBtn()}
            {#if v.state !== 'held-back'}<button type="button" class="btn" aria-haspopup="dialog" aria-disabled={offline || undefined} title={whyNot} onclick={() => open('replace')}>Replace…</button>{/if}
            <button type="button" class="btn danger-hollow" aria-haspopup="dialog" aria-disabled={offline || undefined} title={whyNot} onclick={() => open('unpublish')}>Unpublish…</button>
          {:else if v.state === 'not-published' || v.state === 'taken-down'}
            <button type="button" class="btn" class:primary={v.state === 'not-published'} aria-haspopup="dialog" aria-disabled={offline || undefined} title={whyNot} onclick={() => open('publish')}>{failed ? 'Try again…' : lib.PUBLISH.publish}</button>
          {/if}
        </div>
        {#if published && sounding}<p class="caption">{lib.PUBLISH.only}</p>{/if}
      {:else if published && account.me && (account.me.kind === 'station' || account.me.role !== 'screener')}
        <div class="r">{@render listenBtn()}</div>
      {/if}
    {/if}
  </section>

  {#if dialog === 'unpublish' && v}
    <Unpublish {ref} title={item.episode.title || `Episode ${item.episode.number}`} onclose={() => (dialog = null)} ondone={unpublished} />
  {:else if dialog && v}
    <PublishDialog {item} {zone} view={v} replace={dialog === 'replace'} onclose={() => (dialog = null)} onstarted={started} />
  {/if}
{/if}
