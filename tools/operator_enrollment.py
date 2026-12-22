#!/usr/bin/python3 -IS
"""Lasting local enrollment of agent clients for the disposable desktop.

Enrolling makes keys and an empty store. The console must approve each
role's first request and every later action. Confined agents have no access
to ROOT. Other programs running as its owner are trusted.
"""
import argparse
import base64
import contextlib
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import socket
import stat
import struct
import subprocess
import sys
import tempfile
import time

ROLES = {"inspect": 5, "driver": 4, "capture": 6}
NAME = re.compile(r"[a-z][a-z0-9-]{0,31}")
RECORD_LIMIT = 4096


def _private(path):
    """A real directory of this user, never a link to one."""
    info = os.lstat(path)
    if not stat.S_ISDIR(info.st_mode) or stat.S_IMODE(info.st_mode) != 0o700 or info.st_uid != os.getuid():
        raise ValueError(f"not private to this user: {path}")
    return path


def _check_file(fd, path):
    info = os.fstat(fd)
    if not stat.S_ISREG(info.st_mode) or stat.S_IMODE(info.st_mode) != 0o600 \
            or info.st_uid != os.getuid() or info.st_nlink != 1:
        raise ValueError(f"not private to this user: {path}")


def _sync(directory):
    fd = os.open(directory, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


@contextlib.contextmanager
def _locked(path, busy):
    """The lock stays with the inode, so check that the name still leads to it."""
    fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC, 0o600)
    with open(fd, "rb+") as lock:
        _check_file(fd, path)
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            if not os.path.samestat(os.fstat(fd), os.lstat(path)):
                raise BlockingIOError
        except (BlockingIOError, FileNotFoundError):
            raise ValueError(busy) from None
        yield lock


def _root(path):
    return _private(Path(path).absolute())


def _directory(root, name):
    if not NAME.fullmatch(name):
        raise ValueError(f"invalid client name: {name!r}")
    if not (root / name).is_dir():
        raise ValueError(f"no such client: {name}")
    return _private(root / name)


def fingerprint(line):
    kind, blob = line.split(" ")
    if kind != "ssh-ed25519":
        raise ValueError("not an Ed25519 key")
    blob = base64.b64decode(blob, validate=True)
    if len(blob) != 51 or not blob.startswith(b"\0\0\0\x0bssh-ed25519\0\0\0\x20"):
        raise ValueError("not an Ed25519 key")
    digest = hashlib.sha256(blob).digest()
    return "SHA256:" + base64.b64encode(digest).decode().rstrip("=")


