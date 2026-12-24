"""Provision an ephemeral X11 login in the diskless guest. No host device or credential."""
import base64
import fcntl
import hashlib
import json
import os
from pathlib import Path
import signal
import socket
import select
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


def start(*, enabled=True, unfinished=False):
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
                assert Path("unfinished").exists() == unfinished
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


def verify(verifier, device, cancel=False):
    """The device account owns a separate, single-use terminal in the guest."""
    master, slave = os.openpty()
    before = termios.tcgetattr(slave)
    try:
        with verifier:
            prompt = subprocess.Popen(
                ["/usr/bin/sophia-prompt", str(verifier.fileno())], pass_fds=(verifier.fileno(),),
                stdin=subprocess.DEVNULL, stdout=slave, start_new_session=True,
                preexec_fn=lambda: fcntl.ioctl(1, termios.TIOCSCTTY, 0), **DEVICE)
        text = b""
        while not text.endswith(b"Enter alone cancels): "):
            assert len(text) < 256 and select.select([master], [], [], 13)[0]
            text += os.read(master, 256)
        assert not termios.tcgetattr(slave)[3] & termios.ECHO
        assert witness() == "witness-0" and device.poll() is None
        print("remote_test=prompt")
        if not cancel:
            # Public guest fixture, also used by the local lock.
            os.write(master, b"sophialock\n")
        assert prompt.wait(timeout=3) == int(cancel)
        assert termios.tcgetattr(slave) == before
        assert select.select([master], [], [], 1)[0]
        status = os.read(master, 512)
        assert b"sophialock" not in status
        assert (b"Cancelled." if cancel else b"Sent for checking.") in status
    finally:
        os.close(slave)
        os.close(master)


def await_observer(case, stage, port="/dev/ttyS0"):
    # Each case occurs once per boot. The serial console is separate from tty8.
    fd = os.open(port, os.O_RDONLY | os.O_NOCTTY | os.O_NONBLOCK)
    try:
        modes = termios.tcgetattr(fd)
        modes[3] = (modes[3] | termios.ICANON) & ~termios.ECHO
        termios.tcsetattr(fd, termios.TCSANOW, modes)
        if select.select([fd], [], [], 0)[0]:
            print("remote_test=observer-premature")
            raise RuntimeError("premature acknowledgement")
        print("remote_test=" + stage, flush=True)
        if not select.select([fd], [], [], 2)[0]:
            print("remote_test=observer-timeout")
            raise RuntimeError("observer timeout")
        if os.read(fd, 64) != (case + "\n").encode():
            print("remote_test=observer-mismatch")
            raise RuntimeError("wrong acknowledgement")
    finally:
        os.close(fd)


def require_hold(device, peer=None, agent=None):
    try:
        assert device.poll() is None
        if agent is not None:
            assert witness() == "witness-0" and (agent / "comm").read_text().strip() == "frame-0"
        else:
            assert witness() == "witness-3" and peer.poll() is None
    except (OSError, AssertionError, ValueError):
        print("remote_test=observer-lost", flush=True)
        raise


def delegate(cmd, wire, agent_args, case, lease):
    verifier, ui = socket.socketpair()
    with ui, wire:
        device = subprocess.Popen(cmd + [str(lease), str(ui.fileno()), *agent_args],
                                  stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                  pass_fds=(wire.fileno(), ui.fileno()), **DEVICE)
    verify(verifier, device)
    agent = fixture(AGENT)
    window = fixture(WITNESS)
    # The agent can observe the order only from newer frames on its F stream.
    colors = sorted(range(1, 5), key=lambda _: os.urandom(8))
    for index, color in enumerate([0, *colors, 0]):
        if index:
            os.kill(int(window.name), signal.SIGRTMIN + color)
        until(agent, "frame-" + str(color))
        assert witness() == "witness-" + str(color) and device.poll() is None
        print("remote_test=paint", index)
        time.sleep(.2)
    if case in ("agent-loss", "human-loss", "revoke"):
        await_observer(case, "watching")
        require_hold(device, agent=agent)
        print("remote_test=removing")
    else:
        print("remote_test=watching")
    if case == "agent-loss":
        os.kill(int(agent.name), signal.SIGKILL)
    elif case == "human-loss":
        device.kill()
    elif case == "revoke":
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


