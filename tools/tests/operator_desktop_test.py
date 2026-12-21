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
from check_operator_desktop import TRIAL_KEY, review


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

    def exchange(self, changes=None, restart=False, relay=False, disconnect=False):
        owner, peer = socket.socketpair()
        with owner, peer, contextlib.redirect_stdout(io.StringIO()) as display:
            expires = int(time.time()) + 60
            previous = None
            if restart:
                previous = (dict(expires=expires, catalog=1, inspection=2, session=7),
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
                if i == (1 if restart else 2) and changes:
                    frame.update(changes)
                peer.sendall(json.dumps(frame).encode() + b"\n")
            peer.sendall(b"active\nstopped\n")
            if changes:
                with self.assertRaises(ValueError):
                    review(owner, ["focus"], previous, relay=relay)
                self.assertNotIn("CONTROL ACTIVE", display.getvalue())
            else:
                review(owner, ["focus"], previous, relay=relay, disconnect=disconnect)
                output = display.getvalue()
                self.assertLess(output.index("CONTROL ARMED"), output.index("CONTROL ACTIVE"))
                self.assertLess(output.index("CONTROL ACTIVE"), output.index("CONTROL STOPPED"))
            owner.shutdown(socket.SHUT_WR)
            with peer.makefile("rb") as replies:
                expected = b"" if restart else b"E" + bytes(16)
                if not restart or not changes:
                    expected += b"A" + bytes([1]) * 16
                if not changes:
                    expected += b"V" + bytes([2]) * 16
                self.assertEqual(replies.read(), expected)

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
