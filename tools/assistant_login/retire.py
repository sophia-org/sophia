#!/usr/bin/python3 -IS
"""Move one recorded Assistant desktop installation aside, unread and intact.

By default this only checks. As root, with the ids recorded for the installation,

    python3 -IS retire.py --installation 2083:101 --state 2083:102

prints the archive it would use. Add --move to retire the installation. Any
doubt about the seat, the stock greeter or a remaining process refuses.

The archive keeps the key, receipt and any unfinished marker. Never move it
back or clear it. Provision a new registration separately. This does not
install, activate, restart or delete anything.
"""
import argparse
import hashlib
import os
from pathlib import Path
import stat
import subprocess

BASE = Path("/opt/sophia-assistant-desktop")
SERVICE = Path("/etc/sv/greetd")
RUN = SERVICE / "run"
# The distribution's startup file. A package change needs a new review.
RUN_SHA256 = "fd0b5b517874c135a9dbce1cbc132ea9386d100b477b4dcf111f44d997b9bdc3"
STOCK = Path("/usr/bin/greetd")
GREETER = {"Active=yes", "Class=greeter", "TTY=tty7", "Seat=seat0", "Remote=no", "Name=_greeter",
           "Service=greetd", "State=active"}


class Refused(Exception):
    pass


def require(test, reason):
    if not test:
        raise Refused(reason)


def identity(path):
    info = path.lstat()
    return info.st_dev, info.st_ino


def protected(path):
    require(path.resolve(strict=True) == path, f"unexpected link at {path}")
    for part in (path, *path.parents):
        info = part.lstat()
        require(info.st_uid == 0 and not info.st_mode & 0o022, f"unprotected {part}")


def loginctl(*args):
    return subprocess.check_output(["/usr/bin/loginctl", *args], text=True, timeout=6, env={}).strip()


def stock_greeter():
    """The stock daemon with its original startup file and nobody logged in on seat 0."""
    for path in (STOCK, RUN):
        protected(path)
        mode = path.stat().st_mode
        require(stat.S_ISREG(mode) and mode & 0o111, f"expected an executable file at {path}")
    require(RUN.stat().st_nlink == 1 and hashlib.sha256(RUN.read_bytes()).hexdigest() == RUN_SHA256,
            "the greeter's startup file is not the original")
    for name in os.listdir(SERVICE):
        require(not name.startswith(".run") and name not in ("down", "finish", "control"),
                f"pending or changed startup: {SERVICE / name}")
    require(Path("/var/service/greetd").resolve(strict=True) == SERVICE, "unexpected greeter service")
    require((SERVICE / "supervise/stat").read_text().strip() == "run", "the greeter is not settled")
    pid = int((SERVICE / "supervise/pid").read_text())
    require(pid > 1 and os.readlink(f"/proc/{pid}/exe") == str(STOCK), "the stock greeter is not running")
    session = loginctl("show-seat", "seat0", "-p", "Sessions", "--value")
    require(session.isdecimal(), "seat 0 does not have exactly one session")
    fields = [arg for name in sorted(GREETER) for arg in ("-p", name.split("=")[0])]
    require(set(loginctl("show-session", session, *fields).splitlines()) == GREETER, "seat 0 is not at the idle greeter")
    require(Path("/sys/class/tty/tty0/active").read_text().strip() == "tty7", "tty7 is not active")
    for path in ("/tmp/.X11-unix/X77", "/tmp/.X77-lock"):
        require(not os.path.lexists(path), "display :77 is in use")
    return pid, session


def recorded(installation, state):
    """Only names, owners and ids. Nothing inside the state directory is opened."""
    protected(BASE)
    protected(BASE / "state")
    for path, expected in ((BASE, installation), (BASE / "state", state)):
        require(stat.S_ISDIR(path.lstat().st_mode) and identity(path) == expected, f"not the recorded {path}")
    require(stat.S_IMODE((BASE / "state").lstat().st_mode) == 0o700, "unexpected state permissions")
    for line in Path("/proc/self/mountinfo").read_text().splitlines():
        point = line.split()[4]
        require(point != str(BASE) and not point.startswith(f"{BASE}/"), f"mounted at {point}")


def unused():
    """No process may still run from the installation or hold part of it open."""
    ids = {identity(BASE), identity(BASE / "state"), *(identity(BASE / name) for name in os.listdir(BASE))}

    def inspect(link):
        try:
            target = os.readlink(link)
            info = os.stat(link)
        except (FileNotFoundError, ProcessLookupError):
            # It exited, or has no executable, like a kernel thread. A deleted target keeps its path.
            info = None
            try:
                target = os.readlink(link)
            except (FileNotFoundError, ProcessLookupError):
                return
        # A sandbox can show another path for the same file.
        inside = target == str(BASE) or target.startswith((f"{BASE}/", f"{BASE} "))
        require(not inside and (info is None or (info.st_dev, info.st_ino) not in ids),
                f"process {link.split('/')[2]} still uses the installation")

    for pid in filter(str.isdecimal, os.listdir("/proc")):
        for name in ("exe", "cwd", "root"):
            inspect(f"/proc/{pid}/{name}")
        try:
            handles = os.listdir(f"/proc/{pid}/fd")
        except (FileNotFoundError, ProcessLookupError):
            continue
        for handle in handles:
            inspect(f"/proc/{pid}/fd/{handle}")


def check(installation, state):
    require(os.getuid() == os.geteuid() == 0, "administrator authorization required")
    greeter = stock_greeter()
    recorded(installation, state)
    unused()
    require(stock_greeter() == greeter, "the login changed during the check")
    return greeter


def sync(directory):
    handle = os.open(directory, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    try:
        os.fsync(handle)
    finally:
        os.close(handle)


def archive_for(installation):
    # The archived directory keeps its inode, so another installation cannot need the same name.
    return BASE.parent / ".sophia-assistant-retired-{}-{}".format(*installation)


def retire(installation, state, move=False):
    archive = archive_for(installation)
    require(not os.path.lexists(archive), f"already present: {archive}")
    greeter = check(installation, state)
    if not move:
        return archive
    archive.mkdir(mode=0o700)
    try:
        protected(archive)
        require(check(installation, state) == greeter, "the login changed before the move")
        os.rename(BASE, archive / BASE.name)
    except BaseException:
        # Only an empty directory made above can be removed here.
        try:
            archive.rmdir()
        except OSError:
            pass
        raise
    sync(archive)
    sync(BASE.parent)
    moved = archive / BASE.name
    require(not os.path.lexists(BASE) and (identity(moved), identity(moved / "state")) == (installation, state),
            f"moved, but the result is unconfirmed. Leave {archive} alone")
    return archive


def main():
    def pair(text):
        device, inode = text.split(":")
        return int(device), int(inode)

    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--installation", type=pair, required=True, metavar="DEVICE:INODE")
    parser.add_argument("--state", type=pair, required=True, metavar="DEVICE:INODE")
    parser.add_argument("--move", action="store_true", help="retire the installation after both checks pass")
    args = parser.parse_args()
    try:
        archive = retire(args.installation, args.state, args.move)
    except (Refused, OSError, ValueError, subprocess.SubprocessError) as error:
        where = "" if os.path.lexists(BASE) else f" {BASE} is absent. Look for its archive before anything else."
        raise SystemExit(f"Refused: {error}.{where}") from None
    print(f"{'Retired intact under' if args.move else 'Ready. Nothing changed. Would retire to'} {archive}")


if __name__ == "__main__":
    main()
