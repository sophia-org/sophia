"""The X11 editor reaches the state the launcher predicts, and no other."""
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest

TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
from disposable_agent import KEYS, Request

# Feeds the witness's own handlers the X events for each record. No display.
HARNESS = r"""
#define main witness_main
#include "probes/operator_window.c"
#undef main
int main(int argc, char **argv) {
    unsigned char r[16];
    unsigned state = 0;
    while (argc == 3 && fread(r, 1, 16, stdin) == 16) {
        int32_t x, y;
        char text[2] = {0};
        XEvent e = {0};
        memcpy(&x, r + 8, 4);
        memcpy(&y, r + 12, 4);
        if (r[2] == 1) {
            e.type = r[3] ? KeyPress : KeyRelease;
            e.xkey.keycode = r[4] + 8u;
            e.xkey.state = state | (unsigned)x;
            text[0] = r[4] < 64 ? argv[2][r[4]] : 0;
        } else if (r[2] == 2) {
            e.type = r[3] ? ButtonPress : ButtonRelease;
            e.xbutton.button = r[4] - 15u; /* 272 is Button1 */
            e.xbutton.state = state;
            e.xbutton.x = x, e.xbutton.y = y;
            e.xbutton.x_root = x + 7, e.xbutton.y_root = y + 9;
            state = r[3] ? Button1Mask : 0;
        } else {
            e.type = MotionNotify;
            e.xmotion.state = state;
            e.xmotion.x = x, e.xmotion.y = y;
            e.xmotion.x_root = x + 7, e.xmotion.y_root = y + 9;
        }
        if (!request_step(&e, text))
            return 3;
        edit(&e, text);
    }
    return failed ? 4 : requested_state(argv[1]) ? 0 : 5;
}
"""


class RequestedInput(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.work = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.work.cleanup)
        cls.program = Path(cls.work.name) / "harness"
        subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-I", TOOLS, "-x", "c", "-",
                        "-lX11", "-lcrypto", "-o", cls.program], input=HARNESS.encode(), check=True)
        table = ["?"] * 64
        for letter, code in KEYS.items():
            table[code] = letter
        cls.table = "".join(table)

    def apply(self, records, expected):
        return subprocess.run([self.program, expected, self.table], input=bytes(records)).returncode

    def request(self, *events):
        return Request(dict(op="input", events=list(events)), {"type", "click", "drag"}, set())

    def test_predicted_state_matches_the_editor(self):
        for events in ([dict(type="a")], [dict(type="qp 1024z")], [dict(click=[0, 0])],
                       [dict(drag=[[12, 34], [-4096, 4096]])],
                       [dict(type="x 7"), dict(click=[5, 6]), dict(drag=[[0, 1], [-2, 4]]), dict(type="b")]):
            request = self.request(*events)
            self.assertEqual(self.apply(request.intent, request.expected), 0, events)

    def test_missing_changed_or_malformed_input_fails(self):
        request = self.request(dict(type="ab"), dict(drag=[[1, 2], [3, 4]]))
        records = bytes(request.intent)
        self.assertEqual(self.apply(records[:-16], request.expected), 5)  # still held
        self.assertEqual(self.apply(records, "0" * 64), 5)
        moved = bytearray(records)
        moved[-8] ^= 1  # another release position
        self.assertEqual(self.apply(moved, request.expected), 5)
        self.assertEqual(self.apply(records[16:], request.expected), 3)  # release without a press
        self.assertEqual(self.apply(records[:16] * 2, request.expected), 3)  # two presses
        nine = self.request(dict(type="a" * 8)).intent + self.request(dict(type="a")).intent
        self.assertEqual(self.apply(nine, request.expected), 4)  # editor full

    def test_malformed_events_are_refused(self):
        down, up = (1, 1, 30, 0, 0), (1, 0, 30, 0, 0)
        press, move, release = (2, 1, 272, 5, 6), (3, 0, 0, 7, 8), (2, 0, 272, 7, 8)
        for events in ([move], [release], [up], [press, press], [press, down], [down, press], [down, move],
                       [(2, 1, 273, 5, 6)], [press, (2, 0, 273, 5, 6)], [down, (1, 0, 31, 0, 0)],
                       [(1, 1, 30, 1, 0)], [(1, 1, 60, 0, 0), up], [(1, 1, 200, 0, 0)]):
            records = b"".join(struct.pack("<HBBIii", 16, *event) for event in events)
            self.assertIn(self.apply(records, "0" * 64), (3, 5), events)


if __name__ == "__main__":
    unittest.main()
