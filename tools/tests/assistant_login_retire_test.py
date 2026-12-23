"""Retirement in a private root with stand-in greeter, seat and installation.

Each case runs real processes and renames as namespace root. Only loginctl, the
stock daemon's path and the startup file's digest are supplied. No host path is
writable and no host process or login service is visible."""
import os
from pathlib import Path
import subprocess
import sys
import unittest

LOGIN = Path(__file__).resolve().parents[1] / "assistant_login"
RUNNER = r'''
import hashlib, os, shutil, subprocess, sys, time
from pathlib import Path
sys.path.insert(0, "/login")
import retire
os.umask(0o022)
case, move = sys.argv[1], sys.argv[2] == "move"
base, service = retire.BASE, retire.SERVICE
state = base / "state"
for path in (service / "supervise", state / "assistant", Path("/var/service"), Path("/stock"),
             Path("/sys/class/tty/tty0"), Path("/tmp/.X11-unix")):
    path.mkdir(parents=True)
state.chmod(0o700)
retire.STOCK = Path("/stock/greetd")
for program in (retire.STOCK, base / "sophia"):
    shutil.copy("/usr/bin/sleep", program)
(base / "manager").write_text("changed or unknown payload")
kept = {"unfinished": b"", "selection": b"secret scope", "assistant/identity": b"secret key"}
for name, data in kept.items():
    (state / name).write_bytes(data)
retire.RUN.write_text("#!/bin/sh\nexec greetd\n")
retire.RUN.chmod(0o755)
retire.RUN_SHA256 = hashlib.sha256(retire.RUN.read_bytes()).hexdigest()
Path("/var/service/greetd").symlink_to(service)
Path("/sys/class/tty/tty0/active").write_text("tty7\n")
(service / "supervise/stat").write_text("run\n")

def run(program, **options):
    child = subprocess.Popen(["sleep", "30"], executable=program, **options)
    while os.readlink(f"/proc/{child.pid}/exe") != str(program):
        time.sleep(0.01)
    return child

greeter = run(retire.STOCK)
(service / "supervise/pid").write_text(f"{greeter.pid}\n")
sessions = ["41"]
fields = "\n".join(retire.GREETER)
calls = 0
def loginctl(*args):
    global calls
    calls += 1
    if args[0] == "show-seat":
        # Each check asks twice, and each answer takes two calls.
        if calls > {"login-during-check": 2, "login-before-move": 4}.get(case, 99):
            return "42"
        return " ".join(sessions)
    return fields
retire.loginctl = loginctl
ids = [retire.identity(base), retire.identity(state)]
archive = retire.archive_for(ids[0])

if case == "partial": (base / "manager").unlink(); base.chmod(0o700)
if case == "wrong-installation": ids[0] = retire.identity(service)
if case == "wrong-state": ids[1] = retire.identity(service)
if case == "state-mode": state.chmod(0o755)
if case == "writable": base.chmod(0o775)
if case == "link": base.rename("/opt/elsewhere"); base.symlink_to("/opt/elsewhere")
if case == "missing": base.rename("/opt/elsewhere")
if case == "archived": archive.mkdir()
if case == "pending": os.link(retire.RUN, service / ".run.before-t364")
if case == "staged": (service / ".run.t364").touch()
if case == "down": (service / "down").touch()
if case == "startup": retire.RUN.write_text("#!/bin/sh\nexec other\n")
if case == "not-executable": retire.RUN.chmod(0o644)
if case == "fifo": retire.RUN.unlink(); os.mkfifo(retire.RUN)
if case == "stopping": (service / "supervise/stat").write_text("run, got TERM\n")
if case == "no-status": (service / "supervise/stat").unlink()
if case == "bad-pid": (service / "supervise/pid").write_text("")
if case == "other-daemon": (service / "supervise/pid").write_text(f"{run(base / 'sophia').pid}\n")
if case == "two-sessions": sessions.append("42")
if case == "user": fields = fields.replace("Class=greeter", "Class=user")
if case == "terminal": Path("/sys/class/tty/tty0/active").write_text("tty2\n")
if case == "display": Path("/tmp/.X11-unix/X77").touch()
if case == "running": run(base / "sophia")
if case == "renamed-program":
    os.link(base / "sophia", "/opt/other-name")
    run(Path("/opt/other-name"))
if case == "deleted-program":
    run(base / "sophia")
    (base / "sophia").unlink()
if case == "directory": run(retire.STOCK, cwd=state)
if case == "nested-directory": run(retire.STOCK, cwd=state / "assistant")
if case == "open-file":
    with (state / "selection").open() as held:
        run(retire.STOCK, stdin=held)
if case == "unreadable":
    listdir = os.listdir
    def refuse(path):
        if str(path).endswith("/fd"): raise PermissionError(13, "hidden process")
        return listdir(path)
    os.listdir = refuse
if case == "rename-fails":
    def fail(*_): raise OSError(5, "I/O error")
    os.rename = fail

def audit(event, args):
    if watching and event in ("open", "os.listdir", "os.scandir") and args and isinstance(args[0], (str, os.PathLike)):
        path = os.path.realpath(args[0])
        if path == str(state) or path.startswith(f"{state}/") or f"/{base.name}/state" in path:
            seen.append(path)
seen, watching = [], True
synced = []
real_sync = retire.sync
retire.sync = lambda path: (synced.append(str(path)), real_sync(path))
sys.addaudithook(audit)
sys.argv = ["retire", "--installation", "%d:%d" % ids[0], "--state", "%d:%d" % ids[1]] + ["--move"] * move
try:
    retire.main()
    done = True
except SystemExit as error:
    done = False
    print(error)
watching = False
assert not seen, seen
assert greeter.poll() is None and retire.RUN.exists()
if done and move:
    assert not os.path.lexists(base)
    assert archive.stat().st_mode & 0o7777 == 0o700
    assert synced == [str(archive), "/opt"], synced
    home = archive / base.name
else:
    assert not synced
    assert archive.exists() == (case == "archived")
    home = Path("/opt/elsewhere") if case in ("link", "missing") else base
assert {name: (home / "state" / name).read_bytes() for name in kept} == kept
if done and move:
    # A second run has nothing to retire and leaves the archive alone.
    try:
        retire.main()
        raise AssertionError("retired twice")
    except SystemExit as error:
        assert "already present" in str(error), error
    assert (home / "state/assistant/identity").read_bytes() == kept["assistant/identity"]
print("done" if done else "refused")
'''