def peer_failure(line, device, probe, kind, streams):
    # Never forward arbitrary peer stderr, even on the private console.
    reason = line.strip().removeprefix("desktop_peer fail reason=")
    if reason not in ("changed_image", "changed_route", "withdrawn", "notice", "alpha",
                      "pixels_refused", "header_refused", "header_format", "transport",
                      "timeout", "refused", "result_refused", "lost-hold", "exit"):
        reason = "other"
    try:
        state = {kind + "-3": "held", kind + "-4": "released"}.get(witness(), "other")
    except (OSError, AssertionError, ValueError):
        state = "unknown"
    # Stream hangup is observable here. An open socket alone cannot prove
    # the Session grant was still live at the time of a scanout sample.
    poll = select.poll()
    for stream in streams:
        poll.register(stream, select.POLLRDHUP)
    print("remote_test=peer-failed", reason,
          "device-up" if device.poll() is None else "device-down",
          "peer-up" if probe.poll() is None else "peer-down", state,
          "hangup" if poll.poll(0) else "no-hangup", flush=True)
    raise RuntimeError("desktop peer failed")


def admission(cmd, wire, case, lease):
    verifier, ui = socket.socketpair()
    frames, out = socket.socketpair()
    events, inp = socket.socketpair()
    with ui, out, inp, wire:
        device = subprocess.Popen(cmd + [str(lease), str(ui.fileno())],
                                  stdin=out, stdout=inp, pass_fds=(wire.fileno(), ui.fileno()),
                                  **DEVICE)
    with frames, events:
        verify(verifier, device, case == "cancel")
        if case == "cancel":
            assert device.wait(timeout=2) == 1
            assert not frames.recv(1) and not events.recv(1)
            print("remote_test=closed")
            assert witness() == "witness-0"
        else:
            peer = "/usr/bin/remote-probe-rust" if case == "expiry" else "/usr/bin/remote-probe"
            kind = "drag" if case == "drag" else "witness"
            mode = "locked-drag" if case == "drag" else "locked-login"
            probe = subprocess.Popen([peer, mode], stdin=frames,
                                     stdout=events, stderr=subprocess.PIPE, text=True, **DEVICE)
            with probe:
                for line in probe.stderr:
                    if line in ("remote_test=color 0\n", "remote_test=color 1\n",
                                "remote_test=color 2\n", "remote_test=color 3\n"):
                        print(line, end="", flush=True)
                        continue
                    if line != "remote_test=held\n":
                        peer_failure(line, device, probe, kind, (frames, events))
                    if witness() != kind + "-3" or device.poll() is not None:
                        peer_failure("lost-hold", device, probe, kind, (frames, events))
                    if case == "attach":
                        assert active_outputs() == 1
                    if case not in ("forced", "human-loss", "revoke"):
                        print(line, end="", flush=True)
                        continue
                    await_observer(case, "held")
                    require_hold(device, peer=probe)
                    if case == "forced":
                        active = Path("/sys/class/tty/tty0/active")
                        assert active.read_text().strip() == "tty8"
                        print("remote_test=switching")
                        subprocess.run(["/usr/bin/chvt", "9"], timeout=3, check=True)
                        assert active.read_text().strip() == "tty9"
                        print("remote_test=away")
                    else:
                        print("remote_test=removing")
                        if case == "revoke":
                            revoke("device")
                        else:
                            # The kill also ends the peer's sockets. Only the
                            # witness and scanout show Session's withdrawal.
                            device.kill()
            if probe.returncode != 0:
                peer_failure("exit", device, probe, kind, (frames, events))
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
            if case == "forced":
                assert active.read_text().strip() == "tty9"
                print("remote_test=released-away")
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
    if case == "forced":
        assert os.waitstatus_to_exitcode(status) == 1 and Path("unfinished").is_file()
        print("remote_test=interrupted")
        return
    assert os.waitstatus_to_exitcode(status) == 0 and not Path("unfinished").exists()
    print("remote_test=logout", case)


def tty_modes():
    fd = os.open("/dev/tty8", os.O_RDONLY | os.O_NOCTTY)
    try:
        # KDGETMODE, KDGKBMODE and terminal settings.
        return (fcntl.ioctl(fd, 0x4B3B, bytes(4)), fcntl.ioctl(fd, 0x4B44, bytes(4)),
                termios.tcgetattr(fd))
    finally:
        os.close(fd)


