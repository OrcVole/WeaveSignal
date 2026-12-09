-- SPDX-License-Identifier: AGPL-3.0-only

-- Publishing an aired episode as a podcast (1.5, ADR-0299 point 6): who published it and when,
-- whether a caller is heard in it (staff said so, or the station saw one on air), and when it
-- was taken down and why. The files themselves stay in `episode.files`.
ALTER TABLE episode
    ADD COLUMN podcast_by          text        CHECK (length(podcast_by) BETWEEN 1 AND 200),
    ADD COLUMN podcast_at          timestamptz,
    ADD COLUMN podcast_caller      boolean,
    ADD COLUMN podcast_down_at     timestamptz,
    ADD COLUMN podcast_down_reason text        CHECK (length(podcast_down_reason) <= 300);

-- The callers the station saw on air while an episode aired, written as they go on air. A
-- consent can be deleted with its call (No retention) before anyone publishes the episode, so
-- the count is kept here, by the consent's number only: no foreign key, so erasing a consent
-- leaves the fact that a caller was heard.
CREATE TABLE episode_caller (
    episode_id uuid        NOT NULL REFERENCES episode (id) ON DELETE CASCADE,
    consent_id bigint      NOT NULL,
    seen_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (episode_id, consent_id)
);
