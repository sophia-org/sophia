"""Check the scope after PAM. Session separately requires both local gestures."""
import base64
import hashlib
import json
import os
from pathlib import Path
import pwd
import socket
import subprocess
import sys
import time

if not __debug__:
    raise SystemExit(1)
base = Path("/opt/sophia-window-trial")
assert os.getuid() == 0 and os.getppid() == int(sys.argv[1])
assert Path.cwd() == base / "state" and sys.argv[2]
account = pwd.getpwnam(Path("account").read_text().strip())
assert account.pw_uid and account.pw_gid
case = Path("case").read_text().strip()
assert case in ("key-lock", "drag-lock", "key-motion", "drag-motion", "key-expire")
kind, cause = case.split("-")
if cause == "expire":
    assert "sophia.seat_check=1" in Path("/proc/cmdline").read_text().split()
env = dict(USER=account.pw_name, LOGNAME=account.pw_name, PATH="/usr/bin", HOME=account.pw_dir, LANG="C",
           XDG_SESSION_TYPE="tty", XDG_RUNTIME_DIR=f"/run/user/{account.pw_uid}", XDG_SESSION_ID=sys.argv[2],
           XDG_SEAT="seat0", XDG_VTNR="8", LIBSEAT_BACKEND="logind", SOPHIA_TRIAL_ACTIONS="[]",
           SOPHIA_TRIAL_HOLD=kind, SEAT_CAUSE=cause, TRIAL_EXPIRES=str(int(time.time()) + 180),
           SOPHIA_RUN_REAL_ATOMIC_SCANOUT_SMOKE="1")
Path("supervisor").touch(exist_ok=False)
owner, child = socket.socketpair()
owner.settimeout(40)  # Longer than one 30 s approval.
assert owner.sendmsg([b"K"], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, (3).to_bytes(4, sys.byteorder))]) == 1
os.close(3)
with child:
    process = subprocess.Popen([base / "sophia-operator-trial", "attended-seat"], stdin=child,
                               cwd=account.pw_dir, user=account.pw_uid, group=account.pw_gid, extra_groups=[],
                               env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    with owner, owner.makefile("rb") as stream:
        public = stream.read(32)
        assert len(public) == 32
        Path("session").touch(exist_ok=False)
        # SSH public-key fingerprint, including the two wire lengths.
        blob = b"\0\0\0\x0bssh-ed25519\0\0\0\x20" + public
        fingerprint = "SHA256:" + base64.b64encode(hashlib.sha256(blob).digest()).decode().rstrip("=")
        for index, (stage, reply) in enumerate([("enroll", b"E"), ("admit", b"A"), ("active", b"V")]):
            line = stream.readline(8192)
            if line.startswith(b"review "):
                # Session's own name for why this review ended without approval.
                why = line[7:].strip().decode("ascii", "replace")
                assert why in ("hold-too-short", "hold-too-long", "hold-stale", "input-interrupted", "expired")
                Path("why-" + why).touch(exist_ok=False)
                raise SystemExit(1)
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
            Path(stage).touch(exist_ok=False)
        assert stream.readline(80) == b"active\n"
        assert stream.readline(80) == b"pending\n"
        Path("pending").touch(exist_ok=False)
        result = dict(motion=b"interrupted\n", lock=b"locked\n", expire=b"expired\n")
        line = stream.readline(80)
        # Record what Session reported before judging it, by fixed name only.
        if line in result.values():
            Path("saw-" + line.decode().strip()).touch(exist_ok=False)
        assert line == result[cause]
        Path("expired" if cause == "expire" else "cancelled").touch(exist_ok=False)
        assert process.wait(timeout=24) == int(cause == "expire")
finally:
    if process.poll() is None:
        process.kill()
        process.wait()
