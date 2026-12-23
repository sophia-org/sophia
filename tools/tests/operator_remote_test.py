"""Require a protected, independent PAM service in the installed locked trial."""
import contextlib
import io
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import check_operator_desktop as desktop

KIT, WM, LAYOUT = (os.environ.get(f"SOPHIA_OPERATOR_{name}") for name in ("KIT", "WM", "LAYOUT"))


@unittest.skipUnless(KIT and WM and LAYOUT and (Path(KIT) / "operator-ssh").is_file(),
                     "needs SOPHIA_OPERATOR_KIT with operator-ssh, _WM and _LAYOUT")
class RemoteVerifier(unittest.TestCase):
    def trial(self, fault=None, *, busy=False):
        args = desktop.arguments().parse_args([
            "--installed", KIT, "--wm", WM, "--layout", LAYOUT,
            "--ssh-relay", str(Path(KIT) / "operator-ssh"),
            "--desktop-peer", str(Path(KIT) / "sophia-desktop-peer")])
        log = io.StringIO()
        with tempfile.TemporaryDirectory() as work, contextlib.redirect_stdout(log), contextlib.redirect_stderr(log):
            probe = Path(work)
            if busy:
                args.stop_during = "drag"
                (probe / "cleanup-busy").touch()
                with self.assertRaises(SystemExit):
                    desktop.run(probe, args)
            elif fault is None:
                desktop.run(probe, args)
            else:
                service = desktop.remote_policy(probe)
                fault(service)
                with patch.object(desktop, "remote_policy", return_value=service), self.assertRaises(SystemExit):
                    desktop.run(probe, args)
                self.assertNotIn("operator_trial remote=active", log.getvalue())
                self.assertNotIn("operator_trial desktop_input=", log.getvalue())
                self.assertNotIn("panicked", log.getvalue())
        return log.getvalue()

    def test_permit_only_in_remote_service(self):
        log = self.trial()
        ordered = [
            "operator_trial remote_cover=pass runtime=session input_epoch=applied ordinary_injection=closed",
            "operator_trial remote_pam=submitted",
            "operator_trial remote=active holder=human42 pam=fixture outputs=1 heads=2 console=locked",
            "operator_trial remote=stopped console=locked",
        ]
        self.assertEqual([line for line in log.splitlines() if line in ordered], ordered)

    def test_unprotected_service_fails_before_review(self):
        log = self.trial(lambda path: path.chmod(0o620))
        self.assertIn("pam service file is not a root-owned, protected file", log)
        self.assertNotIn("operator_trial remote_cover=", log)
        self.assertNotIn("operator_trial remote_pam=submitted", log)

    def test_denial_after_proof_opens_no_streams(self):
        log = self.trial(lambda path: path.write_text("auth required pam_deny.so\naccount required pam_permit.so\n"))
        self.assertLess(log.index("operator_trial remote_cover=pass"), log.index("operator_trial remote_pam=submitted"))
        self.assertIn("operator_trial status=failed reason=operator admission denied", log)

    def test_busy_release_outlives_both_cover_and_input_epoch(self):
        log = self.trial(busy=True)
        self.assertEqual(log.count("operator_trial remote=active "), 1, log)
        self.assertEqual(log.count("operator_trial remote_cleanup=pass release=retried cover=lost epoch=advanced"), 1, log)
        self.assertEqual(log.count("operator_desktop_witness status=pass target=B interrupted=drag"), 1, log)
        for text in ("remote=stopped", "desktop_input=pass", "operator_trial stop=pass",
                     "operator_desktop_witness status=fail", "panicked"):
            self.assertNotIn(text, log)
