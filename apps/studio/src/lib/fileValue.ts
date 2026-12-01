// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
// A studio setting back to the station file's value (1.4, ADR-0298): the time zone, the phone
// line's two settings and the chat's two switches. The button stands beside a setting only while
// its value differs from the file's, and it names the value that comes back, because the person
// pressing it cannot see the settings file. A station older than 1.4 does not say what its file
// holds, and then nothing is offered. Pure rules; the panels draw them.

/** The button's words, naming what comes back. */
export function backToFile(shown: string): string {
  return `Use the station file’s value (${shown})`;
}

/** The time zone to offer back: the file's, when the station says it, the zone has been chosen,
 *  and the two differ. While nobody has chosen a zone the station is on the file's already. */
export function zoneBack(z: { zone: string; set: boolean; settings_value?: string } | null | undefined): string | null {
  if (!z || !z.set || !z.settings_value) return null;
  return z.settings_value !== z.zone ? z.settings_value : null;
}

/** A switch's value to offer back: the file's, when the station says it and the switch's value
 *  in force differs. A switch set by hand to the same value as the file's offers nothing: the
 *  value would not change. */
export function switchBack(on: boolean, file: boolean | null | undefined): boolean | null {
  if (typeof file !== 'boolean') return null;
  return on !== file ? file : null;
}

/** On or off, as the button names it. */
export const onOff = (on: boolean): string => (on ? 'on' : 'off');
