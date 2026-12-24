#!/usr/bin/python3 -IS
"""Install, arm, report and retire the one-use tty8 window trial. Run as root.

  install KIT SUMS ACCOUNT /dev/input/by-id/NAME-event-kbd
  case key-motion|drag-motion|key-lock|drag-lock [--after-unfinished]
  report
  remove

Nothing is ever deleted or reset. A used state directory is kept beside the
new one, and removal renames the installation. tty7 is never touched.
"""
import hashlib
import os
from pathlib import Path
import pwd
import secrets
import sys

BASE = Path("/opt/sophia-window-trial")
SERVICE = Path("/etc/sv/sophia-window-trial")
LINK = Path("/var/service") / SERVICE.name
KEYBOARDS = Path("/dev/input/by-id")
FILES = dict.fromkeys(("sophia", "sophia-factotum", "sophia-factotum-pam", "sophia-operator-trial",
                       "operator-agent", "seat-witness", "wm"), 0o755)
FILES.update({"manager": 0o700, "seat.py": 0o600, "desktop.kdl": 0o644})
CASES = ("key-motion", "drag-motion", "key-lock", "drag-lock")
# In the order the login reaches them. See docs/validation.md.
MARKS = ("unfinished", "started", "supervisor", "session", "enroll", "admit", "active",
         "why-hold-too-short", "why-hold-too-long", "why-hold-stale", "why-input-interrupted", "why-expired",
         "pending", "saw-interrupted", "saw-locked", "saw-expired", "cancelled", "expired")


def write(path, data, mode=0o600):
    with path.open("xb") as stream:
        stream.write(data)
        os.fchmod(stream.fileno(), mode)
        os.fsync(stream.fileno())


def running():
    for process in Path("/proc").glob("[0-9]*"):
        try:
            if os.path.samefile(process / "exe", BASE / "manager"):
                return True
        except OSError:
            pass
    return False


def install(kit, sums, account, keyboard):
    pw = pwd.getpwnam(account)
    if not pw.pw_uid or not pw.pw_gid:
        raise SystemExit("The account must not be root")
    if (keyboard.parent != KEYBOARDS or not keyboard.name.endswith("-event-kbd")
            or not keyboard.is_symlink() or not keyboard.is_char_device()):
        raise SystemExit("Select one existing keyboard by its exact by-id path")
    expected = dict(reversed(line.split()) for line in sums.read_text().splitlines())
    if expected.keys() != FILES.keys() or {p.name for p in kit.iterdir()} != FILES.keys():
        raise SystemExit("The package or its hash list does not hold exactly the ten files")
    data = {name: (kit / name).read_bytes() for name in FILES}
    if any(hashlib.sha256(data[name]).hexdigest() != expected[name] for name in FILES):
        raise SystemExit("The package differs from its hash list")
    for directory in (BASE.parent, SERVICE.parent, LINK.parent.resolve(strict=True)):
        if directory.stat().st_uid or directory.stat().st_mode & 0o022:
            raise SystemExit("Unprotected installation directory")
    for path in (BASE, SERVICE, LINK, Path("/var/service/agetty-tty8")):
        if os.path.lexists(path):
            raise SystemExit(f"Refusing to replace {path}")
    BASE.mkdir()
    for name, mode in FILES.items():
        write(BASE / name, data[name], mode)
    write(BASE / "account", (pw.pw_name + "\n").encode())
    (BASE / "keyboard").symlink_to(keyboard)
    BASE.chmod(0o755)
    SERVICE.mkdir()
    write(SERVICE / "down", b"")
    write(SERVICE / "run", b"""#!/bin/sh
exec /usr/bin/chpst -P /usr/bin/agetty --noissue --skip-login \\
    --login-program /opt/sophia-window-trial/manager tty8 38400 linux
""", 0o700)
    LINK.symlink_to(SERVICE)
    print("Installed the stopped tty8 window trial. No state yet. No change to tty7.")


def arm(name, after_unfinished):
    if name not in CASES or running():
        raise SystemExit("Unknown case, or the trial is running")
    state = BASE / "state"
    if state.exists():
        if (state / "unfinished").exists() and not after_unfinished:
            raise SystemExit("The last start did not finish. Review it, then pass --after-unfinished")
        used = sum(1 for _ in BASE.glob("used.*"))
        state.rename(BASE / f"used.{used}")
    state.mkdir(0o700)
    write(state / "account", (BASE / "account").read_bytes())
    (state / "keyboard").symlink_to(os.readlink(BASE / "keyboard"))
    write(state / "case", (name + "\n").encode())
    print("Armed one start for", name)


def report():
    for state in (*sorted(BASE.glob("used.*"), key=lambda p: int(p.name[5:])), BASE / "state"):
        if state.is_dir():
            name = (state / "case").read_text().strip()
            print(state.name, name if name in CASES else "invalid",
                  *(mark for mark in MARKS if (state / mark).exists()))


def remove():
    if running():
        raise SystemExit("The trial is running")
    if LINK.is_symlink():
        LINK.unlink()
    retired = BASE.with_name(f".sophia-window-trial-retired-{secrets.token_hex(4)}")
    BASE.rename(retired)
    retired.chmod(0o700)
    print("Withdrew the service link and retired the installation to", retired)
    print("Left in place for review:", SERVICE)


def main(args):
    os.umask(0o077)
    if os.getuid() or os.geteuid():
        raise SystemExit("Run as root")
    match args:
        case ["install", kit, sums, account, keyboard]:
            install(Path(kit), Path(sums), account, Path(keyboard))
        case ["case", name]:
            arm(name, False)
        case ["case", name, "--after-unfinished"]:
            arm(name, True)
        case ["report"]:
            report()
        case ["remove"]:
            remove()
        case _:
            raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