def seat_check():
    os.umask(0o077)
    keyboard, = [entry.name for entry in Path("/sys/class/input").glob("event*")
                 if "AT Translated" in (entry / "device/name").read_text()]
    heads = sorted(entry.name.split("-", 1)[1] for entry in Path("/sys/class/drm").glob("card*-*")
                   if (entry / "status").read_text() == "connected\n")
    # The profile, never a missing connector, must be what leaves one head.
    assert heads == (["Virtual-1", "Virtual-2"] if "sophia.heads=1" in flags else ["Virtual-1"]), heads
    for case in ("key-motion", "drag-motion", "key-lock", "drag-lock", "key-expire",
                 "startup", "emergency", "short"):
        STATE.mkdir()
        os.chdir(STATE)
        Path("account").write_text("fixture\n")
        os.symlink("/dev/input/" + keyboard, "keyboard")
        # Missing case refuses startup after PAM. The emergency case stops at review.
        before = tty_modes()
        if case != "startup":
            Path("case").write_text("key-motion" if case in ("emergency", "short") else case)
        pid = start()
        print("remote_test=account", case)
        if case in ("startup", "emergency", "short"):
            if case != "startup":
                deadline = time.monotonic() + 12
                while not Path("enroll").exists():
                    assert time.monotonic() < deadline
                    time.sleep(.01)
                print("remote_test=enroll")
            assert os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]) == 1
            assert tty_modes() == before
            assert Path("started").exists() and Path("unfinished").exists()
            assert not Path("admit").exists() and not Path("active").exists()
            # A hold under one second is refused and Session names the reason.
            assert [e.name for e in Path(".").glob("why-*")] == ["why-hold-too-short"] or case != "short"
            start(enabled=False, unfinished=True)
            STATE.rename(BASE / case)
            print("remote_test=restored", case)
            continue
        kind, cause = case.split("-")
        for stage in ("enroll", "admit", "pending", "expired" if cause == "expire" else "cancelled"):
            deadline = time.monotonic() + (2 if stage == "cancelled" else 14)
            while not Path(stage).exists():
                if os.waitpid(pid, os.WNOHANG)[0]:
                    # Fixed names only. `unfinished` follows PAM and `started` the armed guard.
                    # Marks are kept, so this is the last stage really reached.
                    reached = [name for name in ("unfinished", "started", "supervisor", "session",
                                                 "enroll", "admit", "active", "pending") if Path(name).exists()]
                    print("remote_test=stopped-before-" + stage, "after-" + (reached[-1] if reached else "login"))
                    raise RuntimeError("test seat stopped")
                assert time.monotonic() < deadline, stage
                time.sleep(.005)
            if stage == "pending" and cause == "lock":
                continue
            if stage in ("enroll", "admit"):
                print("remote_test=" + stage)
                continue
            # The supervisor names the line Session sent. Exactly the expected one.
            assert stage == "pending" or sorted(e.name for e in Path(".").glob("saw-*")) == [
                "saw-" + dict(motion="interrupted", lock="locked", expire="expired")[cause]]
            if stage == "expired":
                print("remote_test=expired")
                break
            expected = kind + ("-held" if stage == "pending" else "-up")
            while witness() != expected:
                assert time.monotonic() < deadline, (stage, witness())
                time.sleep(.005)
            print("remote_test=" + stage)
        assert os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]) == 0
        assert tty_modes() == before
        assert Path("started").exists() and not Path("unfinished").exists()
        STATE.rename(BASE / case)
        print("remote_test=logout", case)
    print("remote_test=complete")


if __name__ == "__main__":
    assert os.getppid() == 1 and "rdinit=/usr/bin/remote-init" in Path("/proc/cmdline").read_text()
    flags = Path("/proc/cmdline").read_text().split()
    if "sophia.seat_check=1" in flags:
        BASE = Path("/opt/sophia-window-trial")
        STATE = BASE / "state"
        WITNESS = str(BASE / "seat-witness")
        seat_check()
        raise SystemExit(0)
    pair = "sophia.pair=1" in flags
    expire = "sophia.credential=1" in flags
    registration = provision(pair, 45 if expire else 1800)
    policy = Path("remote.kdl")
    start(enabled=False)
    assert not Path("started").exists()
    if expire:
        operations = ("enroll",)
    elif "sophia.vt=1" in flags:
        operations = ("enroll", "vt", "forced")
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
