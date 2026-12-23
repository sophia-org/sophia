"""The attended guide accepts one exact sequence and never asks for a second command."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

LOGIN = Path(__file__).resolve().parents[1] / "assistant_login"
sys.dont_write_bytecode = True
sys.path.insert(0, str(LOGIN))
import guide

REVIEW = ["Requested", "WaitingForOwner", "ProofStarted", "ReviewQueued", "ReviewPresented heads=2"]
# Literal copy of what Session records, so a change to the guide cannot move both.
GOOD = ["Ready", *REVIEW, "Enrolled", *REVIEW, "Approved", "IndicatorQueued", "IndicatorPresented heads=2",
        "Granted", "CommandReceived", "GrantEnded", "Withdrawn", "End"]
GRANTED = GOOD[:GOOD.index("GrantEnded") + 1]
TAKEOVER = [*GRANTED[:-1], "Withdrawn", "GrantEnded", "End"]
CLIENT = ["ClientCommandUnconfirmed", "ClientInspectionFailed", "ClientFocusUnconfirmed", "ClientExited"]


def record(stages):
    return "".join(stage + "\n" for stage in stages).encode()


class Desktop:
    """Status writes at fixed times on a supplied clock."""
    def __init__(self, *writes):
        self.now, self.writes, self.said = 0.0, list(writes), []

    def read(self, _size):
        if self.writes and self.writes[0][0] <= self.now:
            return self.writes.pop(0)[1]
        return b""

    def sleep(self, seconds):
        self.now += seconds

    def follow(self):
        guide.follow(self.read, 2, self.said.append, clock=lambda: self.now, sleep=self.sleep)

    def stop(self):
        try:
            self.follow()
        except guide.Stopped as error:
            return str(error)
        raise AssertionError("accepted")

    def asked_for_pause(self):
        return sum("press Pause" in text for text in self.said)


def finished(data):
    chunks = [data]
    guide.follow(lambda _size: chunks.pop() if chunks else b"", 2, finished=True)


class GuideTest(unittest.TestCase):
    def rejects(self, data, reason):
        with self.assertRaises(guide.Stopped) as caught:
            finished(data)
        self.assertEqual(str(caught.exception), reason)

    def test_one_command_and_withdrawal_prompts_in_order(self):
        # Slower than the pause before the last prompt, within the limit for a review.
        desktop = Desktop(*((1.2 * n, record([stage])) for n, stage in enumerate(GOOD)))
        desktop.follow()
        keys = [next(k for k in ("F12", "F9", "Pause", "Log out") if k in text) for text in desktop.said]
        self.assertEqual(keys, ["F9", "F12", "F9", "Pause", "Log out"])
        self.assertNotIn("F9", desktop.said[-1])

    def test_finished_record_needs_the_whole_sequence(self):
        finished(record(GOOD))
        for count in range(len(GOOD)):
            self.rejects(record(GOOD[:count]), f"record ends after {GOOD[count - 1] if count else 'startup'}")
        self.rejects(record(GOOD)[:-1], "incomplete record after Withdrawn")
        self.rejects(record(GOOD) + b"x", "incomplete record after End")

    def test_active_pause_requires_withdrawal_before_the_grant_ends(self):
        for bad in (GOOD, TAKEOVER[:-1], [*TAKEOVER[:-3], "End"],
                    [*TAKEOVER[:-2], "CommandReceived", "GrantEnded", "End"]):
            with self.assertRaises(guide.Stopped):
                chunks = [record(bad)]
                guide.follow(lambda _: chunks.pop() if chunks else b"", 2, finished=True, hold_for_pause=True)
        desktop = Desktop((0, record(GRANTED[:-1])), (2, record(TAKEOVER[-3:-1])), (4, b"End\n"))
        guide.follow(desktop.read, 2, desktop.said.append, clock=lambda: desktop.now,
                     sleep=desktop.sleep, hold_for_pause=True)
        self.assertEqual(desktop.asked_for_pause(), 1)
        self.assertIn("Grant stopped", desktop.said[-1])

    def test_active_pause_deadline_starts_at_grant_and_no_late_prompt(self):
        desktop = Desktop((0, record(GRANTED[:-2])), (8, b"CommandReceived\n"),
                          (11, record(TAKEOVER[-3:])))
        with self.assertRaisesRegex(guide.Stopped, "time limit after CommandReceived"):
            guide.follow(desktop.read, 2, desktop.said.append, clock=lambda: desktop.now,
                         sleep=desktop.sleep, hold_for_pause=True)
        desktop = Desktop((0, record(GRANTED)))
        with self.assertRaisesRegex(guide.Stopped, "GrantEnded after CommandReceived"):
            guide.follow(desktop.read, 2, desktop.said.append, clock=lambda: desktop.now,
                         sleep=desktop.sleep, hold_for_pause=True)
        self.assertEqual(desktop.asked_for_pause(), 0)

    def test_missing_withdrawal_or_second_request_stops(self):
        self.rejects(record([*GRANTED, "End"]), "End after GrantEnded")
        self.rejects(record([*GRANTED, "Requested", "RequestRejected", "End"]), "Requested after GrantEnded")
        self.rejects(record([*GRANTED, "Withdrawn", "Requested"]), "Requested after Withdrawn")
        self.rejects(record([*GRANTED, "Withdrawn", "Withdrawn"]), "Withdrawn after Withdrawn")
        self.rejects(record([*GRANTED[:-1], "Withdrawn"]), "Withdrawn after CommandReceived")

    def test_every_failure_stops_at_every_stage(self):
        for failure in guide.FAILURES:
            for count in range(1, len(GOOD)):
                self.rejects(record([*GOOD[:count], failure]), f"{failure} after {GOOD[count - 1]}")

    def test_partial_coverage_stops(self):
        for name in ("ReviewPresented", "IndicatorPresented"):
            index = GOOD.index(f"{name} heads=2")
            self.rejects(record([*GOOD[:index], f"{name} heads=1"]), f"{name} heads=1 after {GOOD[index - 1]}")

    def test_unknown_text_is_never_repeated(self):
        for text in (b"private text\n", b"\xff\x1b[2J\n", b"\n", b"Withdrawn \n"):
            self.rejects(record(GRANTED) + text, "unrecognized status after GrantEnded")
        self.rejects(b"x" * (guide.SIZE + 1), "status file is too long")

    def test_client_exit_just_after_the_grant_withholds_the_pause_prompt(self):
        for failure in CLIENT:
            desktop = Desktop((0, record(GRANTED)), (0.5, record([failure, "Unavailable", "End"])))
            self.assertEqual(desktop.stop(), f"{failure} after GrantEnded")
            self.assertEqual(desktop.asked_for_pause(), 0)

    def test_pause_and_missing_prompts_have_their_own_limits(self):
        desktop = Desktop((0, record(GRANTED)))
        self.assertEqual(desktop.stop(), "time limit after GrantEnded")
        self.assertEqual(desktop.asked_for_pause(), 1)
        self.assertLess(desktop.now, 17)
        desktop = Desktop((0, record(GOOD[:3])))
        self.assertEqual(desktop.stop(), "time limit after WaitingForOwner")
        self.assertLess(desktop.now, 6)

    def test_a_stage_split_between_reads_is_joined(self):
        data = record(GOOD)
        desktop = Desktop(*((n / 100, bytes([byte])) for n, byte in enumerate(data)))
        desktop.follow()

    def test_a_delayed_read_cannot_restart_the_clock(self):
        desktop = Desktop((0, record(GOOD[:2])), (6, record(GOOD[2:])))
        desktop.sleep = lambda _: setattr(desktop, "now", 6)
        self.assertEqual(desktop.stop(), "time limit after Requested")

    def test_no_pause_prompt_while_a_failure_is_arriving(self):
        desktop = Desktop((0, record(GRANTED) + b"Client"), (2, b"Exited\n"))
        self.assertEqual(desktop.stop(), "ClientExited after GrantEnded")
        self.assertEqual(desktop.asked_for_pause(), 0)

    def test_a_spent_record_cannot_pass_as_the_current_login(self):
        self.assertIn("already ended", Desktop((0, record(GOOD))).stop())

    def test_command_reads_only_a_private_status_file(self):
        def run(path, *args):
            result = subprocess.run([sys.executable, "-IS", LOGIN / "guide.py", "--heads", "2", "--finished", path, *args],
                                    capture_output=True, text=True, timeout=10, stdin=subprocess.DEVNULL)
            return result.returncode, result.stdout + result.stderr

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory, "sophia-assistant-1.status")
            path.write_bytes(record(GOOD))
            path.chmod(0o600)
            before = path.stat()
            code, output = run(path)
            self.assertEqual((code, "stages match" in output), (0, True), output)
            self.assertEqual((path.read_bytes(), path.stat().st_mtime_ns), (record(GOOD), before.st_mtime_ns))
            self.assertEqual(run(path, "--hold-for-pause")[0], 1)
            path.write_bytes(record(TAKEOVER))
            self.assertEqual(run(path, "--hold-for-pause")[0], 0)
            self.assertEqual(run(path)[0], 1)
            path.chmod(0o640)
            self.assertEqual(run(path), (1, "STOP: the status file is not private to this account.\n"))
            path.chmod(0o600)
            link = Path(directory, "sophia-assistant-2.status")
            link.symlink_to(path)
            self.assertEqual(run(link)[0], 1)
            link.unlink()
            os.link(path, link)
            self.assertEqual(run(link)[0], 1)
            link.unlink()
            os.mkfifo(link, 0o600)
            self.assertEqual(run(link)[0], 1)
            other = Path(directory, "notes")
            other.write_bytes(record(GOOD))
            self.assertEqual(run(other)[0], 1)


if __name__ == "__main__":
    unittest.main()
