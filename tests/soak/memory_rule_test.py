# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# The soak run's memory verdicts on made-up samples (`just soak-rule-check`): the listener
# process's own mark in the 4-hour run (ADR-0306 O1: its own memory with swap grows by 92 MiB or
# less) and the one growth rule (20 % and 20 MiB) everywhere else. No container, no station.
import importlib.util
import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout

HERE = os.path.dirname(os.path.abspath(__file__))
MIB = 1048576
HOURS4 = 4 * 3600


def load():
    """soak.py as a module, in its `--memory-report` form, which needs none of a run's settings."""
    argv, sys.argv = sys.argv, ["soak.py", "--memory-report", HERE]
    try:
        spec = importlib.util.spec_from_file_location("soak_under_test", os.path.join(HERE, "soak.py"))
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
    finally:
        sys.argv = argv
    return mod


soak = load()


def run(duration, growth, swapped=0, drop=(), until=None):
    """Samples a minute apart: each container's own memory goes from 227 MiB (listeners) or
    100 MiB by `growth[name]` MiB; `swapped` MiB of the listeners' end value is out on swap."""
    rows, cg_rows = [], []
    for e in range(0, int(until or duration) + 1, 60):
        f = max(0, e - 180) / (duration - 180)
        cg, mem = {}, {}
        for name, base in (("listeners", 227), ("playout", 100)):
            total = base + growth.get(name, 0) * f
            out = swapped * f if name == "listeners" else 0
            anon = (total - out) * MIB
            cg[name] = {"current": anon, "anon": anon, "shmem": 0, "file": 0, "active_file": 0, "kernel": 0,
                        "pswpin": 0, "pswpout": int(out * MIB / 4096)}
            for k in drop:
                cg[name].pop(k, None)
            mem[name] = round(total - out, 1)
        rows.append({"e": e, "mem": mem})
        cg_rows.append({"e": e, "t": "2026-11-30T00:00:00Z", "cg": cg, "err": {}})
    return rows, cg_rows


def verdicts(duration, *args, **kwargs):
    """`soak.py --memory-report` on such a run: {first words of each verdict line: PASS or FAIL}."""
    rows, cg_rows = run(duration, *args, **kwargs)
    with tempfile.TemporaryDirectory() as out:
        for name, data in (("samples.jsonl", rows), ("memstat.jsonl", cg_rows)):
            with open(os.path.join(out, name), "w") as f:
                f.writelines(json.dumps(r) + "\n" for r in data)
        with open(os.path.join(out, "memory-meta.json"), "w") as f:
            json.dump({"duration_s": duration}, f)
        with redirect_stdout(io.StringIO()) as said:
            soak.memory_report(out)
    got = {}
    for line in said.getvalue().splitlines():
        if line.startswith(("- **PASS**", "- **FAIL**")):
            what = "mark" if "listener process's own memory with swap" in line else "rule"
            got[what] = line[4:8]
    return got


class TheListenersMark(unittest.TestCase):
    def test_growth_within_the_mark_passes_though_it_is_over_twenty_percent(self):
        # 1.3.4's 4-hour run: 227 to 306 MiB.
        self.assertEqual(verdicts(HOURS4, {"listeners": 79}), {"rule": "PASS", "mark": "PASS"})

    def test_over_the_mark_fails(self):
        self.assertEqual(verdicts(HOURS4, {"listeners": 95}), {"rule": "PASS", "mark": "FAIL"})

    def test_the_mark_counts_what_was_swapped_out(self):
        self.assertEqual(verdicts(HOURS4, {"listeners": 95}, swapped=60), {"rule": "PASS", "mark": "FAIL"})

    def test_a_run_that_stopped_short_fails(self):
        self.assertEqual(verdicts(HOURS4, {"listeners": 10}, until=3 * 3600)["mark"], "FAIL")

    def test_readings_without_the_swap_counters_fail(self):
        self.assertEqual(verdicts(HOURS4, {"listeners": 10}, drop=("pswpout",))["mark"], "FAIL")

    def test_every_other_container_keeps_the_one_rule(self):
        self.assertEqual(verdicts(HOURS4, {"listeners": 10, "playout": 40}), {"rule": "FAIL", "mark": "PASS"})

    def test_a_run_of_another_length_has_no_mark_and_judges_the_listeners_by_the_rule(self):
        self.assertEqual(verdicts(1200, {"listeners": 79}), {"rule": "FAIL"})
        self.assertEqual(verdicts(12 * 3600, {"listeners": 79}), {"rule": "FAIL"})


if __name__ == "__main__":
    unittest.main()
