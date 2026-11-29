// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// A space the page was meant to show and Svelte drops (1.3.4): Settings › Updates read "You have
// the latest version.Checked 10:41:25" in 1.3.2 and 1.3.3, and the frame "Station key· admin".
//
// The rule (Svelte 5, `clean_nodes` in its compiler): white space between two things in the same
// run of markup is kept as one space, but white space that BEGINS or ENDS the content of a block
// (`{#if}`, `{:else}`, `{#each}`) or of an element is removed. So in
//     the latest version.{#if at} Checked {at}.{/if}
//     Remove<span class="sr-only"> VBAN in 1</span>
// the space is gone, because it is the first thing inside the block or the span. Written outside
// (`version. {#if at}Checked`) or as an expression (`{' '}`, or a template string), it stays.
//
// This test finds the forms that fit on one line, in the markup of every component the studio
// app draws (its own and the shared ones in packages/ui). It is narrow on purpose: each of the
// four patterns was run over the code before it was written here, and found only real cases.
// It does not see a block or an element whose content starts on the next line.
import { describe, expect, it } from 'vitest';

// The app has no Node types, so the module is named in a way the type checker does not follow
// (as reset.test.ts does).
interface Entry {
  name: string;
  isDirectory(): boolean;
}
const fsModule = 'node:fs';
const { readdirSync, readFileSync } = (await import(/* @vite-ignore */ fsModule)) as {
  readdirSync(path: URL, options: { withFileTypes: true }): Entry[];
  readFileSync(path: URL, encoding: 'utf8'): string;
};

const ROOTS: Record<string, URL> = {
  'apps/studio/src/': new URL('./', import.meta.url),
  'packages/ui/': new URL('../../../packages/ui/', import.meta.url),
};

/** Every component under a folder, as its path from that folder. */
function components(root: URL, dir = ''): string[] {
  return readdirSync(new URL(dir, root), { withFileTypes: true }).flatMap((e) => {
    if (e.isDirectory()) return e.name === 'node_modules' ? [] : components(root, `${dir}${e.name}/`);
    return e.name.endsWith('.svelte') ? [`${dir}${e.name}`] : [];
  });
}

/** A component's markup: its script and its styles blanked, line for line, so a line number
 *  here is the file's. (A script may build HTML in a string, where every space is kept.) */
function markup(text: string): string {
  const blank = (m: string) => m.replace(/[^\n]/g, '');
  return text.replace(/<script\b[^>]*>[\s\S]*?<\/script>/g, blank).replace(/<style\b[^>]*>[\s\S]*?<\/style>/g, blank);
}

/** Elements that sit in a line of text, where a space at their edge is a space between words. */
const INLINE = '(?:b|strong|em|span|i|a|small|code|kbd|u|mark|abbr)';

/** Each form of the trap, with what it looks like. */
const TRAPS: { name: string; find: RegExp }[] = [
  // words.{#if x} More
  { name: 'a space that begins a block, straight after other content', find: /[^\s]\{#(?:if|each|key)[^}]*\}[ \t]+[^\s]/ },
  // {#if x}More {/if}words
  { name: 'a space that ends a block, with content straight after it', find: /[^\s][ \t]+\{\/(?:if|each|key)\}(?!\s|<\/|$)/ },
  // words<span class="x"> more</span>   (an element whose attributes hold no expression)
  { name: 'a space that begins an element, straight after other content', find: new RegExp(`[^\\s]<${INLINE}\\b[^>{]*>[ \\t]+[^\\s<]`) },
  // <span>more </span>words
  { name: 'a space that ends an element, with content straight after it', find: new RegExp(`[^\\s][ \\t]+</${INLINE}>(?!\\s|</|$)`) },
];

function trapsIn(text: string): string[] {
  return markup(text)
    .split('\n')
    .flatMap((line, i) => TRAPS.filter((t) => t.find.test(line)).map((t) => `${i + 1}: ${t.name}: ${line.trim().slice(0, 160)}`));
}

describe('a space Svelte drops', () => {
  it('is found in each of its four forms, and not once it is written to stay', () => {
    // As they were in 1.3.3: Settings › Updates, the ended sign-in, the presenter kit, the frame.
    expect(trapsIn('<p>You have the latest version.{#if at} Checked {at}.{/if}</p>')).toHaveLength(1);
    expect(trapsIn('<p>{#if staff}{account.ended} {/if}Sign in again to carry on.</p>')).toHaveLength(1);
    expect(trapsIn('<button>Remove<span class="sr-only"> VBAN in {i + 1}</span></button>')).toHaveLength(1);
    expect(trapsIn('<span class="sr-only">Signed in as </span><b>{who.name}</b>')).toHaveLength(1);
    // Written to stay: the space outside the block, or as an expression.
    expect(trapsIn('<p>You have the latest version. {#if at}Checked {at}.{/if}</p>')).toEqual([]);
    expect(trapsIn("<p>You have the latest version.{#if at}{' '}Checked {at}.{/if}</p>")).toEqual([]);
    expect(trapsIn("<p>{#if staff}{account.ended}{' '}{/if}Sign in again to carry on.</p>")).toEqual([]);
    expect(trapsIn("<button>Remove<span class=\"sr-only\">{' '}VBAN in {i + 1}</span></button>")).toEqual([]);
    expect(trapsIn('<button>Remove<span class="sr-only">{` VBAN in ${i + 1}`}</span></button>')).toEqual([]);
    expect(trapsIn("<span class=\"sr-only\">Signed in as{' '}</span><b>{who.name}</b>")).toEqual([]);
    // Not a trap: a space at the end of a block or an element whose line ends there (the line
    // break after it is kept as a space), and HTML built in a script, where nothing is dropped.
    expect(trapsIn('<p><span class="sr-only">Part 1 of 3. </span>\n  Dates</p>')).toEqual([]);
    expect(trapsIn('<script>\n  const t = on ? \'<span class="w"> · today</span>\' : \'\';\n</script>\n<p>{@html t}</p>')).toEqual([]);
  });

  it('is in no component the studio app draws', () => {
    const found = Object.entries(ROOTS).flatMap(([name, root]) =>
      components(root).flatMap((file) => trapsIn(readFileSync(new URL(file, root), 'utf8')).map((hit) => `${name}${file}:${hit}`)),
    );
    // Each of these reads as two words run together, on the screen or to a screen reader. Put
    // the space outside the block or the element, or write it as {' '}.
    expect(found).toEqual([]);
  });

  it('reads the components it is about', () => {
    expect(components(ROOTS['apps/studio/src/'])).toContain('settings/Updates.svelte');
    expect(components(ROOTS['packages/ui/']).length).toBeGreaterThan(0);
  });
});
