"""Status-only checks for the installed login. Never open an input device."""

import io
import os
from pathlib import Path
import socket
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "lib"))
import input_guard_status as guard

READY = (b"sophia_session_input_guard schema=2 status=ready source=udev seat=seat0 "
         b"devices=6 keyboards=3 open_usec=128\n")


class InputGuardStatus(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.armed = Path(temp.name) / "armed"
        self.triggered = Path(temp.name) / "triggered"
        self.log = io.BytesIO()

    def relay(self, records):
        guard.relay(io.BytesIO(records), self.armed, self.triggered, self.log)

    def test_trigger_records_the_same_markers_and_log_as_a_local_guard(self):
        records = READY + guard.ARMED + guard.TRIGGERED
        self.relay(records)
        self.assertEqual(self.armed.read_bytes(), b"armed\n")
        self.assertEqual(self.triggered.read_bytes(), b"triggered\n")
        self.assertEqual(self.log.getvalue(), records)

    def test_missing_keyboard_wrong_seat_and_late_or_incomplete_arming(self):
        for records in [
                b"", guard.ARMED, READY, READY + guard.TRIGGERED,
                READY + guard.ARMED[:-1],
                READY.replace(b"seat0", b"seat1") + guard.ARMED,
                READY.replace(b"udev", b"paths") + guard.ARMED,
                READY.replace(b"keyboards=3", b"keyboards=0") + guard.ARMED,
                READY.replace(b"keyboards=3", b"keyboards=7") + guard.ARMED]:
            with self.subTest(records=records), self.assertRaises(ValueError):
                self.relay(records)
            self.assertFalse(self.armed.exists())
            self.assertFalse(self.triggered.exists())

    def test_lost_guard_cannot_report_a_successful_trigger(self):
        for end in [b"", b"unknown\n", guard.ARMED, guard.TRIGGERED[:-1]]:
            with self.subTest(end=end), self.assertRaises(ValueError):
                self.relay(READY + guard.ARMED + end)
            self.assertFalse(self.triggered.exists())
            self.armed.unlink()

    def test_stale_armed_marker_is_refused(self):
        self.armed.write_bytes(b"old")
        with self.assertRaises(FileExistsError):
            self.relay(READY + guard.ARMED + guard.TRIGGERED)
        self.assertEqual(self.armed.read_bytes(), b"old")
        self.assertFalse(self.triggered.exists())

    @unittest.skipUnless(sys.platform == "linux", "Linux login credentials")
    def test_only_a_login_socket_from_root_is_accepted(self):
        left, right = socket.socketpair()
        with left, right:
            if os.geteuid() or os.getegid():
                with self.assertRaises(ValueError):
                    guard.login_channel(left)
            else:
                guard.login_channel(left)
        left, right = socket.socketpair(type=socket.SOCK_DGRAM)
        with left, right, self.assertRaises(ValueError):
            guard.login_channel(left)


if __name__ == "__main__":
    unittest.main()
