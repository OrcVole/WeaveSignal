// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// A class one surface styles and another uses (1.4). From 1.3.2 to 1.3.4 the Keys tab's
// stylesheet styled the bare class `.keys` as its root: a grid, the full height, and a
// container. The cart wall's line of key hints is `.now .keys` and Settings has a list of the
// same class, so both took it. A container has no width of its own from what it holds, so the
// hints were zero wide, each wrapped under the last off the right edge of the window, and the
// Carts tab's foot stood seven lines tall with the wall squeezed above it (pads 22 px high in a
// 1,280 by 600 window). Held here: the Keys tab's root rule names its surface, the surface
// carries that name, and no rule in that stylesheet is on the bare class alone.
import { describe, expect, it } from 'vitest';

const fsModule = 'node:fs';
const { readFileSync } = (await import(/* @vite-ignore */ fsModule)) as { readFileSync(path: URL, encoding: 'utf8'): string };
const read = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');

describe('the Keys tab’s stylesheet and the cart wall’s key hints', () => {
  const css = read('./styles/keys.css').replace(/\/\*[\s\S]*?\*\//g, '');

  it('styles its root by its surface, not by the bare class', () => {
    expect(css).toMatch(/\.keys\[data-surface='keys'\]\s*\{[^}]*container-type:\s*inline-size/);
    // No rule on `.keys` alone: every other rule names something inside it.
    expect(css.match(/(^|[},])\s*\.keys\s*\{/g)).toBeNull();
    expect(read('./keys/Keys.svelte')).toMatch(/<div class="keys" data-surface="keys">/);
  });

  it('leaves the cart wall’s hints and the Settings list their own layout', () => {
    expect(read('./carts/CartWall.svelte')).toMatch(/<div class="keys">/);
    expect(read('./styles/carts.css')).toMatch(/\.now \.keys \{[^}]*display: flex/);
    // Neither names the Keys tab's surface, so its root rule cannot reach them.
    expect(read('./carts/CartWall.svelte')).not.toContain('data-surface="keys"');
    expect(read('./settings/ShowSource.svelte')).not.toContain('data-surface="keys"');
  });
});
