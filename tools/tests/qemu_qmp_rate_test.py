#!/usr/bin/env python3
"""The fixed-rate sender reports a delayed wake as lateness, with a fake clock."""

import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import qemu_qmp_rate


class Clock:
    """Time moves only when slept; `oversleep` is added to each sleep."""

    def __init__(self, oversleep=0.0):
        self.time = 100.0
        self.oversleep = oversleep

    def now(self):
        return self.time

    def sleep(self, seconds):
        self.time += seconds + self.oversleep


class PacedTest(unittest.TestCase):
    def run_paced(self, clock, sent):
        return qemu_qmp_rate.paced(4, 100, sent.append, clock.now, clock.sleep)

    def test_punctual_wakes_are_not_late(self):
        sent = []
        elapsed, late = self.run_paced(Clock(), sent)
        self.assertEqual(sent, [0, 1, 2, 3])
        self.assertAlmostEqual(late, 0.0)
        self.assertAlmostEqual(elapsed, 0.03)

    def test_a_delayed_wake_is_reported(self):
        sent = []
        _, late = self.run_paced(Clock(oversleep=0.004), sent)
        self.assertEqual(sent, [0, 1, 2, 3])
        self.assertAlmostEqual(late, 0.004)

    def test_a_slow_send_does_not_shift_later_deadlines(self):
        clock = Clock()
        sent = []

        def slow(index):
            sent.append(clock.now())
            if index == 0:
                clock.time += 0.025

        _, late = qemu_qmp_rate.paced(4, 100, slow, clock.now, clock.sleep)
        # Sends 1 and 2 were already due; send 3 is back on its own deadline.
        self.assertAlmostEqual(late, 0.015)
        self.assertAlmostEqual(sent[3], 100.03)


if __name__ == "__main__":
    unittest.main()
