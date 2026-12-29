"""Host-side controls for clipped synthetic surfaces on the virtual head."""
import unittest

from private_session import expected_frame, read_frame


def pixel(picture, x, y):
    offset = 4 * (640 * y + x)
    return picture[offset:offset + 4]


class FrameTest(unittest.TestCase):
    def test_empty_frame_has_only_background_and_no_focus(self):
        lines = [b"WM outcome 1 1 Committed", b"WM outcome 1 2 Committed",
                 b"WM rect 1 1 0 8 8 308 344 1", b"WM indicator 1 2 0 4",
                 b"WM indicator 1 2 1 1", b"WM indicator 2 2 1 0"]
        picture, windows, focus = read_frame(lines, 1, 2, 0, {0: 4, 1: 1})
        self.assertEqual(picture, bytes([34, 26, 22, 255]) * (640 * 360))
        self.assertEqual(windows, {})
        self.assertIsNone(focus)
        with self.assertRaises(ValueError):
            read_frame(lines, 1, 1, 0)
        with self.assertRaises(ValueError):
            read_frame(lines, 1, 2, 2)

    def test_indicator_rows_are_complete_and_unique(self):
        rows = [b"WM indicator 1 2 0 4", b"WM indicator 1 2 1 1"]
        for invalid in [rows[:1], rows + rows[:1], rows + [b"WM indicator 1 2 2 0"],
                        [rows[0], b"WM indicator 1 2 1 0"]]:
            with self.subTest(rows=invalid), self.assertRaises(ValueError):
                read_frame([b"WM outcome 1 2 Committed", *invalid], 1, 2, 0, {0: 4, 1: 1})

    def test_same_pixels_cannot_substitute_for_a_refusal(self):
        refusal = b"WM outcome 1 2 RejectedInvalid"
        commit = b"WM outcome 1 2 Committed"
        read_frame([refusal], 1, 2, 0, rejected=True)
        for rows in ([], [commit], [refusal, refusal], [refusal, commit],
                     [b"WM outcome 2 2 RejectedInvalid"]):
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                read_frame(rows, 1, 2, 0, rejected=True)
        with self.assertRaises(ValueError):
            read_frame([refusal], 1, 2, 0)

    def test_offscreen_columns_never_wrap_into_adjacent_rows(self):
        for x in (-308, 640):
            with self.subTest(x=x):
                rows = [(0, 8, 8, 308, 344, 0), (1, 324, 8, 308, 344, 1)]
                original, _, _ = expected_frame(rows, 2)
                actual, windows, focus = expected_frame([*rows, (2, x, 8, 308, 344, 0)], 3)
                self.assertEqual(actual, original)
                self.assertEqual(windows[2], (x, 8, 308, 344))
                self.assertEqual(focus, 1)

    def test_partial_columns_are_cropped_on_both_edges(self):
        rows = [(0, -300, 8, 308, 344, 0), (1, 166, 8, 308, 344, 1),
                (2, 632, 8, 308, 344, 0)]
        picture, _, _ = expected_frame(rows, 3)
        self.assertEqual(len(picture), 4 * 640 * 360)
        for x in (0, 7):
            self.assertEqual(pixel(picture, x, 34), bytes([160, 136, 49, 255]))
        for x in (632, 639):
            self.assertEqual(pixel(picture, x, 34), bytes([113, 168, 77, 255]))
        for x in (8, 631):
            self.assertEqual(pixel(picture, x, 34), bytes([34, 26, 22, 255]))
        self.assertEqual(pixel(picture, 166, 34), bytes([178, 236, 255, 255]))

    def test_identity_and_focus_are_unambiguous(self):
        active = (0, 8, 8, 308, 344, 1)
        other = (1, 324, 8, 308, 344, 0)
        for rows in [[active, active], [active, (*other[:-1], 1)],
                     [(*active[:-1], 0), other], [(0, -1, 8, 308, 344, 1), other],
                     [active, (0, *other[1:])], [active]]:
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                expected_frame(rows, 2)


if __name__ == "__main__":
    unittest.main()
