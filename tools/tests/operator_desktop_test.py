"""The disposable launcher acknowledges only its exact preauthorized display."""
import contextlib
import io
import json
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from check_operator_desktop import (DESKTOP_WARNING, FRAME_ACCESS, LAUNCH_LINES, LAUNCH_NOTICE,
                                    NATIVE_WINDOW, TRIAL_KEY, TRIAL_WINDOW, desktop_lines, desktop_passed,
                                    frames_drained, launch_passed, review, window_passed)


class OwnerDisplay(unittest.TestCase):
    def test_incomplete_installation_never_falls_back_to_building(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        with tempfile.TemporaryDirectory() as root:
            result = subprocess.run(
                [sys.executable, launcher, "--installed", root, "--wm", sys.executable,
                 "--layout", "test", "focus"], cwd=root, env={"PATH": root},
                capture_output=True, text=True, timeout=5,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stderr.strip(),
                             f"missing executable: {Path(root).resolve()}/sophia-operator-trial")

    def test_window_peer_refuses_every_other_scope(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        base = [sys.executable, "-B", launcher, "--installed", "/", "--wm", sys.executable,
                "--layout", "test"]
        peer = ["--window-peer", sys.executable]
        for extra in (peer + ["focus"], peer + ["--ssh-relay", sys.executable],
                      peer + ["--workload", sys.executable], peer + ["--disconnect"],
                      peer + ["--command-peer", sys.executable],
                      peer + ["--observe-peer", sys.executable], [],
                      peer + ["--stop-during", "button"], peer + ["--stop-during"],
                      ["--stop-during", "key", "focus"], ["--stop-during", "drag"]):
            with self.subTest(extra=extra):
                result = subprocess.run(base + extra, capture_output=True, text=True, timeout=5)
                self.assertEqual(result.returncode, 2, result.stderr)

    def test_frame_peer_refuses_every_other_scope(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        empty = self.enterContext(tempfile.TemporaryDirectory())
        base = [sys.executable, "-B", launcher, "--installed", empty, "--wm", sys.executable,
                "--layout", "test"]
        for peer, other in (("--frame-peer", "--desktop-peer"), ("--desktop-peer", "--frame-peer")):
            for extra in (["focus"], ["--ssh-relay", sys.executable], ["--workload", sys.executable],
                          ["--disconnect"], ["--command-peer", sys.executable],
                          ["--observe-peer", sys.executable], ["--window-peer", sys.executable],
                          ["--native-peer", sys.executable], ["--stop-during", "key"],
                          ["--stop-during", "drag", "focus"],
                          ["--stop-during", "drag", "--native-peer", sys.executable],
                          [other, sys.executable]):
                with self.subTest(peer=peer, extra=extra):
                    result = subprocess.run(base + [peer, sys.executable] + extra,
                                            capture_output=True, text=True, timeout=5)
                    self.assertEqual(result.returncode, 2, result.stderr)
            # Only the desktop peer may be stopped, and only during its drag. An accepted
            # command line gets as far as the installation check in the empty root.
            for extra in (["--stop-during", "drag"], ["--stop-during", "drag", "--restart"]):
                with self.subTest(peer=peer, extra=extra):
                    result = subprocess.run(base + [peer, sys.executable] + extra,
                                            capture_output=True, text=True, timeout=5)
                    if peer == "--desktop-peer":
                        self.assertEqual((result.returncode, result.stderr.strip()),
                                         (1, f"missing executable: {Path(empty).resolve()}/sophia-operator-trial"))
                    else:
                        self.assertEqual(result.returncode, 2, result.stderr)

    def test_desktop_input_needs_each_exact_line_once_per_round(self):
        log = lambda lines, rounds=1: ("\n".join(["operator_window A"] + lines) + "\n") * rounds
        layout = "sophia_live_wm schema=1 status=layout_committed transaction=7 surfaces={} outcome=Committed"
        checkpoint = "operator_trial checkpoint=committed"
        self.assertEqual(desktop_lines("drag"), [
            "operator_trial desktop_peer=exited",
            "operator_trial desktop_input=pass applied=4 origin=synthetic grant=1 interrupted=drag",
            "operator_desktop_witness status=pass target=B interrupted=drag"])
        self.assertEqual(desktop_lines()[1:], [
            "operator_trial desktop_input=pass applied=6 origin=synthetic grant=1",
            "operator_desktop_witness status=pass target=B"])
        for stop, other in ((None, "drag"), ("drag", None)):
            good, wrong = desktop_lines(stop), desktop_lines(other)
            session = log([layout.format(0), layout.format(2), *good, layout.format(0), checkpoint])
            with self.subTest(stop=stop):
                self.assertTrue(desktop_passed(log(good), 1, stop))
                self.assertTrue(desktop_passed(log(good, 2), 2, stop))
                self.assertFalse(desktop_passed(log(good, 2), 1, stop))
                self.assertFalse(desktop_passed(log(good), 2, stop))
                self.assertFalse(desktop_passed(log(good), 1, other))
                self.assertTrue(frames_drained(session * 2, 2, True, stop))
                self.assertFalse(frames_drained(session * 2, 2, True, other))
                self.assertFalse(frames_drained(session * 2, 1, True, stop))
                # The windows must be gone before the checkpoint, in every round.
                self.assertFalse(frames_drained(
                    log([layout.format(0), layout.format(2), *good, checkpoint]), 1, True, stop))
                # Two verdicts in one round do not cover a round with none.
                self.assertFalse(frames_drained(session.replace(good[1], "", 1) + session, 2, True, stop))
            for i, line in enumerate(good):
                with self.subTest(stop=stop, line=line):
                    for lines in (good[:i] + good[i + 1:], good + [line],
                                  good[:i] + [" " + line] + good[i + 1:],
                                  good[:i] + [line + " extra=1"] + good[i + 1:],
                                  good[:i] + [wrong[i]] + good[i + 1:] if i else good + [line + "x"]):
                        self.assertFalse(desktop_passed(log(lines), 1, stop))
            for extra in ("operator_desktop_witness status=fail", "operator_desktop_witness status=fail reason=x",
                          "operator_trial desktop_input=fail", "operator_trial desktop_peer=failed",
                          "operator_trial desktop_input=pass applied=5 origin=synthetic grant=1 interrupted=drag",
                          "operator_trial desktop_input=pass applied=4 origin=synthetic grant=1 interrupted=key",
                          "operator_trial desktop_input=pass applied=6 origin=physical grant=1", wrong[1], wrong[2]):
                with self.subTest(stop=stop, extra=extra):
                    self.assertFalse(desktop_passed(log(good + [extra]), 1, stop))

    def test_each_window_mode_needs_its_own_witness_and_host_lines(self):
        witness = {None: "operator_window_driver status=pass",
                   "key": "operator_window_driver status=pass revoked=key",
                   "drag": "operator_window_driver status=pass revoked=drag"}
        host = {None: "operator_trial window_input=pass applied=5",
                "key": "operator_trial window_input=pass applied=1 revoked=key",
                "drag": "operator_trial window_input=pass applied=3 revoked=drag"}
        def log(w, h, rounds=1):
            line = host[h] + " origin=synthetic grant=1 target=0000000000000001"
            return "\n".join(["operator_window A", witness[w], "noise", line] * rounds) + "\n"
        for mode in witness:
            for w in witness:
                for h in host:
                    with self.subTest(mode=mode, witness=w, host=h):
                        self.assertEqual(window_passed(log(w, h), 1, mode), mode == w == h)
            self.assertTrue(window_passed(log(mode, mode, 2), 2, mode))
            self.assertFalse(window_passed(log(mode, mode, 2), 1, mode))
            self.assertFalse(window_passed(log(mode, mode), 2, mode))
            good = log(mode, mode)
            for extra in ("operator_window_driver status=fail reason=extra_event\n",
                          witness[None] + "\n", host["key"] + "\n",
                          "operator_trial window_input=fail\n"):
                with self.subTest(mode=mode, extra=extra):
                    self.assertFalse(window_passed(good + extra, 1, mode))
            self.assertFalse(window_passed(good.replace(witness[mode], " " + witness[mode]), 1, mode))
        for changed in ("grant=1", "origin=synthetic", "target=0000000000000001", "applied=5"):
            self.assertFalse(window_passed(log(None, None).replace(changed, changed + "0"), 1, None))
        for forged in ("applied=2 revoked=key", "applied=1 revoked=keys", "applied=3 revoked=key",
                       "applied=1 revoked=drag", "applied=1"):
            with self.subTest(forged=forged):
                text = log("key", "key").replace("applied=1 revoked=key", forged)
                self.assertFalse(window_passed(text, 1, "key"))
        self.assertFalse(window_passed(log("drag", "drag").replace("applied=3", "applied=5"), 1, "drag"))

    def exchange(self, changes=None, restart=False, relay=False, disconnect=False,
                 window=False, native=False, at=None, frames=False, desktop=False, launch=False):
        target = NATIVE_WINDOW if native else TRIAL_WINDOW
        actions = [] if window or frames or launch else ["focus"]
        bad = None if not changes else (1 if restart else 2) if at is None else at
        owner, peer = socket.socketpair()
        with owner, peer, contextlib.redirect_stdout(io.StringIO()) as display:
            expires = int(time.time()) + 60
            previous = None
            if restart:
                previous = (dict(expires=expires, catalog=1, inspection=None if window or frames or launch else 2,
                                 session=7),
                            {bytes([n]) * 16 for n in (3, 4, 5)})
            for i, stage in enumerate(("enroll", "admit", "active")):
                if restart and not i:
                    continue
                frame = dict(stage=stage, lease=10000 if i else 0, receipt=[i] * 16,
                             key=TRIAL_KEY, commands=["focus"], expires=expires,
                             catalog=1, inspection=2, epoch=0, credential=1,
                             principal={"agent": 42}, source={"principal": 42, "namespace": 3, "audience": 42},
                             desktop="Disposable", profile="Isolated", consent="AskEveryTime",
                             session=8, attempt=3 if restart else (2 if i else 1))
                if relay:
                    host = bytes.fromhex("cdbbff9d4ee265d3b47c1d036a5308ef474febfc850fcb1cb57bef5b8f8ea246")
                    frame["source"] = {"ssh_host_sha256": list(host)}
                if window:
                    frame.update(commands=[], inspection=None,
                                 source={"principal": 42, "namespace": target["driver_namespace"], "audience": 42},
                                 window_input=dict(target) if i else "ask-every-time")
                if frames:
                    frame.update(commands=[], inspection=None, profile="Operator",
                                 source={"principal": 42, "namespace": 4, "audience": 42},
                                 desktop_access=dict(FRAME_ACCESS, input=desktop))
                if launch:
                    frame.update(commands=[], inspection=None, profile="Operator",
                                 source={"principal": 42, "namespace": 5, "audience": 42},
                                 launch_application="launchproof")
                if i == bad:
                    frame.update(changes)
                peer.sendall(json.dumps(frame).encode() + b"\n")
            peer.sendall(b"active\nstopped\n")
            if changes:
                with self.assertRaises(ValueError):
                    review(owner, actions, previous, relay=relay, window=window, native=native,
                           frames=frames, desktop=desktop, launch=launch)
                self.assertNotIn("CONTROL ACTIVE", display.getvalue())
            else:
                review(owner, actions, previous, relay=relay, disconnect=disconnect, window=window, native=native,
                       frames=frames, desktop=desktop, launch=launch)
                output = display.getvalue()
                self.assertEqual(launch, output.count(LAUNCH_NOTICE) == (1 if restart else 2))
                self.assertEqual(launch, "no input, frames, clipboard or commands" in output)
                self.assertEqual(desktop, output.count(DESKTOP_WARNING) == (1 if restart else 2))
                self.assertEqual(desktop, "account's authority" in output)
                self.assertEqual(frames and not desktop, "the peer can read and save ordinary desktop frames"
                                 " | no input or command grant" in output)
                self.assertEqual(window, "keys, buttons and drag to this window only" in output)
                scopes = (4, 3) if native else (2, 4)
                self.assertEqual(window, "Window 0000000000000001 | application session 1"
                                 f" | namespace {scopes[0]} | seat 1\nDriver 2 | namespace {scopes[1]}\n" in output)
                self.assertLess(output.index("CONTROL ARMED"), output.index("CONTROL ACTIVE"))
                self.assertLess(output.index("CONTROL ACTIVE"), output.index("CONTROL STOPPED"))
            owner.shutdown(socket.SHUT_WR)
            with peer.makefile("rb") as replies:
                expected = b"".join(reply + bytes([i]) * 16 for i, reply in enumerate((b"E", b"A", b"V"))
                                    if (i or not restart) and (bad is None or i < bad))
                self.assertEqual(replies.read(), expected)

    def test_window_input_scope_is_exact_at_every_stage(self):
        for restart in (False, True):
            self.exchange(restart=restart, window=True)
        forged = [dict(TRIAL_WINDOW, **change) for change in (
            dict(target="0000000000000002"), dict(namespace=3), dict(namespace=4),
            dict(driver=1), dict(driver_namespace=3), dict(seat=2), dict(application_session=2),
            dict(application_session=True), dict(seat=1.0), dict(capture=True), dict(clipboard=True))]
        forged.append({k: v for k, v in TRIAL_WINDOW.items() if k != "driver"})
        forged += ["ask-every-time", None, True, [TRIAL_WINDOW]]
        for value in forged:
            for restart, at in ((False, 1), (False, 2), (True, 1), (True, 2)):
                with self.subTest(window_input=value, restart=restart, at=at):
                    self.exchange(dict(window_input=value), restart, window=True, at=at)
        for change in (dict(window_input=dict(TRIAL_WINDOW)), dict(window_input=None),
                       dict(inspection=2), dict(inspection=0), dict(commands=["focus"]),
                       dict(source={"principal": 42, "namespace": 3, "audience": 42})):
            with self.subTest(change=change):
                self.exchange(change, window=True, at=0)
        for change in (dict(inspection=2), dict(inspection=0), dict(inspection=False),
                       dict(commands=["focus"]), dict(catalog=2),
                       dict(source={"principal": 42, "namespace": 3, "audience": 42}),
                       dict(source={"principal": 42, "namespace": 2, "audience": 42}),
                       dict(source={"ssh_host_sha256": [3] * 32})):
            with self.subTest(change=change):
                self.exchange(change, window=True)

    def test_native_window_requires_its_own_driver_and_application(self):
        with self.assertRaises(ValueError):
            review(None, [], native=True)
        for restart in (False, True):
            self.exchange(restart=restart, window=True, native=True)
            for at in (1, 2):
                for change in (dict(window_input=TRIAL_WINDOW),
                               dict(window_input=dict(NATIVE_WINDOW, namespace=2)),
                               dict(source={"principal": 42, "namespace": 4, "audience": 42})):
                    self.exchange(change, restart, window=True, native=True, at=at)
                self.exchange(dict(window_input=NATIVE_WINDOW), restart, window=True, at=at)
        for right in ("read", "activate"):
            for at in (0, 1, 2):
                self.exchange(dict(window_semantics="ask-every-time" if not at else NATIVE_WINDOW,
                                   toggle=right), window=True, native=True, at=at)

    def test_frame_access_scope_is_exact_at_every_stage(self):
        for restart in (False, True):
            self.exchange(restart=restart, frames=True)
        access = [dict(input=True, frames=True), dict(input=True, frames=False),
                  dict(input=False, frames=False), dict(input=0, frames=1), dict(frames=True),
                  dict(FRAME_ACCESS, capture=True), None, True, "ask-every-time", [FRAME_ACCESS]]
        changes = [dict(desktop_access=value) for value in access] + [
            dict(profile="Isolated"), dict(desktop="Personal"), dict(inspection=2),
            dict(commands=["focus"]), dict(consent="AlwaysAllowWhileUnlocked"),
            dict(source={"principal": 42, "namespace": 3, "audience": 42}),
            dict(source={"ssh_host_sha256": [3] * 32}), dict(window_input="ask-every-time"),
            dict(window_input=dict(TRIAL_WINDOW)), dict(window_semantics=dict(TRIAL_WINDOW)),
            dict(toggle="read"), dict(capture=True)]
        for change in changes:
            for restart, at in ((False, 0), (False, 1), (False, 2), (True, 1), (True, 2)):
                with self.subTest(change=change, restart=restart, at=at):
                    self.exchange(change, restart, frames=True, at=at)
        # No other trial accepts the field, and this one accepts nothing else.
        for at in (0, 1, 2):
            for value in (FRAME_ACCESS, dict(input=True, frames=True)):
                with self.subTest(desktop_access=value, at=at):
                    self.exchange(dict(desktop_access=value), at=at)
                    self.exchange(dict(desktop_access=value), window=True, at=at)
        for wrong in (dict(window=True), dict(relay=True), dict(disconnect=True)):
            with self.assertRaisesRegex(ValueError, "frame access takes no"):
                review(None, [], frames=True, **wrong)
        with self.assertRaisesRegex(ValueError, "frame access takes no"):
            review(None, ["focus"], frames=True)

    def test_desktop_access_scope_is_exact_at_every_stage(self):
        for restart in (False, True):
            self.exchange(restart=restart, frames=True, desktop=True)
        both = dict(input=True, frames=True)
        access = [FRAME_ACCESS, dict(input=True, frames=False), dict(input=False, frames=False),
                  dict(input=1, frames=1), dict(input=True), dict(frames=True),
                  dict(both, clipboard=True), dict(both, commands=True), None, True,
                  "ask-every-time", [both]]
        changes = [dict(desktop_access=value) for value in access] + [
            dict(profile="Isolated"), dict(desktop="Personal"), dict(inspection=2),
            dict(commands=["focus"]), dict(consent="AlwaysAllowWhileUnlocked"),
            dict(source={"principal": 42, "namespace": 3, "audience": 42}),
            dict(source={"ssh_host_sha256": [3] * 32}), dict(window_input="ask-every-time"),
            dict(window_input=dict(TRIAL_WINDOW)), dict(window_semantics=dict(TRIAL_WINDOW)),
            dict(toggle="activate"), dict(clipboard=True), dict(capture=True),
            dict(receipt=[9] * 15), dict(receipt=[3] * 16), dict(lease=20000)]
        for change in changes:
            for restart, at in ((False, 0), (False, 1), (False, 2), (True, 1), (True, 2)):
                if change == dict(receipt=[3] * 16) and not restart:
                    continue  # Fresh in a first run. Only a restart has seen it.
                with self.subTest(change=change, restart=restart, at=at):
                    self.exchange(change, restart, frames=True, desktop=True, at=at)
        for wrong in (dict(), dict(window=True), dict(frames=True, window=True),
                      dict(frames=True, relay=True), dict(frames=True, disconnect=True)):
            with self.subTest(wrong=wrong), self.assertRaises(ValueError):
                review(None, [], desktop=True, **wrong)
        with self.assertRaises(ValueError):
            review(None, ["focus"], frames=True, desktop=True)

    def test_launch_peer_refuses_every_other_scope(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        empty = self.enterContext(tempfile.TemporaryDirectory())
        base = [sys.executable, "-B", launcher, "--installed", empty, "--wm", sys.executable,
                "--layout", "test", "--launch-peer", sys.executable]
        for extra in (["focus"], ["--ssh-relay", sys.executable], ["--workload", sys.executable],
                      ["--disconnect"], ["--command-peer", sys.executable],
                      ["--observe-peer", sys.executable], ["--window-peer", sys.executable],
                      ["--frame-peer", sys.executable], ["--desktop-peer", sys.executable],
                      ["--native-peer", sys.executable], ["--stop-during", "key"],
                      ["--stop-during", "drag"], ["--launch-peer", sys.executable, "focus"]):
            with self.subTest(extra=extra):
                result = subprocess.run(base + extra, capture_output=True, text=True, timeout=5)
                self.assertEqual(result.returncode, 2, result.stderr)
        for extra in ([], ["--restart"]):
            with self.subTest(extra=extra):
                result = subprocess.run(base + extra, capture_output=True, text=True, timeout=5)
                self.assertEqual((result.returncode, result.stderr.strip()),
                                 (1, f"missing executable: {Path(empty).resolve()}/sophia-operator-trial"))

    def test_launch_needs_each_exact_line_once_per_round(self):
        layout = "sophia_live_wm schema=1 status=layout_committed transaction=7 surfaces={} outcome=Committed"
        focus = ["operator_window A", "operator_window B", "operator_window C"]
        def session(lines, surfaces=(0, 1, 2, 3, 0)):
            return "\n".join([layout.format(n) for n in surfaces[:-1]] + focus + lines
                             + [layout.format(surfaces[-1]), "operator_trial checkpoint=committed"]) + "\n"
        good = session(LAUNCH_LINES)
        self.assertEqual(LAUNCH_LINES, [
            "operator_trial launch_peer=exited",
            "operator_trial launch=started grant=1 application=launchproof",
            "operator_launch_witness status=pass target=C"])
        self.assertTrue(launch_passed(good, 1))
        self.assertTrue(launch_passed(good * 2, 2))
        self.assertFalse(launch_passed(good * 2, 1))
        self.assertFalse(launch_passed(good, 2))
        self.assertTrue(frames_drained(good * 2, 2, False, launch=True))
        self.assertFalse(frames_drained(good * 2, 1, False, launch=True))
        # The launched window must appear, and every window must be gone, in every round.
        self.assertFalse(frames_drained(session(LAUNCH_LINES, (0, 1, 2, 0)), 1, False, launch=True))
        self.assertFalse(frames_drained(session(LAUNCH_LINES, (0, 1, 2, 3, 3)), 1, False, launch=True))
        # Two verdicts in one round do not cover a round with none.
        self.assertFalse(frames_drained(session(LAUNCH_LINES + LAUNCH_LINES[1:2]) + session(
            LAUNCH_LINES[:1] + LAUNCH_LINES[2:]), 2, False, launch=True))
        for i, line in enumerate(LAUNCH_LINES):
            with self.subTest(line=line):
                for lines in (LAUNCH_LINES[:i] + LAUNCH_LINES[i + 1:], LAUNCH_LINES + [line],
                              LAUNCH_LINES[:i] + [" " + line] + LAUNCH_LINES[i + 1:],
                              LAUNCH_LINES[:i] + [line + " extra=1"] + LAUNCH_LINES[i + 1:],
                              LAUNCH_LINES + [line + "x"]):
                    self.assertFalse(launch_passed(session(lines), 1))
        for extra in ("operator_launch_witness status=fail reason=arguments",
                      "operator_trial launch=started grant=2 application=launchproof",
                      "operator_trial launch=started grant=1 application=terminal",
                      "operator_trial launch=refused", "operator_trial launch_peer=failed",
                      "operator_desktop_witness status=pass target=B",
                      "operator_trial desktop_input=pass applied=6 origin=synthetic grant=1",
                      "operator_trial desktop_peer=exited", "operator_trial frame_peer=exited"):
            with self.subTest(extra=extra):
                self.assertFalse(launch_passed(session(LAUNCH_LINES + [extra]), 1))

    def test_launch_scope_is_exact_at_every_stage(self):
        for restart in (False, True):
            self.exchange(restart=restart, launch=True)
        changes = [dict(launch_application=value) for value in (
            "terminal", "launchproof ", "registered:launchproof", ["launchproof"], None, True, 1,
            {"application": "launchproof"}, {"application": "launchproof", "arguments": []})] + [
            dict(launch_arguments=[]), dict(launch_arguments=["x"]), dict(arguments=["x"]),
            dict(desktop_access=dict(FRAME_ACCESS)), dict(desktop_access=dict(input=True, frames=True)),
            dict(desktop_access=dict(input=False, frames=False)),
            dict(window_input="ask-every-time"), dict(window_input=dict(TRIAL_WINDOW)),
            dict(window_semantics=dict(TRIAL_WINDOW)), dict(clipboard=True), dict(capture=True),
            dict(profile="Isolated"), dict(desktop="Personal"), dict(inspection=2), dict(inspection=0),
            dict(commands=["focus"]), dict(commands=["launchproof"]),
            dict(consent="AlwaysAllowWhileUnlocked"),
            dict(source={"principal": 42, "namespace": 4, "audience": 42}),
            dict(source={"principal": 42, "namespace": 3, "audience": 42}),
            dict(source={"ssh_host_sha256": [3] * 32}),
            dict(receipt=[9] * 15), dict(receipt=[3] * 16), dict(lease=20000)]
        for change in changes:
            for restart, at in ((False, 0), (False, 1), (False, 2), (True, 1), (True, 2)):
                if change == dict(receipt=[3] * 16) and not restart:
                    continue  # Fresh in a first run. Only a restart has seen it.
                with self.subTest(change=change, restart=restart, at=at):
                    self.exchange(change, restart, launch=True, at=at)
        # The field must be present at every stage, and no other trial accepts it.
        for at in (0, 1, 2):
            with self.subTest(at=at):
                self.exchange(dict(source={"principal": 42, "namespace": 5, "audience": 42},
                                   launch_application="launchproof"), at=at)
                self.exchange(dict(launch_application="launchproof"), at=at)
                self.exchange(dict(launch_application="launchproof"), window=True, at=at)
                self.exchange(dict(launch_application="launchproof"), frames=True, at=at)
                self.exchange(dict(launch_application="launchproof"), frames=True, desktop=True, at=at)
        for wrong in (dict(window=True), dict(frames=True), dict(frames=True, desktop=True),
                      dict(relay=True), dict(disconnect=True)):
            with self.subTest(wrong=wrong), self.assertRaises(ValueError):
                review(None, [], launch=True, **wrong)
        with self.assertRaisesRegex(ValueError, "a launch takes no"):
            review(None, ["focus"], launch=True)

    def test_window_input_is_refused_outside_the_window_trial(self):
        for value in ("ask-every-time", dict(TRIAL_WINDOW), None):
            for at in (0, 1, 2):
                with self.subTest(window_input=value, at=at):
                    self.exchange(dict(window_input=value), at=at)
        with self.assertRaisesRegex(ValueError, "no actions or relay"):
            review(None, ["focus"], window=True)
        with self.assertRaisesRegex(ValueError, "no actions or relay"):
            review(None, [], relay=True, window=True)

    def test_relay_requires_the_pinned_host(self):
        with self.assertRaisesRegex(ValueError, "no stop confirmation"):
            self.exchange(relay=True, disconnect=True)
        for restart in (False, True):
            self.exchange(restart=restart, relay=True)
            self.exchange(dict(source={"ssh_host_sha256": [3] * 32}), restart, relay=True)
            self.exchange(dict(source={"principal": 42, "namespace": 3, "audience": 42}), restart, relay=True)

    def test_restart_requires_fresh_admission_for_unchanged_policy(self):
        self.exchange(restart=True)
        for change in (dict(attempt=2), dict(stage="enroll"), dict(receipt=[3] * 16),
                       dict(catalog=2), dict(inspection=3), dict(expires=int(time.time()) + 120)):
            with self.subTest(change=change):
                self.exchange(change, restart=True)

    def test_owner_verifies_each_frame_before_replying(self):
        self.exchange()
        for change in (dict(key="other"), dict(commands=["focus", "extra"]),
                       dict(inspection=3), dict(catalog=4), dict(stage="admit"),
                       dict(expires=1), dict(lease=20000), dict(receipt=16),
                       dict(receipt=[1] * 16), dict(principal={"device": 42}),
                       dict(source={"ssh_host_sha256": [3] * 32}), dict(session=9),
                       dict(source={"principal": 42, "namespace": 2, "audience": 42}),
                       dict(source={"principal": 42, "namespace": 3, "audience": 3}),
                       dict(source={"principal": 43, "namespace": 3, "audience": 42}),
                       dict(profile="Operator"), dict(desktop="Personal"),
                       dict(consent="AlwaysAllowWhileUnlocked"), dict(capture=True),
                       dict(epoch=1), dict(credential=True), dict(attempt=1)):
            with self.subTest(change=change):
                self.exchange(change)
