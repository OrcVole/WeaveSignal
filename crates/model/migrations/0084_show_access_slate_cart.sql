-- SPDX-License-Identifier: AGPL-3.0-only

-- A slate of its own for each keyed show (1.5; design note `keyed-shows.md`, sections 4.1 and 9,
-- question 4): the recording the public hears while the show is on, chosen from the station's
-- carts (the show's own bank or the station's). Played on a loop for `announcement` and
-- `teaser`; `fallback` plays the fallback music and never this. NULL, or a cart without a
-- file: the station's own slate, as before 1.5. A cart that is removed leaves the show on the
-- station's slate. 0077 to 0082 and 0086 belong to other 1.5 branches.
ALTER TABLE show_access
    ADD COLUMN slate_cart uuid REFERENCES cart (id) ON DELETE SET NULL;
