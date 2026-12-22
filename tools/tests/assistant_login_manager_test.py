"""The compiled login manager in a private root (assistant_login_manager_control.c).
An interrupted desktop login must leave a marker which keeps the Assistant off.
The variant without the marker shows the repeated failure it prevents.

The guard and supervisor are stand-ins. As in checkpoint.rs, theirs spends the
receipt at startup and restores it only after a clean end."""
from pathlib import Path
import subprocess
import tempfile
import unittest

TESTS = Path(__file__).resolve().parent
LOGIN = TESTS.parent / "assistant_login"
BASES = {"desktop": "/opt/sophia-assistant-desktop", "trial": "/opt/sophia-assistant-login"}
GUARD = """#!/bin/sh
[ -e /control/unarmed ] && exit 1
printf 'ready\\nsophia_session_input_guard schema=1 status=armed\\n'
[ -e /control/guard ] && { sleep 0.3; exit 0; }
exec sleep 30
"""
SUPERVISOR = """#!/bin/sh
# MODE PARENT_PID, in the state directory.
[ -e unfinished ] && marked=marked || marked=unmarked
echo "$1 $marked" >>/control/calls
case $1 in
--create) [ ! -e receipts/receipt ] || exit 1 ;;
*) [ -s receipts/receipt ] || exit 1 ;;
esac
: >receipts/receipt
[ -e /control/fail ] && exit 1
[ -e /control/term ] && { kill -TERM "$2"; sleep 30; }
[ -e /control/kill ] && { kill -KILL "$2"; sleep 30; }
[ -e /control/guard ] && sleep 30
echo clean >receipts/receipt
"""
# Each argument is one login: a fault name, or "clean". setup-* prepares the state.
RUNNER = """
mkdir -p $BASE/state/receipts
cp /stand-in/sophia /stand-in/sophia-assistant-login $BASE/
echo trial >$BASE/state/account
chmod -R go= $BASE/state
cd $BASE/state
for step; do
    case $step in
    setup-file) : >unfinished; continue ;;
    setup-link) ln -s missing unfinished; continue ;;
    setup-directory) mkdir unfinished; continue ;;
    esac
    rm -f /control/*
    : >/control/$step
    { /manager 1000 </dev/null >/dev/null; } 2>/dev/null && result=ok || result=failed
    [ -e unfinished ] || [ -L unfinished ] && marker=marked || marker=unmarked
    [ -s receipts/receipt ] && receipt=clean || receipt=spent
    echo "$step $result $marker $receipt" $(cat /control/calls 2>/dev/null)
done
"""


class ManagerTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.directory = tempfile.TemporaryDirectory()
        cls.root = Path(cls.directory.name)
        for name, flags in (("desktop", ["-DSOPHIA_DESKTOP"]), ("trial", [])):
            subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-DSOPHIA_GREETD", *flags,
                            TESTS / "assistant_login_manager_control.c",
                            "-o", cls.root / name], check=True)
        for name, text in (("sophia", GUARD), ("sophia-assistant-login", SUPERVISOR)):
            (cls.root / name).write_text(text)
            (cls.root / name).chmod(0o755)
        (cls.root / "passwd").write_text("trial:x:1000:1000::/:/bin/false\n")

    @classmethod
    def tearDownClass(cls):
        cls.directory.cleanup()

    def logins(self, *steps, variant="desktop"):
        result = subprocess.run(
            ["bwrap", "--die-with-parent", "--unshare-all", "--uid", "0", "--gid", "0",
             "--ro-bind", "/usr", "/usr", "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib", "/lib64",
             "--symlink", "usr/bin", "/bin", "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/opt",
             "--dir", "/sys/class/input", "--dir", "/control", "--ro-bind", self.root, "/stand-in",
             "--ro-bind", self.root / "passwd", "/etc/passwd",
             "--ro-bind", self.root / variant, "/manager",
             "--clearenv", "--setenv", "PATH", "/usr/bin", "--setenv", "BASE", BASES[variant],
             "sh", "-c", RUNNER, "sh", *steps],
            capture_output=True, text=True, timeout=20)
        self.assertEqual((result.returncode, result.stderr), (0, ""))
        return result.stdout.splitlines()

    def test_clean_logins_resume_without_a_marker(self):
        self.assertEqual(self.logins("clean", "clean"), [
            "clean ok unmarked clean --create marked",
            "clean ok unmarked clean --resume-pending marked"])

    def test_interruption_disables_the_assistant_until_an_administrator_acts(self):
        for step in ("fail", "guard", "term", "kill"):
            with self.subTest(step):
                self.assertEqual(self.logins("clean", step, "clean"), [
                    "clean ok unmarked clean --create marked",
                    f"{step} failed marked spent --resume-pending marked",
                    "clean failed marked spent"])

    def test_failed_first_login_is_not_repeated(self):
        self.assertEqual(self.logins("fail", "clean"), [
            "fail failed marked spent --create marked", "clean failed marked spent"])

    def test_failure_before_the_supervisor_keeps_the_receipt_and_the_marker(self):
        for step in ("login1", "unarmed"):
            with self.subTest(step):
                self.assertEqual(self.logins("clean", step, "clean"), [
                    "clean ok unmarked clean --create marked",
                    f"{step} failed marked clean", "clean failed marked clean"])

    def test_failed_terminal_restoration_is_not_a_clean_end(self):
        self.assertEqual(self.logins("restore"), ["restore failed marked clean --create marked"])

    def test_any_existing_marker_refuses_before_startup(self):
        for kind in ("file", "link", "directory"):
            with self.subTest(kind):
                self.assertEqual(self.logins(f"setup-{kind}", "clean"), ["clean failed marked spent"])

    def test_trial_without_the_marker_repeats_the_failure(self):
        self.assertEqual(self.logins("clean", "guard", "clean", "clean", variant="trial"), [
            "clean ok unmarked clean --create unmarked",
            "guard failed unmarked spent --resume unmarked",
            "clean failed unmarked spent --resume unmarked",
            "clean failed unmarked spent --resume unmarked"])

    def test_greetd_checks_the_marker_the_manager_writes(self):
        patch = (LOGIN / "greetd-0.10.3.patch").read_text()
        self.assertIn('+const DESKTOP_STATE: &str = "%s/state";' % BASES["desktop"], patch)
        self.assertIn('state.join("unfinished")', patch)


if __name__ == "__main__":
    unittest.main()
