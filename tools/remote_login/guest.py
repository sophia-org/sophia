"""Provision an ephemeral X11 login in the diskless guest. No host device or credential."""
import base64
import fcntl
import hashlib
import json
import os
from pathlib import Path
import signal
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
SHORT_LEASE = 6000
WITNESS = "/usr/bin/remote-witness"
AGENT = BASE / "sophia-remote-agent"


def key(path, **user):
    subprocess.run(["/usr/bin/ssh-keygen", "-q", "-t", "ed25519", "-f", path, "-N", ""],
                   check=True, **user)
    return base64.b64decode(Path(str(path) + ".pub").read_text().split()[1])


def provision(pair, lifetime):
    os.umask(0o077)
    STATE.mkdir()
    os.chdir(STATE)
    for name in ("policies", "receipts", "receipts/revoked"):
        os.mkdir(name)
    Path("account").write_text("fixture\n")
    keyboard, = [entry.name for entry in Path("/sys/class/input").glob("event*")
                 if "AT Translated" in (entry / "device/name").read_text()]
    os.symlink("/dev/input/" + keyboard, "keyboard")
    pin = hashlib.sha256(key(STATE / "host")).digest()
    device = key(KEY, **DEVICE)[-32:]
    relay = Path("/usr/bin/sophia-relay")
    Path("relay").write_text(json.dumps(dict(
        version=1, uid=1002, gid=1002, program=str(relay),
        sha256=list(hashlib.sha256(relay.read_bytes()).digest()),
        device_key=list(device), host_key_sha256=list(pin))))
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
    expiry = int(time.time()) + lifetime
    profile = dict(version=1, user="fixture", uid=1000, gid=1000, owner=1000, authority=9,
                   args=args, environment=list(env.items()), device=71,
                   expires_unix=expiry, lease_ms=LEASE)
    agent_args = []
    if pair:
        os.mkdir("agent")
        public = subprocess.check_output([BASE / "sophia-assistant-signer", "--provision"],
                                         cwd="agent", timeout=3)
        agent = base64.b64decode(public.split()[1])[-32:]
        profile.update(version=2, agent=dict(
            id=19, app=77, namespace=2, audience=9, key=list(agent),
            sha256=list(hashlib.sha256(AGENT.read_bytes()).digest())))
        # Give the guest reader its own public pins in the read-only /usr.
        pins = Path("/usr/share/sophia-guest-agent.json")
        pins.write_text(json.dumps(dict(device=list(device), host=list(pin),
                                        agent=list(agent), expires=expiry)))
        pins.chmod(0o444)
        agent_args = ["19", agent.hex(), "77", "2", "9"]
    Path("profile").write_text(json.dumps(profile))
    return pin.hex(), str(expiry), agent_args


def start(*, enabled=True):
    pid = os.fork()
    if pid == 0:
        os.setsid()
        fd = os.open("/dev/tty8", os.O_RDWR)
        fcntl.ioctl(fd, termios.TIOCSCTTY, 0)
        for target in range(3):
            os.dup2(fd, target)
        os.execve(BASE / "manager", ["manager"], {})
    # A refused manager hangs up its tty before we can read the echo flag.
    fd = os.open("/dev/tty8", os.O_RDONLY | os.O_NOCTTY) if enabled else None
    try:
        for _ in range(300):
            done, status = os.waitpid(pid, os.WNOHANG)
            if done:
                assert not enabled and os.waitstatus_to_exitcode(status) == 1
                assert not Path("unfinished").exists()
                return
            if fd is not None and not termios.tcgetattr(fd)[3] & termios.ECHO:
                return pid
            time.sleep(.01)
        raise RuntimeError("no login prompt" if enabled else "disabled login did not exit")
    finally:
        if fd is not None:
            os.close(fd)


def fixture(binary):
    """Find the one process executing this fixture in the desktop account."""
    names = []
    for process in Path("/proc").glob("[0-9]*"):
        try:
            if os.path.samefile(process / "exe", binary):
                assert "\nUid:\t1000\t1000\t1000\t1000\n" in (process / "status").read_text()
                names.append(process)
        except (FileNotFoundError, ProcessLookupError):
            pass  # A kernel thread or a process that has just exited.
    process, = names
    return process


def witness():
    return (fixture(WITNESS) / "comm").read_text().strip()


def revoke(role):
    """Retire the active public key while keeping the policy and device live."""
    if role == "device":
        key = json.loads(Path("relay").read_text())["device_key"]
    else:
        key = json.loads(Path("profile").read_text())["agent"]["key"]
    subprocess.run([BASE / "sophia-remote-login", "--revoke-" + role], check=True, timeout=2)
    marker, = Path("receipts/revoked").iterdir()
    assert marker.name == hashlib.sha256(bytes(key)).hexdigest()
    assert marker.is_file() and marker.stat().st_uid == 0 and marker.stat().st_mode & 0o777 == 0o600


