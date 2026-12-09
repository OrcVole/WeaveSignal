-- SPDX-License-Identifier: AGPL-3.0-only

-- Play between shows (1.5, ADR-0299): the clock the Library tab writes from the ticked
-- categories and makes the default. Kept apart from `default_clock`, so the station knows the
-- default is its own and never overwrites one made another way without being asked.
ALTER TABLE playout_settings
    ADD COLUMN between_shows_clock uuid REFERENCES clock (id) ON DELETE SET NULL;
