-- SPDX-License-Identifier: AGPL-3.0-only

-- The DJ's playlists (1.4, ADR-0304; design note `1-4-dj-playlist.md`, section 7): a named,
-- ordered list of the wall's carts, the station's (shared by every show) or one show's own, and
-- for each owner which of its lists is on the desk and the row that plays next. 0074 and 0075
-- belong to another 1.4 branch.

-- A list. `show_id` is NULL for the station's, as a station bank's is (migration 0034); a show's
-- lists go with it. `version` moves on every change a person makes, so a window that saves a
-- list it read before someone else changed it is refused rather than undoing the change.
CREATE TABLE playlist (
    id           uuid        PRIMARY KEY,
    station_id   uuid        NOT NULL REFERENCES station (id) ON DELETE CASCADE,
    show_id      uuid        REFERENCES show (id) ON DELETE CASCADE,
    name         text        NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    play_through boolean     NOT NULL DEFAULT false,
    version      bigint      NOT NULL DEFAULT 1 CHECK (version >= 1),
    -- Who made the last change, as their name, for the refusal of a stale save.
    changed_by   text        NOT NULL DEFAULT '' CHECK (length(changed_by) <= 200),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now()
);

-- A name is used once by each owner, whatever its capitals.
CREATE UNIQUE INDEX playlist_station_name ON playlist (station_id, lower(name)) WHERE show_id IS NULL;
CREATE UNIQUE INDEX playlist_show_name ON playlist (show_id, lower(name)) WHERE show_id IS NOT NULL;

-- A row: a cart of the wall, at a place in its list (0 first, at most 200 rows). The cart may go
-- from the wall: the row then stays, its cart NULL, and `label` (the cart's name as it was) says
-- what it was: REMOVED (ADR-0304, answer 6). A cart whose sound is replaced is a new cart (a new
-- id); `put_cart` moves its rows to it in the same transaction. Places are unique within a list,
-- checked at the end of the transaction so that a reorder can move rows past each other.
CREATE TABLE playlist_item (
    id          uuid    PRIMARY KEY,
    playlist_id uuid    NOT NULL REFERENCES playlist (id) ON DELETE CASCADE,
    position    integer NOT NULL CHECK (position BETWEEN 0 AND 199),
    cart_id     uuid    REFERENCES cart (id) ON DELETE SET NULL,
    label       text    NOT NULL CHECK (length(label) BETWEEN 1 AND 120),
    CONSTRAINT playlist_item_place UNIQUE (playlist_id, position) DEFERRABLE INITIALLY DEFERRED
);
CREATE INDEX playlist_item_cart ON playlist_item (cart_id) WHERE cart_id IS NOT NULL;

-- Which of an owner's lists is on the desk, and the mark: the row Next plays. One row for the
-- station and one for each show at most. `next_item` NULL means the mark has passed the last
-- row (ENDED), or the list has no rows; removing the row the mark is on moves it to the row
-- after, in the code, before the row goes (the foreign key's SET NULL is only the backstop).
CREATE TABLE playlist_run (
    station_id  uuid        NOT NULL REFERENCES station (id) ON DELETE CASCADE,
    show_id     uuid        REFERENCES show (id) ON DELETE CASCADE,
    playlist_id uuid        NOT NULL REFERENCES playlist (id) ON DELETE CASCADE,
    next_item   uuid        REFERENCES playlist_item (id) ON DELETE SET NULL,
    updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX playlist_run_station ON playlist_run (station_id) WHERE show_id IS NULL;
CREATE UNIQUE INDEX playlist_run_show ON playlist_run (show_id) WHERE show_id IS NOT NULL;