def until(process, step):
    end = time.monotonic() + 2
    while (process / "comm").read_text().strip() != step:
        assert time.monotonic() < end, step
        time.sleep(.01)


def delegate(cmd, wire, agent_args, case, lease):
    verifier, ui = socket.socketpair()
    with ui, wire:
        device = subprocess.Popen(cmd + [str(lease), str(ui.fileno()), *agent_args],
                                  stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                  pass_fds=(wire.fileno(), ui.fileno()), **DEVICE)
    with verifier:
        verifier.settimeout(13)
        prompt = verifier.recv(33, socket.MSG_WAITALL)
        assert len(prompt) == 33 and prompt[:1] == b"P" and any(prompt[1:])
        agent = fixture(AGENT)
        window = fixture(WITNESS)
        assert witness() == "witness-0" and device.poll() is None
        print("remote_test=prompt")
        answer = b"sophialock"
        verifier.sendall(prompt[1:] + struct.pack("<H", len(answer)) + answer)
    # The agent can observe the order only from newer frames on its F stream.
    colors = sorted(range(1, 5), key=lambda _: os.urandom(8))
    for index, color in enumerate([0, *colors, 0]):
        if index:
            os.kill(int(window.name), signal.SIGRTMIN + color)
        until(agent, "frame-" + str(color))
        assert witness() == "witness-" + str(color) and device.poll() is None
        print("remote_test=paint", index)
        time.sleep(.2)
    print("remote_test=watching")
    if case in ("agent-loss", "human-loss", "revoke"):
        time.sleep(.6)
    if case == "agent-loss":
        os.kill(int(agent.name), signal.SIGKILL)
    elif case == "human-loss":
        device.kill()
    elif case == "revoke":
        assert device.poll() is None and (agent / "comm").read_text().strip() == "frame-0"
        revoke("agent")
    assert device.wait(timeout=8 if case == "expiry" else 3) == (-signal.SIGKILL if case == "human-loss" else 1)
    if case != "agent-loss":
        until(agent, "frame-closed")
    print("remote_test=closed")
    assert witness() == "witness-0"
    print("remote_test=withdrawn")


def active_outputs():
    return sum((p / "status").read_text().strip() == "connected" and
               (p / "enabled").read_text().strip() == "enabled"
               for p in Path("/sys/class/drm").glob("card*-*") if (p / "status").is_file())


def admission(cmd, wire, case, lease):
    verifier, ui = socket.socketpair()
    frames, out = socket.socketpair()
    events, inp = socket.socketpair()
    with ui, out, inp, wire:
        device = subprocess.Popen(cmd + [str(lease), str(ui.fileno())],
                                  stdin=out, stdout=inp, pass_fds=(wire.fileno(), ui.fileno()),
                                  **DEVICE)
    with verifier, frames, events:
        verifier.settimeout(13)
        prompt = verifier.recv(33, socket.MSG_WAITALL)
        assert len(prompt) == 33 and prompt[:1] == b"P" and any(prompt[1:])
        assert witness() == "witness-0" and device.poll() is None
        print("remote_test=prompt")
        if case == "cancel":
            verifier.settimeout(3)
            assert not verifier.recv(1) and device.wait(timeout=2) == 1
            assert not frames.recv(1) and not events.recv(1)
            print("remote_test=closed")
            assert witness() == "witness-0"
        else:
            # The same public test account as the local lock fixture.
            answer = b"sophialock"
            verifier.sendall(prompt[1:] + struct.pack("<H", len(answer)) + answer)
            peer = "/usr/bin/remote-probe-rust" if case == "expiry" else "/usr/bin/remote-probe"
            kind = "drag" if case == "drag" else "witness"
            mode = "locked-drag" if case == "drag" else "locked-login"
            probe = subprocess.Popen([peer, mode], stdin=frames,
                                     stdout=events, stderr=subprocess.PIPE, text=True, **DEVICE)
            with probe:
                for line in probe.stderr:
                    if line == "remote_test=held\n":
                        assert witness() == kind + "-3" and device.poll() is None
                        if case == "attach":
                            assert active_outputs() == 1
                    print(line, end="")
                    if line == "remote_test=held\n" and case in ("human-loss", "revoke"):
                        time.sleep(.6)
                        assert witness() == "witness-3" and device.poll() is None
                        if case == "revoke":
                            revoke("device")
                        else:
                            # The kill also ends the peer's sockets. Only the
                            # witness and scanout show Session's withdrawal.
                            device.kill()
            assert probe.returncode == 0
            print("remote_test=closed")
            # The owed release must arrive before the host sends the rest of
            # the password, since unlocking also resets application input.
            deadline = time.monotonic() + .5
            while witness() == kind + "-3" and time.monotonic() < deadline:
                time.sleep(.01)
            assert witness() == kind + "-4"
            assert device.wait(timeout=2) == (-signal.SIGKILL if case == "human-loss" else 0)
            if case == "attach":
                deadline = time.monotonic() + 3
                while active_outputs() != 2:
                    assert time.monotonic() < deadline, "second head did not appear"
                    time.sleep(.025)
                print("remote_test=two-enabled")
            if case == "vt":
                active = Path("/sys/class/tty/tty0/active")
                deadline = time.monotonic() + 3
                while active.read_text().strip() != "tty1":
                    assert time.monotonic() < deadline, "no VT switch"
                    time.sleep(.01)
                # A blank destination console makes exposed pixels visible on return.
                with open("/dev/tty1", "wb", buffering=0) as console:
                    console.write(b"\x1b[?25l\x1b[2J\x1b[H")
                assert witness() == "witness-4"
                print("remote_test=released-away")
                time.sleep(.65)
                assert witness() == "witness-4"
                subprocess.run(["/usr/bin/chvt", "8"], timeout=3, check=True)
                assert active.read_text().strip() == "tty8" and witness() == "witness-4"
                print("remote_test=back")
    print("remote_test=withdrawn")


