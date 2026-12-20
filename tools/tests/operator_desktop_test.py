"""The disposable launcher acknowledges only its exact preauthorized display."""
import contextlib
import io
import json
from pathlib import Path
import socket
import sys
import time
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from check_operator_desktop import TRIAL_KEY, review


class OwnerDisplay(unittest.TestCase):
    def exchange(self, changes=None):
        owner, peer = socket.socketpair()
        with owner, peer, contextlib.redirect_stdout(io.StringIO()) as display:
            expires = int(time.time()) + 60
            for i, stage in enumerate(("enroll", "admit", "active")):
                frame = dict(stage=stage, lease=10000 if i else 0, receipt=[i] * 16,
                             key=TRIAL_KEY, commands=["focus"], expires=expires,
                             catalog=1, inspection=2)
                if i == 2 and changes:
                    frame.update(changes)
                peer.sendall(json.dumps(frame).encode() + b"\n")
            peer.sendall(b"active\nstopped\n")
            if changes:
                with self.assertRaises(ValueError):
                    review(owner, ["focus"])
                self.assertNotIn("CONTROL ACTIVE", display.getvalue())
            else:
                review(owner, ["focus"])
                output = display.getvalue()
                self.assertLess(output.index("CONTROL ARMED"), output.index("CONTROL ACTIVE"))
                self.assertLess(output.index("CONTROL ACTIVE"), output.index("CONTROL STOPPED"))
            owner.shutdown(socket.SHUT_WR)
            with peer.makefile("rb") as replies:
                self.assertEqual(replies.read(), bytes(16) + bytes([1]) * 16
                                 + (b"" if changes else bytes([2]) * 16))

    def test_owner_verifies_each_frame_before_replying(self):
        self.exchange()
        for change in (dict(key="other"), dict(commands=["focus", "extra"]),
                       dict(inspection=3), dict(catalog=4), dict(stage="admit"),
                       dict(expires=1), dict(lease=20000), dict(receipt=16)):
            with self.subTest(change=change):
                self.exchange(change)
