-- SPDX-License-Identifier: AGPL-3.0-only

-- A pull from an SRT listener that needs a passphrase (1.4, ADR-0298). The passphrase is typed
-- in the pasted address, as partners send it, and taken out of it before the address is kept:
-- `pull_url` still never holds one. It is kept here sealed (ChaCha20-Poly1305 under a key derived
-- from the station's token key, with the key's row id and key id as associated data), as RTMP
-- stream keys are (migration 0024), and no route gives it back. A token key that changes leaves
-- it unreadable: the pull then says so, and staff pull again with the passphrase.
ALTER TABLE show_key
    ADD COLUMN pull_pass_nonce  bytea,
    ADD COLUMN pull_pass_sealed bytea;

-- Both or neither; only a pull has one, and a nonce is 12 bytes. The sealed form is the
-- passphrase (10 to 79 bytes) and a 16-byte tag.
ALTER TABLE show_key ADD CONSTRAINT show_key_pull_pass CHECK (
    (pull_pass_nonce IS NULL) = (pull_pass_sealed IS NULL)
    AND (pull_pass_sealed IS NULL
         OR (pull_url IS NOT NULL
             AND octet_length(pull_pass_nonce) = 12
             AND octet_length(pull_pass_sealed) BETWEEN 26 AND 95))
);
