import json
import unittest
from unittest.mock import patch

from verify_training import verify


class TrainingWorkload(unittest.TestCase):
    def test_x_requires_one_complete_client(self):
        complete = 'sophia_present_cpu_result {"status":"complete"}\n'
        verify("1", complete)
        for refused in ("", complete + complete, complete.replace("complete", "failed")):
            with self.subTest(refused=refused), self.assertRaises(ValueError):
                verify("1", refused)

    def test_panel_requires_the_rendered_generations_and_the_mapped_transport(self):
        receipts = [
            "sophia_live_session_lock schema=1 status=authenticator_ready",
            "sophia_live_wm schema=4 status=ready adapter=sophia_wm_fs_v1 socket=session_owned",
            "sophia_shell_component schema=1 status=negotiated slot=0 role=bar",
            "cpu_bar schema=1 source=owned_ring producer=cpu_shm fill=shade_mod128_a255",
            "panel_control_ring revision=10 active=true",
            "sophia_live_session_cleanup schema=1 status=clean",
        ]
        records = [json.dumps({"event": "terminal", "candidate_generation": i, "outcome": "presented"})
                   for i in range(1, 361)]
        records.append(json.dumps({"event": "end", "offered": 360, "completed": 360,
                                   "explicit_retires_sent": 359, "predecessor_releases_received": 359}))
        complete = "\n".join(receipts + records)
        with patch("verify_training.unpack", return_value=("", complete.encode(), {})):
            verify("panel", "")
        for refused in (complete.replace(receipts[4], ""), complete.replace(records[15], ""),
                        complete.replace('"presented"', '"refused"', 1), complete + "\n" + records[-1]):
            with self.subTest(), patch("verify_training.unpack", return_value=("", refused.encode(), {})):
                with self.assertRaises(ValueError):
                    verify("panel", refused)


if __name__ == "__main__":
    unittest.main()