class RetireTest(unittest.TestCase):
    def run_case(self, case, move=True):
        result = subprocess.run(
            ["bwrap", "--die-with-parent", "--unshare-all", "--uid", "0", "--gid", "0",
             "--perms", "0755", "--tmpfs", "/", "--ro-bind", "/usr", "/usr",
             "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib", "/lib64", "--symlink", "usr/bin", "/bin",
             "--dev", "/dev", "--proc", "/proc", "--perms", "0755", "--dir", "/opt",
             "--ro-bind", LOGIN, "/login", "--clearenv", "--setenv", "PATH", "/usr/bin",
             sys.executable, "-ISB", "-c", RUNNER, case, "move" if move else "check"],
            capture_output=True, text=True, timeout=20)
        self.assertEqual((result.returncode, result.stderr), (0, ""), case)
        return result.stdout

    def test_check_changes_nothing_and_move_keeps_everything(self):
        self.assertIn("Nothing changed", self.run_case("intact", move=False))
        for case in ("intact", "partial"):
            with self.subTest(case):
                self.assertIn("Retired intact", self.run_case(case))

    def test_doubt_refuses_without_a_change(self):
        for case, reason in {
            "wrong-installation": "not the recorded", "wrong-state": "not the recorded",
            "state-mode": "unexpected state permissions", "writable": "unprotected",
            "link": "unexpected link", "missing": "is absent", "archived": "already present",
            "pending": "startup file is not the original", "staged": "pending or changed startup",
            "down": "pending or changed startup", "startup": "startup file is not the original",
            "not-executable": "expected an executable", "fifo": "expected an executable",
            "stopping": "not settled", "no-status": "No such file", "bad-pid": "invalid literal",
            "other-daemon": "stock greeter is not running", "two-sessions": "exactly one session",
            "user": "not at the idle greeter", "terminal": "tty7 is not active", "display": "display :77",
            "login-during-check": "login changed during the check",
            "login-before-move": "login changed before the move", "rename-fails": "I/O error",
        }.items():
            with self.subTest(case):
                output = self.run_case(case)
                self.assertIn(reason, output)
                self.assertTrue(output.endswith("refused\n"), output)

    def test_a_remaining_or_hidden_process_refuses(self):
        for case in ("running", "renamed-program", "deleted-program", "directory", "nested-directory", "open-file"):
            with self.subTest(case):
                self.assertIn("still uses the installation", self.run_case(case))
        self.assertIn("hidden process", self.run_case("unreadable"))

    @unittest.skipIf(os.geteuid() == 0, "requires an ordinary account")
    def test_an_ordinary_account_is_refused_before_any_check(self):
        result = subprocess.run([sys.executable, "-ISB", LOGIN / "retire.py", "--installation", "0:0", "--state", "0:0"],
                                capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 1)
        self.assertIn("administrator authorization required", result.stderr)


if __name__ == "__main__":
    unittest.main()
