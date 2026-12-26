import unittest

from check import check


def transcript():
    lines = ["route dmabuf"]
    for size, limit in [(8294400, 50000000), (33177600, 100000000)]:
        lines.extend(f"copy {size} {frame} {limit} 1000" for frame in range(1, 65))
        lines.append(f"complete {size}")
    return "\n".join(lines)


class Controls(unittest.TestCase):
    def test_both_limits_are_inclusive(self):
        self.assertEqual(check(transcript(), "dmabuf"), {8294400: 50000000, 33177600: 100000000})

    def test_one_nanosecond_late_fails_each_size(self):
        for limit in (50000000, 100000000):
            late = transcript().replace(f" {limit} ", f" {limit + 1} ", 1)
            with self.assertRaises(ValueError):
                check(late, "dmabuf")

    def test_lost_duplicated_or_unfinished_work_cannot_pass(self):
        rows = transcript().splitlines()
        for data in ([], rows[:30], rows[:-1], rows + rows, rows[:1] + rows[2:],
                     rows[:6] + rows[5:], [rows[0], rows[2], rows[1]] + rows[3:]):
            with self.assertRaises(ValueError):
                check("\n".join(data), "dmabuf")

    def test_fixture_cannot_supply_a_device_result(self):
        with self.assertRaises(ValueError):
            check(transcript().replace("dmabuf", "fixture"), "dmabuf")


if __name__ == "__main__":
    unittest.main()
