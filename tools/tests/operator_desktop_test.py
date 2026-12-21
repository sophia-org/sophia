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
from check_operator_desktop import (FRAME_ACCESS, NATIVE_WINDOW, TRIAL_KEY, TRIAL_WINDOW, review,
                                    window_passed)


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
        base = [sys.executable, "-B", launcher, "--installed", "/", "--wm", sys.executable,
                "--layout", "test", "--frame-peer", sys.executable]
        for extra in (["focus"], ["--ssh-relay", sys.executable], ["--workload", sys.executable],
                      ["--disconnect"], ["--command-peer", sys.executable],
                      ["--observe-peer", sys.executable], ["--window-peer", sys.executable],
                      ["--native-peer", sys.executable], ["--stop-during", "key"]):
            with self.subTest(extra=extra):
                result = subprocess.run(base + extra, capture_output=True, text=True, timeout=5)
                self.assertEqual(result.returncode, 2, result.stderr)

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
                 window=False, native=False, at=None, frames=False):
        target = NATIVE_WINDOW if native else TRIAL_WINDOW
        actions = [] if window or frames else ["focus"]
        bad = None if not changes else (1 if restart else 2) if at is None else at
        owner, peer = socket.socketpair()
        with owner, peer, contextlib.redirect_stdout(io.StringIO()) as display:
            expires = int(time.time()) + 60
            previous = None
            if restart:
                previous = (dict(expires=expires, catalog=1, inspection=None if window or frames else 2,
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
                                 desktop_access=dict(FRAME_ACCESS))
                if i == bad:
                    frame.update(changes)
                peer.sendall(json.dumps(frame).encode() + b"\n")
            peer.sendall(b"active\nstopped\n")
            if changes:
                with self.assertRaises(ValueError):
                    review(owner, actions, previous, relay=relay, window=window, native=native,
                           frames=frames)
                self.assertNotIn("CONTROL ACTIVE", display.getvalue())
            else:
                review(owner, actions, previous, relay=relay, disconnect=disconnect, window=window, native=native,
                       frames=frames)
                output = display.getvalue()
                self.assertEqual(frames, "the peer can read and save ordinary desktop frames"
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
