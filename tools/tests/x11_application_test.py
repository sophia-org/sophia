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
        for case in range(1, 8):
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

    def test_wheel_on_the_only_application(self):
        log = self.work / "wheel.log"
        done = subprocess.run(
            [sys.executable, "-B", "-c", RUN, log, KIT, "--installed", KIT, "--wm", WM, "--layout", LAYOUT,
             "--x11", "--application", self.work / "case-1", "--allow", "desktop-input"],
            input='{"op":"scroll","at":[640,360],"delta":[0,120]}', text=True, capture_output=True, timeout=30)
        self.assertEqual(done.returncode, 0)
        result = json.loads(done.stdout)
        self.assertEqual((result["applied"], result["origin"], result["stopped"]), (1, "synthetic", True))
        self.assertEqual(re.findall(r"^wheel (.+)$", log.read_text(), re.MULTILINE),
                         ["press button=5 state=0", "release button=5 state=4096"])

    def test_launch_and_frames_have_separate_grants(self):
        def run(op):
            done = subprocess.run(
                [Path(KIT) / "disposable_agent.py", "--wm", WM, "--layout", LAYOUT, "--allow", op],
                input=json.dumps(dict(op=op)), text=True, capture_output=True, timeout=30)
            self.assertEqual(done.returncode, 0, op)
            result = json.loads(done.stdout)
            self.assertTrue(result["stopped"])
            return result

        launched = run("launch")
        self.assertTrue(launched["started"] and launched["focused"])
        self.assertNotIn("frames", launched)
        frames = run("frames")
        self.assertNotEqual(launched["key"], frames["key"])
        first, second = frames["frames"]
        self.assertLess(first["serial"], second["serial"])
        for image in (first, second):
            pixels = base64.b64decode(image["ppm_base64"], validate=True).split(b"\n255\n", 1)[1]
            self.assertEqual(len(pixels), image["width"] * image["height"] * 3)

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
                marker = bytes.fromhex("257ab3")
                self.assertEqual(pixels.count(marker), 90 * 60)
                # The probe draws only the marker at (120, 5). Both windows start white.
                start = pixels.index(marker)
                for x, y in ((210, 5), (55, 35)):
                    offset = start + 3 * ((y - 5) * result["width"] + x - 120)
                    self.assertEqual(pixels[offset:offset + 3], b"\xff" * 3, (x, y))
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

    def test_inspect_then_choose_input_on_the_same_surface(self):
        cmd = [Path(KIT) / "disposable_agent.py", "--wm", WM, "--layout", LAYOUT, "--session",
               "--x11", "--application", self.work / "case-2", "--allow", "inspect",
               "--allow", "click", "--allow", "capture"]
        with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as client:
            client.stdin.write('{"op":"inspect"}\n')
            client.stdin.flush()
            seen = json.loads(client.stdout.readline())
            self.assertEqual(seen["op"], "inspect")
            self.assertFalse(seen["stopped"])
            scene = seen["snapshot"]["snapshot"]
            window, = scene["surfaces"]
            self.assertEqual(scene["outputs"][0]["focus"], window["id"])
            # Click inside the child only after checking that the app has room for it.
            self.assertGreater(window["geometry"]["width"], 20)
            self.assertGreater(window["geometry"]["height"], 20)
            data, _ = client.communicate(json.dumps(dict(op="input", events=[CLICK], capture=True)) + "\n",
                                         timeout=30)
            self.assertEqual(client.returncode, 0)
        result = json.loads(data)
        frame = result["capture"]
        self.assertEqual(len({seen["key"], result["key"], frame["key"]}), 3)
        self.assertTrue(result["stopped"] and frame["stopped"])
        self.assertEqual(result["applied"], 2)
        pixels = base64.b64decode(frame["ppm_base64"], validate=True).split(b"\n255\n", 1)[1]
        self.assertEqual(pixels.count(bytes.fromhex("489e57")), 90 * 60)

    def test_repeat_choices_keep_the_bound_window_and_retire_each_input(self):
        client = Path(KIT) / "disposable_agent.py"
        command = [client, "--wm", WM, "--layout", LAYOUT, "--session", "--grants", "3",
                   "--x11", "--application", self.work / "case-2", "--allow", "inspect",
                   "--allow", "click", "--allow", "capture"]
        with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as process:
            def request(**payload):
                print(json.dumps(payload), file=process.stdin, flush=True)
                return json.loads(process.stdout.readline())

            first = request(op="inspect")
            action = request(op="input", events=[CLICK])
            self.assertFalse(action["stopped"])
            self.assertNotIn("capture", action)
            second = request(op="inspect")
            self.assertEqual(first["key"], second["key"])
            for view in (first, second):
                scene = view["snapshot"]["snapshot"]
                self.assertEqual(scene["outputs"][0]["focus"], scene["surfaces"][0]["id"])
            self.assertEqual(first["snapshot"]["snapshot"]["surfaces"][0]["id"],
                             second["snapshot"]["snapshot"]["surfaces"][0]["id"])
            again = request(op="input", events=[CLICK], capture=True)
            self.assertEqual(again["key"], action["key"])
            self.assertEqual(len({first["key"], again["key"], again["capture"]["key"]}), 3)
            self.assertTrue(again["capture"]["stopped"])
            self.assertFalse(again["stopped"])
            out, _ = process.communicate('{"op":"stop"}\n', timeout=25)
            self.assertEqual(process.returncode, 0)
            self.assertTrue(json.loads(out)["stopped"])

    def test_persistent_roles_survive_refusal_and_need_fresh_grants(self):
        kit = Path(KIT)
        root = self.work / "agents"
        manage = [kit / "operator_enrollment.py", "--root", root]
        trial = ["--trial", kit / "sophia-operator-trial"]
        command = [kit / "disposable_agent.py", "--wm", WM, "--layout", LAYOUT, "--session",
                   "--x11", "--application", self.work / "case-2", "--allow", "inspect",
                   "--allow", "click", "--client", "fixture", "--enrollment-root", root]

        def act(code, *, request_capture=False, allow_capture=False):
            action = dict(op="input", events=[CLICK])
            if request_capture:
                action["capture"] = True
            args = command + (["--allow", "capture"] if allow_capture else [])
            done = subprocess.run(args, input='{"op":"inspect"}\n' + json.dumps(action) + "\n",
                                  capture_output=True, text=True, timeout=30)
            self.assertEqual(done.returncode, code)
            return list(map(json.loads, done.stdout.splitlines()))

        subprocess.run([*manage, "enroll", "fixture", *trial], check=True)
        first, refused = act(1, request_capture=True)
        self.assertEqual(refused, {"error": "refused_or_unconfirmed"})
        second, action = act(0)
        self.assertEqual(second["key"], first["key"])
        self.assertTrue(action["stopped"])
        self.assertNotIn("capture", action)
        third, final = act(0, request_capture=True, allow_capture=True)
        self.assertEqual(third["key"], first["key"])
        self.assertEqual(final["key"], action["key"])
        self.assertEqual(len({first["key"], action["key"], final["capture"]["key"]}), 3)
        self.assertTrue(final["stopped"] and final["capture"]["stopped"])
        subprocess.run([*manage, "revoke", "fixture", *trial], check=True)
        self.assertEqual(act(1), [refused])

    def test_mapping_and_partially_drawing_a_late_child(self):
        client = Path(KIT) / "disposable_agent.py"
        command = [client, "--wm", WM, "--layout", LAYOUT, "--session", "--grants", "2",
                   "--x11", "--application", self.work / "case-7", "--allow", "inspect",
                   "--allow", "click", "--allow", "capture"]
        click = json.dumps(dict(op="input", events=[CLICK], capture=True))
        done = subprocess.run(command, input=('{"op":"inspect"}\n' + click + "\n") * 2,
                              capture_output=True, text=True, timeout=35, check=True)
        first, mapped, second, drawn = map(json.loads, done.stdout.splitlines())
        self.assertEqual(first["key"], second["key"])
        self.assertTrue(drawn["stopped"])
        for result, ink in ((mapped, 0), (drawn, 25)):
            pixels = base64.b64decode(result["capture"]["ppm_base64"], validate=True).split(b"\n255\n", 1)[1]
            self.assertEqual(pixels.count(bytes.fromhex("bf348e")), 40 * 20 - ink)
            self.assertEqual(pixels.count(bytes.fromhex("489e57")), ink)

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

    def test_cancelled_input_never_returns_a_picture(self):
        client = Path(KIT) / "disposable_agent.py"
        action = json.dumps(dict(op="input", events=[CLICK], capture=True)) + "\n"
        for case in (3, 4):
            cmd = [client, "--wm", WM, "--layout", LAYOUT, "--x11", "--allow", "click",
                   "--allow", "capture", "--application", self.work / f"case-{case}"]
            data = action
            if case == 4:
                cmd.extend(["--session", "--allow", "inspect"])
                data = '{"op":"inspect"}\n' + data
            result = subprocess.run(cmd, input=data, text=True, capture_output=True, timeout=30)
            self.assertEqual((result.returncode, result.stderr), (1, ""))
            replies = result.stdout.splitlines()
            if case == 4:
                self.assertEqual(json.loads(replies.pop(0))["op"], "inspect")
            self.assertEqual([json.loads(line) for line in replies], [
                {"error": "refused_or_unconfirmed", "driver_cancelled": "not_targetable"}])


if __name__ == "__main__":
    unittest.main()
