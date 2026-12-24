"""Diskless fixture only. Approve one isolated window after local PAM login."""
import base64
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import time

base = Path("/opt/sophia-assistant-trial")
assert os.getuid() == 0 and os.getppid() == int(sys.argv[2])
assert "sophia.seat_check=1" in Path("/proc/cmdline").read_text().split()
case = Path("case").read_text()
assert case in ("key-lock", "drag-lock", "key-motion", "drag-motion", "key-expire")
kind, cause = case.split("-")
session, = [p.name for p in Path("/run/systemd/sessions").iterdir()
            if p.is_file() and not p.name.startswith(".") and "UID=1000" in p.read_text().splitlines()]
env = dict(USER="fixture", LOGNAME="fixture", PATH="/usr/bin", HOME="/home/fixture", LANG="C",
           XDG_SESSION_TYPE="tty", XDG_RUNTIME_DIR="/run/user/1000", XDG_SESSION_ID=session,
           XDG_SEAT="seat0", XDG_VTNR="8", LIBSEAT_BACKEND="logind", SOPHIA_TRIAL_ACTIONS="[]",
           SOPHIA_TRIAL_HOLD=kind, SEAT_CAUSE=cause, TRIAL_EXPIRES=str(int(time.time()) + 60),
           SOPHIA_RUN_REAL_ATOMIC_SCANOUT_SMOKE="1")
owner, child = socket.socketpair()
owner.settimeout(13)
with child:
    process = subprocess.Popen([base / "sophia-operator-trial", "seat-check"], stdin=child,
                               cwd="/home/fixture", user=1000, group=1000, extra_groups=[],
                               env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    with owner, owner.makefile("rb") as stream:
        public = stream.read(32)
        assert len(public) == 32
        # SSH public-key fingerprint, including the two wire lengths.
        blob = b"\0\0\0\x0bssh-ed25519\0\0\0\x20" + public
        fingerprint = "SHA256:" + base64.b64encode(hashlib.sha256(blob).digest()).decode().rstrip("=")
        for index, (stage, reply) in enumerate([("enroll", b"E"), ("admit", b"A"), ("active", b"V")]):
            line = stream.readline(8192)
            frame = json.loads(line.decode("utf-8"))
            assert frame["stage"] == stage and frame["principal"] == {"agent": 42}
            assert frame["source"] == dict(principal=42, namespace=2, audience=42)
            assert frame["key"] == fingerprint and frame["expires"] == int(env["TRIAL_EXPIRES"])
            assert frame["credential"] == 1 and frame["attempt"] == (2 if index else 1)
            if not index:
                session_id, epoch = frame["session"], frame["epoch"]
            assert session_id and (frame["session"], frame["epoch"]) == (session_id, epoch)
            assert frame["desktop"] == "Disposable" and frame["profile"] == "Isolated"
            assert frame["consent"] == "AskEveryTime" and frame["commands"] == [] and frame["inspection"] is None
            assert not frame.keys() & {"capture", "desktop_access", "launch_application",
                                       "copy_from_window", "paste_to_window", "window_semantics"}
            assert frame["window_input"] == ("ask-every-time" if not index else dict(
                application_session=1, seat=1, target="0000000000000001", namespace=1,
                driver=2, driver_namespace=2))
            assert frame["lease"] == (10000 if index else 0)
            owner.sendall(reply + bytes(frame["receipt"]))
        assert stream.readline(80) == b"active\n"
        assert stream.readline(80) == b"pending\n"
        Path("pending").touch()
        result = dict(motion=b"interrupted\n", lock=b"locked\n", expire=b"expired\n")
        assert stream.readline(80) == result[cause]
        Path("expired" if cause == "expire" else "cancelled").touch()
        assert process.wait(timeout=20) == int(cause == "expire")
finally:
    if process.poll() is None:
        process.kill()
        process.wait()
