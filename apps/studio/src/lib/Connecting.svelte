<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- SPDX-FileCopyrightText: 2026 The WeaveSignal contributors -->
<script lang="ts">
  // In place of the Desk, the Screener and the Carts until the station has sent its first view
  // (1.3.4; lib/firstView.ts has the rule and the words). Until 1.3.3 those surfaces were drawn
  // from defaults for the one to two seconds a start takes, and the defaults read as faults:
  // FAULT, "No desk", PLAYOUT DOWN. Here nothing of the station is drawn at all: one calm panel
  // says the app is connecting, and the same panel says so at once, with the reason, when the
  // station refuses or cannot be reached, or when it has sent nothing for the whole wait.
  //
  // The state word is on STANDBY's lamp, dashed (the shape NOT CONNECTED borrows, design system
  // section 3): no state's colour, because no state is known. What is wrong is said in words
  // with the frame's own link glyph beside them, never with FAULT's triangle, whose sentence
  // is about the desk and what listeners hear, which this window does not know.
  // The frame stays as it is, so the station's name (the way to another station), Settings and
  // the sign-in are all still within reach. Panel name `studio.connecting` (ADR-0070).
  import StateChip from '../../../../packages/ui/StateChip.svelte';
  import { account } from './account.svelte.ts';
  import { LEAVING, arriving, arrivingWords } from './firstView.ts';
  import { hereRow, stations } from './stations.svelte.ts';
  import { stationName } from './stations.ts';
  import { studio } from './studio.svelte.ts';

  const row = $derived(hereRow());
  /** The station as the frame calls it; a browser window keeps no list and has no name yet. */
  const name = $derived(row ? stationName(row) : 'the station');
  const standing = $derived(arriving({ view: studio.view, live: studio.link === 'live', failed: studio.linkFailed, askedAt: studio.askedAt, now: studio.now }));
  const words = $derived(standing.kind === 'known' ? null : arrivingWords(standing, name, !!account.ended));
  /** The window is leaving this station: its stores are empty because it emptied them, and the
   *  page loads again in a moment. Not a wait for the station, and not a fault. */
  const leaving = $derived(stations.busy);
</script>

{#if leaving}
  <main class="connecting" data-panel="studio.connecting" data-standing="leaving" aria-labelledby="cn-h">
    <div class="card" role="status">
      <h1 id="cn-h" data-panel-title>{LEAVING.title(name)}</h1>
      <p class="rest">{LEAVING.rest}</p>
    </div>
  </main>
{:else if words}
  <main class="connecting" data-panel="studio.connecting" data-standing={standing.kind} aria-labelledby="cn-h">
    <!-- One live region: a screen reader hears the heading and what is wrong when either
         changes, and nothing while the wait simply goes on. -->
    <div class="card" role="status">
      <StateChip chip={words.chip} />
      <h1 id="cn-h" data-panel-title>{words.title}</h1>
      {#if words.problem}
        <p class="problem">
          <svg class="g-warning" aria-hidden="true"><use href="#g-degraded" /></svg>
          <span>{words.problem}</span>
        </p>
      {/if}
      <p class="rest">{words.rest}</p>
      {#if row}
        <p class="where">Station address <span class="mono">{row.url}</span></p>
      {/if}
    </div>
  </main>
{/if}

<style>
  .connecting {
    display: grid;
    place-items: center;
    min-height: 0;
    padding: var(--s-5);
    overflow: auto;
    background: var(--plane);
  }
  .card {
    display: grid;
    justify-items: center;
    gap: var(--s-3);
    max-width: 34rem;
    padding: var(--s-5);
    text-align: center;
    color: var(--ink-2);
    background: var(--surface);
    border: 1px dashed var(--axis);
    border-radius: var(--r-3);
  }
  h1 {
    font-size: var(--fs-20);
    color: var(--ink);
  }
  p {
    font-size: var(--fs-14);
    line-height: var(--lh-body);
  }
  .problem {
    display: flex;
    align-items: flex-start;
    gap: var(--s-2);
    text-align: left;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .problem svg {
    width: 16px;
    height: 16px;
    flex: none;
    margin-top: 0.2em;
  }
  .where {
    font-size: var(--fs-13);
    color: var(--muted);
    overflow-wrap: anywhere;
  }
</style>
