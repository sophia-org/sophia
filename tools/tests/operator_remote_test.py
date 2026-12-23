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
    def trial(self, fault=None):
        args = desktop.arguments().parse_args([
            "--installed", KIT, "--wm", WM, "--layout", LAYOUT,
            "--ssh-relay", str(Path(KIT) / "operator-ssh"),
            "--desktop-peer", str(Path(KIT) / "sophia-desktop-peer")])
        log = io.StringIO()
        with tempfile.TemporaryDirectory() as work, contextlib.redirect_stdout(log), contextlib.redirect_stderr(log):
            probe = Path(work)
            if fault is None:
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
        self.assertIn("operator_trial remote=stopped console=locked", self.trial())

    def test_unprotected_service_fails_before_review(self):
        log = self.trial(lambda path: path.chmod(0o620))
        self.assertIn("pam service file is not a root-owned, protected file", log)
        self.assertNotIn("operator_trial remote_pam=submitted", log)

    def test_denial_after_proof_opens_no_streams(self):
        log = self.trial(lambda path: path.write_text("auth required pam_deny.so\naccount required pam_permit.so\n"))
        self.assertIn("operator_trial remote_pam=submitted", log)
        self.assertIn("operator_trial status=failed reason=operator admission denied", log)
