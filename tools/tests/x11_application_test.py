"""Separate synthetic pointer and screenshot grants for a confined X11 application.

Set SOPHIA_OPERATOR_KIT to an installed disposable kit and SOPHIA_OPERATOR_WM
to its window manager. SOPHIA_OPERATOR_LAYOUT names a layout in its catalog.
Each case runs in its own disposable Session.
"""
from concurrent.futures import ThreadPoolExecutor
import base64
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest

PROBE = Path(__file__).resolve().parents[1] / "probes" / "x11_application.c"
KIT, WM, LAYOUT = (os.environ.get(f"SOPHIA_OPERATOR_{name}") for name in ("KIT", "WM", "LAYOUT"))
CLICK = {"click": [20, 20]}
DRAG = {"drag": [[20, 20], [5, 6]]}

# The launcher keeps the Session log private. Give it a named file instead.
RUN = """
import sys, tempfile
log = sys.argv.pop(1)
sys.path.insert(0, sys.argv.pop(1))
tempfile.TemporaryFile = lambda *a, **k: open(log, "w+b")
import disposable_agent
disposable_agent.main()
"""


@unittest.skipUnless(KIT and WM and LAYOUT, "needs SOPHIA_OPERATOR_KIT, _WM and _LAYOUT")
class X11Application(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        work = tempfile.TemporaryDirectory()
        cls.addClassCleanup(work.cleanup)
        cls.work = Path(work.name)
        for case in range(1, 7):
            subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", f"-DCASE={case}", PROBE,
                            "-lX11", "-o", cls.work / f"case-{case}"], check=True)
        cases = [(1, CLICK), (1, DRAG), (2, CLICK), (2, DRAG), (3, CLICK), (4, CLICK), (5, CLICK), (5, DRAG)]
        with ThreadPoolExecutor(3) as pool:
            cls.results = dict(zip([(case, *event) for case, event in cases],
                                   pool.map(lambda c: cls.run_case(*c), cases)))

    @classmethod
    def run_case(cls, case, event):
        kind = next(iter(event))
        program = cls.work / f"case-{case}"
        log = cls.work / f"case-{case}-{kind}.log"
        done = subprocess.run(
            [sys.executable, "-B", "-c", RUN, log, KIT, "--installed", KIT, "--wm", WM, "--layout", LAYOUT,
             "--x11", "--application", program, "--allow", kind],
            input=json.dumps(dict(op="input", events=[event])), text=True, capture_output=True, timeout=60)
        seen = re.findall(r"x11_application (.*)", log.read_text(errors="replace"))
        return done.returncode, [line.strip() for line in seen]

    def test_capture_of_static_application(self):
        client = Path(KIT) / "disposable_agent.py"
        for program in (self.work / "case-2", Path(KIT) / "sophia-operator-focus"):
            done = subprocess.run(
                [client, "--wm", WM, "--layout", LAYOUT, "--x11", "--application", program, "--allow", "capture"],
                input=b'{"op":"capture"}', capture_output=True, timeout=30)
            result = json.loads(done.stdout)
            if program.parent == self.work:
                self.assertEqual(done.returncode, 0)
                self.assertTrue(result["stopped"])
                pixels = base64.b64decode(result["ppm_base64"], validate=True).split(b"\n255\n", 1)[1]
                self.assertEqual(pixels.count(bytes.fromhex("257ab3")), 90 * 60)
            else:
                self.assertEqual(done.returncode, 1)
                self.assertEqual(result, {"error": "refused_or_unconfirmed"})

    def test_separately_approved_capture_after_click(self):
        for case, colour in ((1, "257ab3"), (2, "489e57"), (6, None)):
            program = self.work / f"case-{case}"
            done = subprocess.run(
                [Path(KIT) / "disposable_agent.py", "--wm", WM, "--layout", LAYOUT, "--x11",
                 "--application", program, "--allow", "click", "--allow", "capture"],
                input=json.dumps(dict(op="input", events=[CLICK], capture=True)), text=True,
                capture_output=True, timeout=30)
            result = json.loads(done.stdout)
            if colour is None:
                self.assertEqual(done.returncode, 1)
                self.assertEqual(result, {"error": "refused_or_unconfirmed"})
                continue
            self.assertEqual(done.returncode, 0)
            capture = result["capture"]
            self.assertTrue(result["stopped"] and capture["stopped"])
            self.assertNotEqual(result["key"], capture["key"])
            self.assertFalse(result["editor_verified"])
            self.assertEqual(result["applied"], 2)
            pixels = base64.b64decode(capture["ppm_base64"], validate=True).split(b"\n255\n", 1)[1]
            self.assertEqual(pixels.count(bytes.fromhex(colour)), 90 * 60)

    def test_top_level_still_receives(self):
        self.assertEqual(self.results[1, "click"], (0, ["press window=top x=20 y=20", "release window=top x=20 y=20"]))
        self.assertEqual(self.results[1, "drag"], (0, [
            "press window=top x=20 y=20", "motion window=top x=5 y=6", "release window=top x=5 y=6"]))

    def test_child_receives_in_its_own_coordinates(self):
        self.assertEqual(self.results[2, "click"], (0, ["press window=child x=7 y=5", "release window=child x=7 y=5"]))
        self.assertEqual(self.results[2, "drag"], (0, [
            "press window=child x=7 y=5", "motion window=child x=-8 y=-9", "release window=child x=-8 y=-9"]))

    def test_a_drag_survives_rearranged_windows(self):
        # The child moves by (4, 5) on press. That races only the next event.
        for kind, first in (("click", (7, 5)), ("drag", (-8, -9))):
            code, seen = self.results[5, kind]
            self.assertEqual((code, seen[0]), (0, "press window=child x=7 y=5"))
            self.assertEqual(len(seen), 2 if kind == "click" else 3)
            moved = (first[0] - 4, first[1] - 5)
            for line in seen[1:]:
                self.assertIn(line.split(" ", 1)[1], [f"window=child x={x} y={y}" for x, y in (first, moved)])

    def test_unselected_release_and_passive_grab_are_refused(self):
        code, seen = self.results[3, "click"]
        self.assertNotEqual(code, 0)
        self.assertEqual(seen, ["press window=child x=7 y=5"])
        code, seen = self.results[4, "click"]
        self.assertNotEqual(code, 0)
        self.assertEqual(seen, [])


if __name__ == "__main__":
    unittest.main()
