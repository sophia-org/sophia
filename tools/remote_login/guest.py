"""Provision an ephemeral X11 login in the diskless guest. No host device or credential."""
import base64
import fcntl
import hashlib
import json
import os
from pathlib import Path
import socket
import struct
import subprocess
import termios
import time

BASE = Path("/opt/sophia-remote-login")
STATE = BASE / "state"
KEY = "/home/device/key"
DEVICE = dict(user=1001, group=1001, extra_groups=[], cwd="/home/device",
              env={"PATH": "/usr/bin", "HOME": "/home/device"})
LEASE = 20000
WITNESS = "/usr/bin/remote-witness"


def key(path, **user):
    subprocess.run(["/usr/bin/ssh-keygen", "-q", "-t", "ed25519", "-f", path, "-N", ""],
                   check=True, **user)
    return base64.b64decode(Path(str(path) + ".pub").read_text().split()[1])


def provision():
    os.umask(0o077)
    STATE.mkdir()
    os.chdir(STATE)
    for name in ("policies", "receipts"):
        os.mkdir(name)
    Path("account").write_text("fixture\n")
    keyboard, = [entry.name for entry in Path("/sys/class/input").glob("event*")
                 if "AT Translated" in (entry / "device/name").read_text()]
    os.symlink("/dev/input/" + keyboard, "keyboard")
    pin = hashlib.sha256(key(STATE / "host")).digest()
    relay = Path("/usr/bin/sophia-relay")
    Path("relay").write_text(json.dumps(dict(
        version=1, uid=1002, gid=1002, program=str(relay),
        sha256=list(hashlib.sha256(relay.read_bytes()).digest()),
        device_key=list(key(KEY, **DEVICE)[-32:]), host_key_sha256=list(pin))))
    env = dict(HOME="/home/fixture", PATH="/usr/bin:/bin", LANG="C",
               XDG_RUNTIME_DIR="/run/user/1000", SOPHIA_RUN_REAL_ATOMIC_SCANOUT_SMOKE="1")
    args = [
        "--session-mode=normal", "--display=:89", "--native-scanout", "--input-seat=seat0",
        "--namespace-profile=confined", "--desktop-profile=" + str(BASE / "desktop.kdl"),
        "--wm-interface=sophia_wm_v1", "--wm-transport=9p2000.L",
        "--wm-process=/usr/bin/sophia-qemu-generic-wm", "--factotum-agent=/usr/bin/sophia-factotum",
        "--factotum-pam-helper=/usr/bin/sophia-factotum-pam",
        "--session-app=witness=" + WITNESS, "--session-start=witness",
        "--max-runtime-ms=14000",
    ]
    expiry = int(time.time()) + 1800
    Path("profile").write_text(json.dumps(dict(
        version=1, user="fixture", uid=1000, gid=1000, owner=1000, authority=9, args=args,
        environment=list(env.items()), device=71, expires_unix=expiry, lease_ms=LEASE)))
    return pin.hex(), str(expiry)


def start():
    pid = os.fork()
    if pid == 0:
        os.setsid()
        fd = os.open("/dev/tty8", os.O_RDWR)
        fcntl.ioctl(fd, termios.TIOCSCTTY, 0)
        for target in range(3):
            os.dup2(fd, target)
        os.execve(BASE / "manager", ["manager"], {})
    fd = os.open("/dev/tty8", os.O_RDONLY | os.O_NOCTTY)
    try:
        for _ in range(300):
            if not termios.tcgetattr(fd)[3] & termios.ECHO:
                return pid
            assert not os.waitpid(pid, os.WNOHANG)[0]
            time.sleep(.01)
        raise RuntimeError("no login prompt")
    finally:
        os.close(fd)


def witness():
    """Read the step from the one process that runs the fixture's witness."""
    names = []
    for process in Path("/proc").glob("[0-9]*"):
        try:
            if os.path.samefile(process / "exe", WITNESS):
                assert "\nUid:\t1000\t1000\t1000\t1000\n" in (process / "status").read_text()
                names.append((process / "comm").read_text().strip())
        except (FileNotFoundError, ProcessLookupError):
            pass  # A kernel thread or a process that has just exited.
    name, = names
    return name


def admission(cmd, wire, cancel):
    verifier, ui = socket.socketpair()
    frames, out = socket.socketpair()
    events, inp = socket.socketpair()
    with ui, out, inp, wire:
        device = subprocess.Popen(cmd + [str(LEASE), str(ui.fileno())],
                                  stdin=out, stdout=inp, pass_fds=(wire.fileno(), ui.fileno()),
                                  **DEVICE)
    with verifier, frames, events:
        verifier.settimeout(13)
        prompt = verifier.recv(33, socket.MSG_WAITALL)
        assert len(prompt) == 33 and prompt[:1] == b"P" and any(prompt[1:])
        assert witness() == "witness-0" and device.poll() is None
        print("remote_test=prompt")
        if cancel:
            verifier.settimeout(3)
            assert not verifier.recv(1) and device.wait(timeout=2) == 1
            assert not frames.recv(1) and not events.recv(1)
            print("remote_test=closed")
            assert witness() == "witness-0"
        else:
            # The same public test account as the local lock fixture.
            answer = b"sophialock"
            verifier.sendall(prompt[1:] + struct.pack("<H", len(answer)) + answer)
            probe = subprocess.Popen(["/usr/bin/remote-probe", "locked-login"], stdin=frames,
                                     stdout=events, stderr=subprocess.PIPE, text=True, **DEVICE)
            with probe:
                for line in probe.stderr:
                    if line == "remote_test=held\n":
                        assert witness() == "witness-3" and device.poll() is None
                    print(line, end="")
            assert probe.returncode == 0
            print("remote_test=closed")
            # The owed release must arrive before the host sends the rest of
            # the password, since unlocking also resets application input.
            deadline = time.monotonic() + .5
            while witness() == "witness-3" and time.monotonic() < deadline:
                time.sleep(.01)
            assert witness() == "witness-4"
            assert device.wait(timeout=2) == 0
    print("remote_test=withdrawn")


def login(case, pin, expiry):
    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind("transport")
        listener.listen(1)
        listener.settimeout(12)
        pid = start()
        print("remote_test=account", case)
        wire = listener.accept()[0]
    os.unlink("transport")
    print("remote_test=accepted", case)
    mode = "enroll" if case == "enroll" else "admit"
    cmd = ["/usr/bin/sophia-device", mode, KEY, pin, "71", expiry, str(wire.fileno())]
    if case == "enroll":
        with wire:
            subprocess.run(cmd, pass_fds=(wire.fileno(),), timeout=12, check=True, **DEVICE)
        print("remote_test=enrolled")
    else:
        admission(cmd, wire, case == "cancel")
    # The bounded desktop exits through its own shutdown and PAM teardown.
    status = os.waitpid(pid, 0)[1]
    assert os.waitstatus_to_exitcode(status) == 0 and not Path("unfinished").exists()
    print("remote_test=logout", case)


if __name__ == "__main__":
    assert os.getppid() == 1 and "rdinit=/usr/bin/remote-init" in Path("/proc/cmdline").read_text()
    registration = provision()
    for operation in ("enroll", "cancel", "admit"):
        login(operation, *registration)
    print("remote_test=complete")