class Client:
    def __init__(self, path):
        self.path = path
        record = path / "client.json"
        with open(os.open(record, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC), "rb") as file:
            _check_file(file.fileno(), record)
            data = file.read(RECORD_LIMIT + 1)
        try:
            if len(data) > RECORD_LIMIT:
                raise ValueError("too large")
            data = json.loads(data)
            if set(data) != {"version", "authority", "expires_unix", "keys"} \
                    or type(data["version"]) is not int or data["version"] != 1:
                raise ValueError("unknown fields")
            self.authority, self.expires_unix, keys = data["authority"], data["expires_unix"], data["keys"]
            # Rust reads both numbers as u64, and principals are 100 times larger.
            if type(self.authority) is not int or not 1 <= self.authority < 1 << 56 \
                    or type(self.expires_unix) is not int or not 0 < self.expires_unix < 1 << 40 \
                    or type(keys) is not list or len(keys) != len(ROLES) or len(set(keys)) != len(keys):
                raise ValueError("invalid values")
            self.roles = {role: {"principal": self.authority * 100 + n, "namespace": namespace,
                                 "key": key, "fingerprint": fingerprint(key)}
                          for n, ((role, namespace), key) in enumerate(zip(ROLES.items(), keys), 1)}
        except (ValueError, TypeError, AttributeError, KeyError, RecursionError) as error:
            raise ValueError(f"invalid client record: {record}: {error}") from None

    @property
    def receipt(self):
        return self.path / f"receipts/disposable-1-{self.authority}/receipt"

    @property
    def binds(self):
        """In place of the launcher's empty /custody."""
        return ["--bind", str(self.path), "/custody",
                "--ro-bind", str(self.path / "keys"), "/custody/keys"]

    def read_state(self, console):
        """The launcher's first record, before any review."""
        def exact(size):
            data = b""
            while len(data) < size:
                part = console.recv(size - len(data))
                if not part:
                    raise ValueError("the launcher sent no stored state")
                data += part
            return data
        size, = struct.unpack("<I", exact(4))
        if not 0 < size <= RECORD_LIMIT:
            raise ValueError("invalid stored state size")
        state = exact(size)
        try:
            state = json.loads(state)
            roles, following = state.pop("roles"), state.pop("next_attempt")
            credentials = {role: facts.pop("credential") for role, facts in roles.items()}
        except (ValueError, TypeError, AttributeError, KeyError, RecursionError):
            raise ValueError("invalid stored state") from None
        pinned = {role: {k: v for k, v in facts.items() if k != "fingerprint"}
                  for role, facts in self.roles.items()}
        used = [c for c in credentials.values() if c is not None]
        expected = {"version": 1, "authority": self.authority, "expires_unix": self.expires_unix}
        if json.dumps([state, roles], sort_keys=True) != json.dumps([expected, pinned], sort_keys=True) \
                or type(following) is not int or not 0 < following < 2**64 \
                or any(type(c) is not int or not 0 < c < following for c in used) or len(set(used)) != len(used):
            raise ValueError("stored state differs from the enrolled client")
        return {"next_attempt": following, "credentials": credentials}


@contextlib.contextmanager
def client(root, name):
    """Hold for the whole launch. Another launch or a revocation is refused."""
    path = _directory(_root(root), name)
    with _locked(path / "lock", f"client is in use: {name}"):
        found = Client(path)
        if found.expires_unix <= time.time():
            raise ValueError(f"enrollment has expired: {name}")
        yield found


def _run(trial, custody, *verb):
    """One launcher verb in a private namespace that sees only this client."""
    trial = Path(trial).resolve(strict=True)
    ours, child = socket.socketpair()
    with ours, child:
        return subprocess.run(
            ["timeout", "-k", "3s", "20s", "bwrap", "--die-with-parent", "--unshare-user", "--unshare-all",
             "--uid", "0", "--gid", "0", "--ro-bind", "/usr", "/usr", "--ro-bind-try", "/nix/store", "/nix/store",
             "--ro-bind", "/etc/ld.so.cache", "/etc/ld.so.cache",
             "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib64", "/lib64", "--symlink", "usr/bin", "/bin",
             "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/tmp", "--bind", custody, "/custody",
             "--ro-bind", trial, "/build/trial", "--chdir", "/tmp", "--clearenv", "/build/trial", *verb],
            stdin=child, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, check=False)


def enroll(root, name, trial, days):
    if not NAME.fullmatch(name) or not 1 <= days <= 90:
        raise ValueError("a name is a-z, 0-9 and -, and enrollment lasts 1 to 90 days")
    root = Path(root).absolute()
    root.mkdir(mode=0o700, exist_ok=True)
    root = _root(root)
    with _locked(root / ".counter", "another enrollment is running") as counter:
        if os.path.lexists(root / name):
            raise ValueError(f"client already exists: {name}")
        # Save the number before use. A failed enrollment never gives it back.
        authority = int(counter.read() or 0) + 1
        # A lost or older counter must not repeat a number that has a store.
        used = [int(p.name.rsplit("-", 1)[1]) for p in root.rglob("receipts/disposable-1-*")]
        if authority <= max(used, default=0):
            raise ValueError(f"{root / '.counter'} is missing or out of date; authority {max(used)} was already used")
        counter.seek(0)
        counter.write(str(authority).encode())
        counter.flush()
        os.fsync(counter.fileno())
        _sync(root)
        staged = root / f".new-{authority}"
        staged.mkdir(mode=0o700)
        try:
            done = _run(trial, staged, "enroll", str(authority), str(int(time.time()) + days * 86400))
            if done.returncode:
                raise ValueError(f"enrollment failed: {done.stderr.decode(errors='replace').strip()}")
            found = Client(staged)
            if found.authority != authority:
                raise ValueError("enrollment returned another authority")
            os.rename(staged, root / name)
            _sync(root)
        except BaseException:
            shutil.rmtree(staged, ignore_errors=True)
            raise
        found.path = root / name
        return found