def login(case, pin, expiry, agent_args):
    # Each login approves its own lease. The enrollment holds none.
    lease = SHORT_LEASE if agent_args or case == "expiry" else LEASE
    profile = json.loads(Path("profile").read_text())
    Path("profile").write_text(json.dumps(profile | dict(lease_ms=lease)))
    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind("transport")
        listener.listen(1)
        listener.settimeout(12)
        pid = start()
        print("remote_test=account", case)
        wire = listener.accept()[0]
    os.unlink("transport")
    print("remote_test=accepted", case)
    mode = "enroll" if case == "enroll" else "delegate" if agent_args else "admit"
    cmd = ["/usr/bin/sophia-device", mode, KEY, pin, "71", expiry, str(wire.fileno())]
    if case == "enroll":
        with wire:
            subprocess.run(cmd, pass_fds=(wire.fileno(),), timeout=12, check=True, **DEVICE)
        print("remote_test=enrolled")
    elif agent_args:
        delegate(cmd, wire, agent_args, case, lease)
    else:
        admission(cmd, wire, case, lease)
    # The bounded desktop exits through its own shutdown and PAM teardown.
    status = os.waitpid(pid, 0)[1]
    assert os.waitstatus_to_exitcode(status) == 0 and not Path("unfinished").exists()
    print("remote_test=logout", case)


if __name__ == "__main__":
    assert os.getppid() == 1 and "rdinit=/usr/bin/remote-init" in Path("/proc/cmdline").read_text()
    flags = Path("/proc/cmdline").read_text().split()
    pair = "sophia.pair=1" in flags
    expire = "sophia.credential=1" in flags
    registration = provision(pair, 45 if expire else 1800)
    policy = Path("remote.kdl")
    start(enabled=False)
    assert not Path("started").exists()
    if expire:
        operations = ("enroll",)
    elif "sophia.vt=1" in flags:
        operations = ("enroll", "vt")
    elif "sophia.attach=1" in flags:
        operations = ("enroll", "drag", "attach")
    elif pair:
        operations = ("enroll", "delegate", "human-loss", "agent-loss", "expiry", "revoke")
    else:
        operations = ("enroll", "cancel", "admit", "expiry", "human-loss", "revoke")
    policy.write_text("schema 1\nremote-access enabled=#true\n")
    for operation in operations:
        login(operation, *registration)
        if operation in ("enroll", "revoke"):
            policy.write_text("schema 1\nremote-access enabled=#false\n")
            start(enabled=False)
            policy.write_text("schema 1\nremote-access enabled=#true\n")
        if operation == "revoke":
            start(enabled=False)
            print("remote_test=retired")
    if expire:
        # Same enrolled profile, policy and clock. Only time changes.
        expiry = int(registration[1])
        subprocess.run([BASE / "sophia-remote-login", "--check-enabled", str(os.getpid())],
                       check=True, timeout=2)
        assert time.time() < expiry
        while time.time() < expiry:
            time.sleep(.05)
        start(enabled=False)
        print("remote_test=credential-expired")
    print("remote_test=complete")
