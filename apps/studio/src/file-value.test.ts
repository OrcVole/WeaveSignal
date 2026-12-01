// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// A studio setting back to the station file's value (1.4, ADR-0298): offered beside the time zone,
// the phone line's two settings and the chat's two switches, only while the value in force differs
// from the file's, naming what comes back; and nothing offered by a station that does not say what
// its file holds.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import { backToFile, onOff, switchBack, zoneBack } from './lib/fileValue.ts';
import { consentBacks, voiceName, type PhoneStatus } from './lib/phone.ts';
import ChatPictures from './settings/ChatPictures.svelte';
import Zone from './settings/Zone.svelte';

const ZONES = ['Europe/London', 'Europe/Dublin', 'America/New_York', 'UTC'];
const text = (html: string) => html.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');

describe('the words of the way back', () => {
  it('names the value that comes back', () => {
    expect(backToFile('Europe/London')).toBe('Use the station file’s value (Europe/London)');
    expect(backToFile(onOff(true))).toBe('Use the station file’s value (on)');
    expect(backToFile(onOff(false))).toBe('Use the station file’s value (off)');
  });
});

describe('the time zone', () => {
  it('offers the file’s zone only once one is chosen and it differs', () => {
    expect(zoneBack({ zone: 'Europe/Dublin', set: true, settings_value: 'Europe/London' })).toBe('Europe/London');
    expect(zoneBack({ zone: 'Europe/London', set: true, settings_value: 'Europe/London' })).toBeNull();
    // Not chosen yet: the station is on the file's zone already, and the panel asks instead.
    expect(zoneBack({ zone: 'Europe/London', set: false, settings_value: 'Europe/London' })).toBeNull();
    // A station older than 1.4 does not say: nothing is offered.
    expect(zoneBack({ zone: 'Europe/Dublin', set: true })).toBeNull();
    expect(zoneBack(null)).toBeNull();
  });

  it('draws the button beside a zone that differs, with the warning that every slot moves', () => {
    const body = render(Zone, { props: { initial: { zone: 'Europe/Dublin', set: true, settings_value: 'Europe/London' }, zones: ZONES } }).body;
    expect(body).toContain('data-testid="tz-back"');
    const t = text(body);
    expect(t).toContain('Use the station file’s value (Europe/London)');
    expect(t).toContain('The station’s settings file says Europe/London.');
    expect(t).toContain('Every show slot and every clock hour');
  });

  it('draws nothing back where the zone is the file’s, or the station does not say', () => {
    expect(render(Zone, { props: { initial: { zone: 'Europe/London', set: true, settings_value: 'Europe/London' }, zones: ZONES } }).body).not.toContain('tz-back');
    expect(render(Zone, { props: { initial: { zone: 'Europe/Dublin', set: true }, zones: ZONES } }).body).not.toContain('tz-back');
  });
});

describe('the phone line’s two settings', () => {
  const status = (o: Partial<PhoneStatus> = {}): PhoneStatus => ({
    open: true,
    closed: null,
    lines: 8,
    at_gate: 0,
    in_queue: 0,
    words: { kind: 'default', version: 'd1', text: 'You’re through to the studio.' },
    words_to_record: 'You’ll be live on Kettle FM.',
    recording: null,
    consent_words_help: 'Before a phone caller joins the queue, play them a few words.',
    consent_words: true,
    default_voice: 'alba',
    ...o,
  });

  it('offers each back only where it differs from the installation’s', () => {
    expect(consentBacks(status({ consent_words_file: true, default_voice_file: 'alba' }))).toEqual({ words: null, voice: null });
    expect(consentBacks(status({ consent_words: false, consent_words_file: true, default_voice_file: 'alba' }))).toEqual({ words: true, voice: null });
    expect(consentBacks(status({ default_voice: 'edinburgh', consent_words_file: true, default_voice_file: 'alba' }))).toEqual({ words: null, voice: 'alba' });
  });

  it('offers nothing where the station does not say, or the screen may not change them', () => {
    expect(consentBacks(status({ consent_words: false }))).toEqual({ words: null, voice: null });
    // The line off: the settings cannot be changed here, so nothing is offered back either.
    expect(consentBacks(status({ closed: 'off', consent_words: false, consent_words_file: true }))).toEqual({ words: null, voice: null });
    expect(consentBacks(null)).toEqual({ words: null, voice: null });
  });

  it('names a voice as the people choosing it know it', () => {
    expect(voiceName('alba')).toBe('Alba');
    expect(voiceName('edinburgh')).toBe('Edinburgh');
    expect(voiceName('own')).toBe('the station’s own only');
  });
});

describe('the chat’s two switches', () => {
  it('offers the install setting back only when the switch’s value differs from it', () => {
    expect(switchBack(true, false)).toBe(false);
    expect(switchBack(false, true)).toBe(true);
    // Set by hand to the same value: pressing it would change nothing.
    expect(switchBack(true, true)).toBeNull();
    expect(switchBack(true, null)).toBeNull();
    expect(switchBack(true, undefined)).toBeNull();
  });

  it('draws the way back beside each switch that differs, for an admin only', () => {
    const file = { settings: {}, avatar_uploads: true, attachments: false };
    const props = { initial: { on: false, chosen: true }, initialAttachments: { on: true, chosen: true }, initialFile: file };
    const body = render(ChatPictures, { props }).body;
    expect(body).toContain('data-chat="uploads-back"');
    expect(body).toContain('data-chat="attachments-back"');
    const t = text(body);
    expect(t).toContain('Use the station file’s value (on)');
    expect(t).toContain('Use the station file’s value (off)');
    const notAdmin = render(ChatPictures, { props: { ...props, admin: false } }).body;
    expect(notAdmin).not.toContain('-back"');
    // The switches as the file has them: nothing to go back to.
    const same = render(ChatPictures, { props: { initial: { on: true, chosen: true }, initialAttachments: { on: false, chosen: false }, initialFile: file } }).body;
    expect(same).not.toContain('-back"');
  });
});
