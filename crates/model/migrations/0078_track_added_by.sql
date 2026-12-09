-- SPDX-License-Identifier: AGPL-3.0-only

-- Who added a library track (1.5, the Library tab's list and a track's page): a member of
-- staff's name, `station key`, or an API token's name. Tracks added before 1.5 have none.
ALTER TABLE track
    ADD COLUMN added_by text CHECK (length(added_by) BETWEEN 1 AND 200);
