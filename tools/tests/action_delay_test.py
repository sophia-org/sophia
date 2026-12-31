"""The delay join must reproduce a made-up log with a known answer and must
report, never skip, a click whose picture has no usable completion."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

JOIN = Path(__file__).resolve().parents[1] / "probes/action_delay/join.py"


def click(number, surfaces=("bar",), delay=30_000, completion="kernel"):
    """One click, one commit for each surface, frames 10 ms apart."""
    start = number * 1_000_000
    lines = [
        f"action_delay event=release number={number} monotonic_usec={start}",
        "sophia_shell_action_receipt schema=1 status=issued connection_epoch=1 "
        f"content_grant_epoch=1 event_id={number} output=1 candidate_generation=1 "
        f"monotonic_usec={start + 1000} disposition=0",
        f"hover_trial schema=1 event=action event_id={number} kind=1 monotonic_usec={start + 2000}",
    ]
    for index, surface in enumerate(surfaces):
        frame = number * 10 + index
        shown = start + delay - 10_000 * (len(surfaces) - 1 - index)
        lines.append(
            f"hover_trial schema=1 event=commit connection_epoch=1 candidate_generation={frame} "
            f"stream={number} surface={surface} shows={number} monotonic_usec={start + 5000 + index}")
        lines.append(
            "\x1b[2m2026\x1b[0m sophia_shell_native_binding schema=1 connection_epoch=1 "
            f"content_grant_epoch=1 output=1 candidate_generation={frame} native_owner=1 "
            f"native_frame={frame} head=1 target_generation=2 heads=1 mode_refresh_millihz=60000")
        if completion:
            kernel = completion == "kernel"
            lines.append(
                f"sophia_shell_native_completion schema=1 output=1 native_owner=1 "
                f"native_frame={frame} heads=1 monotonic_usec={shown} "
                f"timestamp_source={'kernel' if kernel else 'observation_fallback'} "
                f"missing_kernel_timestamp={int(not kernel)} drm_timestamp_monotonic=1")
    return lines


class ActionDelay(unittest.TestCase):
    def run_join(self, lines, surfaces="bar"):
        with tempfile.TemporaryDirectory() as folder:
            log = Path(folder) / "run"
            log.write_text("\n".join(lines) + "\n")
            done = subprocess.run(
                [sys.executable, "-B", JOIN, log, "--surfaces", surfaces, "--discard", "0"],
                capture_output=True, text=True)
        self.assertEqual(done.stderr, "")
        return done.returncode, done.stdout

    def test_known_delays(self):
        lines = [line for n in range(1, 101) for line in click(n, delay=20_000 + n * 1000)]
        code, out = self.run_join(lines)
        self.assertEqual(code, 0, out)
        self.assertIn("clicks=100 joined=100 faults=0", out)
        self.assertRegex(out, r"click to picture +mean +70\.50  p50 +70\.00  p95 115\.00")
        self.assertIn("p95 6.90", out)
        self.assertIn("p95 is above 3 refreshes", out)

    def test_both_surfaces_count_from_the_later_picture(self):
        code, out = self.run_join(click(1, ("bar", "popout")), "bar,popout")
        self.assertEqual(code, 0, out)
        self.assertRegex(out, r"click to picture +mean +30\.00")
        self.assertRegex(self.run_join(click(1, ("bar", "popout")))[1],
                         r"click to picture +mean +20\.00")

    def test_faults_are_listed_and_void_the_run(self):
        lines = click(1) + click(2, completion=None) + click(3, completion="fallback")
        # A later good frame must not stand in for either of them.
        code, out = self.run_join(lines + click(4))
        self.assertEqual(code, 1)
        self.assertIn("clicks=4 joined=2 faults=2", out)
        self.assertIn("click 2: native frame 20 has no completion", out)
        self.assertIn("click 3: native frame 30 has no kernel timestamp", out)
        self.assertIn("VOID: more than one percent", out)

    def test_an_overtaken_commit_uses_the_next_frame_that_shows_the_click(self):
        lines = [line for line in click(1) if "native_" not in line] + click(2)
        code, out = self.run_join(lines)
        self.assertEqual(code, 0, out)
        self.assertRegex(out, r"max 1030\.00 ms")

    def test_a_click_without_an_action_and_a_noisy_quiet_minute_are_reported(self):
        lines = click(1) + click(2)[:1] + [
            "action_delay event=quiet_start monotonic_usec=1004000",
            "action_delay event=quiet_end monotonic_usec=1900000"]
        code, out = self.run_join(lines)
        self.assertEqual(code, 1)
        self.assertIn("click 2: 0 actions issued", out)
        self.assertIn("commits while nothing was clicked: 1", out)


if __name__ == "__main__":
    unittest.main()
