"""Exercise the remote guest's serial barrier without booting a guest."""
from concurrent.futures import ThreadPoolExecutor
import contextlib
import io
import os
from pathlib import Path
import select
import sys
import threading
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from remote_login import exercise as host, guest

BLACK = bytes(1280 * 720 * 3)
ACTIVE = host.NOTICE * (1280 * 40) + BLACK[1280 * 40 * 3:]


class Observer(unittest.TestCase):
    def setUp(self):
        master, slave = os.openpty()
        self.port = os.ttyname(slave)
        self.slave = slave
        self.addCleanup(os.close, slave)
        self.serial = os.fdopen(master, "wb", buffering=0)
        self.addCleanup(self.serial.close)
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))

    def test_guest_waits_beyond_the_old_delay_for_a_confirmed_hold(self):
        ready = threading.Event()
        with ThreadPoolExecutor(1) as pool, patch.object(guest, "print", create=True,
                                                         side_effect=lambda *a, **kw: ready.set()):
            pending = pool.submit(guest.await_observer, "human-loss", "held", self.port)
            self.assertTrue(ready.wait(1))
            with self.assertRaises(TimeoutError):
                pending.result(timeout=.65)
            with patch.object(host, "process", create=True) as qemu, \
                    patch.object(host, "capture", return_value=ACTIVE), \
                    patch.object(host, "event", return_value=None), \
                    patch.object(host, "time") as clock:
                clock.monotonic.side_effect = [0, .01, .02, .61, .62]
                qemu.stdin = self.serial
                host.confirm_hold("human-loss", "held")
            pending.result(timeout=1)

    def test_fatal_markers_survive_the_serial_reader(self):
        with patch.object(host, "process", create=True) as qemu:
            for reason in ("lost", "premature", "timeout", "mismatch"):
                marker = "observer-" + reason
                reader, writer = os.pipe()
                with os.fdopen(reader, "rb", buffering=0) as qemu.stdout, os.fdopen(writer, "wb", buffering=0) as tx:
                    tx.write(("remote_test=" + marker + "\n").encode())
                    with self.assertRaisesRegex(RuntimeError, marker):
                        host.event(0)

    def test_loss_after_acknowledgement_is_reported_before_removal(self):
        with patch.object(guest, "print", create=True) as report:
            with self.assertRaises(AssertionError):
                guest.require_hold(Mock(**{"poll.return_value": 1}), peer=Mock())
            report.assert_called_once_with("remote_test=observer-lost", flush=True)

    def test_forced_switch_waits_longer_and_rejects_a_short_write(self):
        with patch.object(host, "process", create=True) as qemu, \
                patch.object(host, "capture", return_value=ACTIVE) as capture, \
                patch.object(host, "event", return_value=None), patch.object(host, "time") as clock:
            clock.monotonic.side_effect = [0, .01, .02, .61, .62, .8, .81]
            qemu.stdin.write.return_value = 1
            with self.assertRaisesRegex(RuntimeError, "short acknowledgement"):
                host.confirm_hold("forced", "held")
            self.assertEqual(capture.call_count, 3)
            qemu.stdin.write.assert_called_once_with(b"forced\n")

    def test_stale_confirmation_fails(self):
        self.serial.write(b"revoke\n")
        self.assertTrue(select.select([self.slave], [], [], 1)[0])
        with self.assertRaisesRegex(RuntimeError, "premature"):
            guest.await_observer("revoke", "held", self.port)

    def test_wrong_confirmation_fails(self):
        with patch.object(guest, "print", create=True,
                          side_effect=lambda *a, **kw: self.serial.write(b"agent-loss\n")):
            with self.assertRaisesRegex(RuntimeError, "wrong"):
                guest.await_observer("revoke", "watching", self.port)

    def test_missing_confirmation_fails(self):
        with patch.object(guest.select, "select", return_value=([], [], [])) as wait:
            with self.assertRaisesRegex(RuntimeError, "timeout"):
                guest.await_observer("forced", "held", self.port)
            self.assertEqual(wait.call_args.args[-1], 2)

    def test_bad_sample_or_early_close_never_authorizes_removal(self):
        for bad, reason in ((None, "wrong scanout mode"), (BLACK, "missing activity"),
                            (ACTIVE[:-1] + b"x", "not the bare lock"), (ACTIVE, "premature end")):
            with self.subTest(reason=reason), patch.object(host, "process", create=True) as qemu, \
                    patch.object(host, "capture", side_effect=[ACTIVE, bad]), \
                    patch.object(host, "event", side_effect=[None, "closed"]):
                with self.assertRaisesRegex(AssertionError, reason):
                    host.confirm_hold("revoke", "watching")
                qemu.stdin.write.assert_not_called()

    def test_paint_must_remain_active_even_with_a_queued_hold(self):
        with patch.object(host, "capture", return_value=BLACK), patch.object(host, "event", return_value="held"):
            with self.assertRaisesRegex(AssertionError, "missing activity"):
                host.painted(["color 3", "held"])

    def test_removal_must_precede_closure_exactly_once(self):
        for markers in (["closed"], ["removing", "removing"], ["removing", "closed"]):
            with patch.object(host, "capture", return_value=BLACK), patch.object(host, "event", side_effect=markers):
                if markers == ["removing", "closed"]:
                    host.ending(1, removing=True)
                else:
                    with self.assertRaises(AssertionError):
                        host.ending(1, removing=True)


if __name__ == "__main__":
    unittest.main()
