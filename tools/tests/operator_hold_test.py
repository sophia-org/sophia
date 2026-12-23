"""A held input must end once, by the caller's cause, and never return."""
import io
import json
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
from disposable_hold import APPLIED, CAUSES, RENEWS, Hold, expected, passed

# Feeds the witness's own step check. No display and no driver.
HARNESS = r"""
#define main witness_main
#include "probes/operator_window.c"
#undef main
int main(void) {
    int32_t r[6];
    while (fread(r, sizeof r, 1, stdin) == 1) {
        XEvent e = {.type = r[1]};
        char text[2] = {(char)r[3]};
        if (r[1] == KeyPress || r[1] == KeyRelease) {
            e.xkey.keycode = (unsigned)r[2];
        } else {
            e.xbutton.button = (unsigned)r[2];
            e.xbutton.state = r[1] == ButtonRelease ? Button1Mask : 0;
            e.xbutton.x = r[4], e.xbutton.y = r[5];
            e.xbutton.x_root = r[4] + 7, e.xbutton.y_root = r[5] + 9;
        }
        if (!hold_step(r[0], &e, text))
            return 3;
    }
    return 0;
}
"""
KEY_PRESS, KEY_RELEASE, BUTTON_PRESS, BUTTON_RELEASE, MOTION = 2, 3, 4, 5, 6
A_DOWN, A_UP = (0, KEY_PRESS, 38, 97, 0, 0), (1, KEY_RELEASE, 38, 97, 0, 0)
S_DOWN, S_UP = (4, KEY_PRESS, 39, 115, 0, 0), (5, KEY_RELEASE, 39, 115, 0, 0)
DOWN, UP = (2, BUTTON_PRESS, 1, 0, 12, 34), (3, BUTTON_RELEASE, 1, 0, 12, 34)


class Verdict(unittest.TestCase):
    def test_every_hold_and_cause_has_one_exact_record(self):
        for held in APPLIED:
            for cause in CAUSES:
                parts = expected(held, cause)
                lines = [line for part in parts for line in part]
                self.assertTrue(passed("\n".join(lines), held, cause))
                # Separate processes share the log. Only each one's own order counts.
                self.assertTrue(passed("\n".join(line for part in parts[::-1] for line in part), held, cause))
                for i, line in enumerate(lines):
                    self.assertFalse(passed("\n".join(lines[:i] + lines[i + 1:]), held, cause), line)
                    self.assertFalse(passed("\n".join(lines[:i] + [line] + lines[i:]), held, cause), line)
                for other in CAUSES:
                    self.assertEqual(passed("\n".join(lines), held, other), other == cause)

    def test_replay_failure_and_reordering_are_refused(self):
        host, agent, app = expected("key", "pause")
        good = host + agent + app
        for bad in (good + ["operator_hold_witness status=fail reason=input_before_quiet"],
                    good + ["operator_trial status=failed reason=x"],
                    good + ["operator_hold_witness released"],
                    host + agent + [app[1], app[0], *app[2:]],
                    host + agent + [*app[:2], app[3], app[2], app[4]],
                    [line.replace("applied=1", "applied=2") for line in good],
                    [line.replace("result=none", "result=applied") for line in good]):
            self.assertFalse(passed("\n".join(bad), "key", "pause"))
        self.assertFalse(passed("", "key", None))

    def test_a_command_moves_focus_only_under_the_second_grant(self):
        for cause in CAUSES:
            hold = Hold("command", "focus-next")
            hold.cause = cause
            log = "\n".join(line for part in expected("command", cause) for line in part)
            good = ["A", "B", "A"] if cause in RENEWS else ["A", "B"]
            self.assertEqual(hold.verified(log, good)["released"], 0)
            for focus in (["A", "B"], ["A", "B", "A"], ["A", "B", "A", "B"]):
                if focus != good:
                    with self.assertRaises(ValueError):
                        hold.verified(log, focus)

    def test_only_a_command_hold_names_a_command(self):
        for options in (("command",), ("key", "focus-next"), ("pointer",)):
            with self.assertRaises(ValueError):
                Hold(*options)

    def test_result_needs_the_expected_focus(self):
        hold = Hold("drag")
        hold.cause = "revoke"
        log = "\n".join(line for part in expected("drag", "revoke") for line in part)
        self.assertFalse(hold.verified(log, ["A", "B"])["regranted"])
        for focus in (["A"], ["A", "B", "A"]):
            with self.assertRaises(ValueError):
                hold.verified(log, focus)


class Choice(unittest.TestCase):
    def choose(self, line, witness=b"x\noperator_hold_witness pressed\n", ready=b"\1"):
        hold = Hold("key")
        hold.output = io.StringIO()
        caller, peer = socket.socketpair()
        with caller, peer, tempfile.TemporaryFile() as log, \
                patch("sys.stdin", io.TextIOWrapper(io.BytesIO(line))):
            log.write(witness)
            log.flush()
            hold.log = log
            try:
                hold.interact(caller, io.BytesIO(ready))
                self.assertEqual(log.tell(), len(witness))
            finally:
                caller.close()
                sent = peer.recv(8)
        return hold, sent

    def test_the_caller_picks_one_known_cause_after_the_hold(self):
        for cause, code in CAUSES.items():
            hold, sent = self.choose(json.dumps({"op": cause}).encode() + b"\n")
            self.assertEqual((sent, hold.renewing), (code, cause in RENEWS))
            self.assertEqual(json.loads(hold.output.getvalue()),
                             dict(op="held", held="key", applied=1, desktop="disposable", stopped=False))
            hold.grant = 2
            hold.interact(None, None)
            self.assertFalse(hold.renewing)

    def test_end_of_input_and_other_requests_fail_closed(self):
        for line in (b"", b'{"op":"stop"}\n', b'{"op":"unlock"}\n', b'{"op":["pause"]}\n', b'["pause"]\n',
                     b'{"op":"pause","x":1}\n', b'{"op":"pause","op":"lock"}\n'):
            with self.assertRaises(ValueError):
                self.choose(line)

    def test_a_hold_needs_both_session_and_the_application(self):
        for options in (dict(ready=b"\0"), dict(ready=b""), dict(witness=b""),
                        dict(witness=b"operator_hold_witness pressed-not\n")):
            with self.assertRaises(ValueError):
                self.choose(b'{"op":"pause"}\n', **options)


class Witness(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.work = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.work.cleanup)
        cls.program = Path(cls.work.name) / "harness"
        subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-I", TOOLS, "-x", "c", "-",
                        "-lX11", "-lcrypto", "-o", cls.program], input=HARNESS.encode(), check=True)

    def accepts(self, *events):
        data = b"".join(struct.pack("=6i", *event) for event in events)
        return subprocess.run([self.program], input=data).returncode == 0

    def test_only_the_fixed_records_and_cleanup_match(self):
        self.assertTrue(self.accepts(A_DOWN, A_UP, S_DOWN, S_UP))
        self.assertTrue(self.accepts(A_DOWN, A_UP, DOWN, UP, S_DOWN, S_UP))

    def test_replayed_or_moved_input_does_not_match(self):
        for bad in ((4, *A_DOWN[1:]), (5, *A_UP[1:]), (1, *A_DOWN[1:]), (4, *S_UP[1:])):
            self.assertFalse(self.accepts(bad))
        for bad in ((3, MOTION, 0, 0, -1, 0), (3, BUTTON_RELEASE, 1, 0, -1, 0), (3, *DOWN[1:])):
            self.assertFalse(self.accepts(DOWN, bad))


if __name__ == "__main__":
    unittest.main()
