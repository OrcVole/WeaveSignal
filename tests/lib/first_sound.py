# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# For the Python stream readers of the stack tests (1.4); see tests/lib/sound.sh for why. A mount whose
# source has just logged in answers at once but sends nothing until icecast.server holds 12 s of the
# new source, so a reader's clock starts at the first stream bytes, after a bounded wait, and a mount
# that answers and never sends fails at the bound.
import socket
import time

WAIT_S = 30.0


def first_bytes(read, wait_s=WAIT_S):
    """Call `read()` (one read of the response body) until it returns bytes, for at most wait_s
    seconds. Returns (bytes, the time they came). Raises TimeoutError if none came, EOFError if the
    stream ended first. `read` may raise socket.timeout while nothing comes; that is waited through
    for a raw socket (a file made by makefile() cannot be read again after a timeout: give the
    connection a timeout longer than wait_s instead)."""
    deadline = time.time() + wait_s
    while time.time() < deadline:
        try:
            d = read()
        except (socket.timeout, TimeoutError):
            continue
        if d is None:
            continue
        if not d:
            raise EOFError("the stream ended before it sent anything")
        return d, time.time()
    raise TimeoutError(f"the mount answered but sent no stream within {wait_s:.0f} s")