def revoke(root, name, trial):
    """Returns what could not be done. A damaged or disabled client loses its
    keys and its name all the same. Repeat after an interruption."""
    root = _root(root)
    path = _directory(root, name)
    busy = f"client is in use: {name}"

    def check_idle():
        # A launcher that outlived its caller still holds the receipt.
        for receipt in path.glob("receipts/disposable-1-*/receipt"):
            with _locked(receipt, busy):
                pass

    with _locked(path / "lock", busy):
        check_idle()
        notes = []
        done = _run(trial, path, "revoke")
        if done.returncode:
            # It may have taken the receipt since. Then nothing is removed.
            check_idle()
            notes.append("its store could not record this")
        keys = path / "keys"
        for role in ROLES if os.path.lexists(keys) else ():
            _private(keys)
            if not os.path.lexists(keys / role):
                continue
            identity = _private(keys / role) / "identity"
            if os.path.lexists(identity):
                if os.lstat(identity).st_nlink != 1:
                    notes.append(f"another hard link to its {role} key exists")
                identity.unlink()
            _sync(keys / role)
        revoked = root / ".revoked"
        revoked.mkdir(mode=0o700, exist_ok=True)
        # Replacing a new empty directory cannot collide with an earlier one.
        os.rename(path, tempfile.mkdtemp(prefix=f"{name}-", dir=_private(revoked)))
        _sync(revoked)
        _sync(root)
        return notes


def show(root):
    root = _root(root)
    for path in sorted(p for p in root.iterdir() if NAME.fullmatch(p.name)):
        try:
            found = Client(_private(path))
            # Only a clean end leaves a receipt. A running client has none either.
            state = "expired" if found.expires_unix <= time.time() else \
                "ready" if found.receipt.stat().st_size == 32 else "running or disabled"
        except (OSError, ValueError) as error:
            print(f"{path.name}: damaged ({error})")
            continue
        print(f"{path.name}: {state}, authority {found.authority}, expires {time.ctime(found.expires_unix)}")
        for role, facts in found.roles.items():
            print(f"  {role}: principal {facts['principal']}, {facts['fingerprint']}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--root", required=True, type=Path)
    verbs = parser.add_subparsers(dest="verb", required=True)
    for verb in ("enroll", "revoke"):
        command = verbs.add_parser(verb)
        command.add_argument("name")
        command.add_argument("--trial", required=True, type=Path, help="sophia-operator-trial executable")
        if verb == "enroll":
            command.add_argument("--days", type=int, default=30)
    verbs.add_parser("list")
    args = parser.parse_args()
    try:
        if args.verb == "enroll":
            found = enroll(args.root, args.name, args.trial, args.days)
            print(f"enrolled {args.name} as authority {found.authority}; nothing is approved yet")
        elif args.verb == "revoke":
            notes = revoke(args.root, args.name, args.trial)
            print("; ".join([f"revoked {args.name}, keys removed", *notes]))
        else:
            show(args.root)
    except (OSError, ValueError) as error:
        sys.exit(f"operator enrollment: {error}")


if __name__ == "__main__":
    main()
