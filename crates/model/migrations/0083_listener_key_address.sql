-- SPDX-License-Identifier: AGPL-3.0-only

-- A personal stream address for a listener key (1.5; design note `keyed-shows.md`, section 4):
-- `/members/<address>.opus` (and `.mp3`) for a radio app, a smart speaker or a relay, which cannot
-- enter a key or renew a token. The address is a random 128-bit secret of its own, not the key's
-- text and not a signed token: revoking, pausing or ending the key stops it, and staff can make a
-- new one (the old one stops at once) without changing the key. 0077 to 0082 and 0086 belong to
-- other 1.5 branches.
--
-- As with the key's text, nothing here holds the address in the clear: `address_hash` is a keyed
-- hash to find the key by, and `address_sealed` the address sealed (ChaCha20-Poly1305) so staff
-- can copy it again. A key has at most one address; NULL is none.
ALTER TABLE listener_key
    ADD COLUMN address_hash   bytea CHECK (address_hash IS NULL OR length(address_hash) = 32),
    ADD COLUMN address_nonce  bytea,
    ADD COLUMN address_sealed bytea,
    ADD COLUMN address_at     timestamptz,
    ADD CONSTRAINT listener_key_address_whole CHECK (
        (address_hash IS NULL) = (address_sealed IS NULL)
        AND (address_hash IS NULL) = (address_nonce IS NULL)
        AND (address_hash IS NULL) = (address_at IS NULL));

CREATE UNIQUE INDEX listener_key_by_address ON listener_key (station_id, address_hash)
    WHERE address_hash IS NOT NULL;
