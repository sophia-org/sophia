#!/usr/bin/env python3
"""Check granted 9P focus actions in a device-hidden disposable Linux Session."""

import argparse
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import tempfile
import time


# Public SSH fingerprint of the disposable Signer::new(42) fixture.
TRIAL_KEY = "SHA256:1Lt0B6m58n9i5yp9hABit7qhCJ/7aR7kRxt8QRziO8k"


TRIAL_HOST = bytes.fromhex("cdbbff9d4ee265d3b47c1d036a5308ef474febfc850fcb1cb57bef5b8f8ea246")


def review(console, actions, previous=None, *, relay=False, disconnect=False):
    """The invocation preauthorizes this fixture only, for the exact named actions."""
    commands = sorted(set(actions))
    source = ({"ssh_host_sha256": list(TRIAL_HOST)} if relay else
              {"principal": 42, "namespace": 3, "audience": 42})
    with console.makefile("rb") as frames:
        policy = None
        receipts = set() if previous is None else previous[1].copy()
        stages = (("enroll", b"E"), ("admit", b"A"), ("active", b"V"))
        for stage, decision in stages if previous is None else stages[1:]:
            frame = json.loads(frames.readline(4096))
            if not isinstance(frame, dict):
                raise ValueError("invalid review")
            receipt = frame.get("receipt")
            if (not isinstance(receipt, list) or len(receipt) != 16
                    or not all(type(b) is int and 0 <= b < 256 for b in receipt)
                    or bytes(receipt) in receipts
                    or not all(type(frame[k]) is int and 0 < frame[k] < 2**64
                               for k in ("session", "inspection", "catalog", "expires"))
                    or not time.time() < frame["expires"] <= time.time() + 3600):
                raise ValueError("unapproved operator or scope")
            receipts.add(bytes(receipt))
            if policy is None:
                policy = {k: frame[k] for k in ("session", "inspection", "catalog", "expires")}
                if previous is not None and policy != dict(previous[0], session=frame["session"]):
                    raise ValueError("restored policy changed")
            expected = dict(policy, stage=stage, receipt=receipt, key=TRIAL_KEY,
                            commands=commands, epoch=0, credential=1,
                            principal={"agent": 42}, source=source,
                            desktop="Disposable", profile="Isolated", consent="AskEveryTime",
                            attempt=3 if previous is not None else (1 if stage == "enroll" else 2),
                            lease=0 if stage == "enroll" else 10000)
            # Match JSON types as well as values. Python equates true and 1.
            if json.dumps(frame, sort_keys=True) != json.dumps(expected, sort_keys=True):
                raise ValueError("unapproved operator or scope")
            if stage == "enroll":
                print("Disposable desktop | test agent 42 | isolated | one invocation")
                print(f"Key {TRIAL_KEY} expires at Unix time {frame['expires']}")
                print(f"Policy {frame['catalog']} | WM inspection {frame['inspection']}")
                print("Permitted actions", *commands, flush=True)
            elif stage == "admit":
                print("Verified for up to 10 seconds | no typing, capture or clipboard", flush=True)
            else:
                print("CONTROL ARMED | test agent 42 | Ctrl+C ends this disposable run", flush=True)
            console.sendall(decision + bytes(receipt))
        if frames.readline(16) != b"active\n":
            raise ValueError("no grant confirmation")
        print("CONTROL ACTIVE | test agent 42 | Ctrl+C ends this disposable run", flush=True)
        if frames.readline(16) != (b"disconnected\n" if disconnect else b"stopped\n"):
            raise ValueError("no stop confirmation")
        print("CONTROL STOPPED", flush=True)
        return policy, receipts


def build_session():
    subprocess.run(
        ["cargo", "build", "--offline", "--locked", "--features", "sophia-cli/native-session",
         "-p", "sophia-cli", "-p", "sophia-factotum", "-p", "sophia-factotum-pam"], check=True,
    )
    for kind, target in (("--bin", "sophia-operator-trial"), ("--example", "sophia-operator-agent")):
        subprocess.run(["cargo", "build", "--offline", "--locked", "-p", "sophia-session",
                        "--features", "operator-trial", kind, target], check=True)


def run(probe, args):
    if args.installed:
        build = args.installed.resolve()
        agent = build / "sophia-operator-agent"
        workload = args.workload or build / "sophia-operator-focus"
    else:
        build_session()
        build = Path(os.environ["CARGO_TARGET_DIR"]) / "debug"
        agent = build / "examples/sophia-operator-agent"
        workload = args.workload or probe / "windows"
    host = build / "sophia-operator-trial"
    if not args.workload and not args.installed:
        subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror",
                        "tools/probes/operator_focus.c", "-lX11", "-o", workload], check=True)
    for path in (host, agent, workload, build / "sophia", build / "sophia-factotum",
                 build / "sophia-factotum-pam"):
        if not path.is_file() or not os.access(path, os.X_OK):
            raise SystemExit(f"missing executable: {path}")
    # Let the WM settle the removals before Session's bounded shutdown.
    (probe / "focus").write_text("""#!/bin/sh
timeout -k 1s 4s /windows 2>/tmp/witness
case $? in 0|124) touch /tmp/workload-done ;; esac
""")
    (probe / "focus").chmod(0o700)
    (probe / "core.kdl").write_text("""schema 2
session { application-catalog "probe" launch-policy="trusted-host" { application "terminal"; }; }
""")
    (probe / "desktop.kdl").write_text(f"""schema 1
policy {{ layout "{args.layout}"; }}
shell {{ enabled #false; }}
shortcut {{ profile "operator"; }}
session {{ application-catalog "probe"; }}
""")
    for path in probe.glob("*.kdl"):
        path.chmod(0o600)
    # Only the private user namespace owns uid 0. Nested role sandboxes
    # need SETFCAP to map that uid. No host devices, home, PAM or network.
    cmd = [
        "timeout", "-k", "3s", "25s", "bwrap", "--die-with-parent", "--new-session",
        "--unshare-user", "--unshare-all",
        "--uid", "0", "--gid", "0", "--cap-add", "CAP_SETFCAP",
        "--ro-bind", "/usr", "/usr", "--ro-bind-try", "/nix/store", "/nix/store",
        "--ro-bind", "/etc/ld.so.cache", "/etc/ld.so.cache",
        "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib64", "/lib64",
        "--symlink", "usr/bin", "/bin", "--dev", "/dev", "--proc", "/proc",
        "--tmpfs", "/tmp", "--tmpfs", "/custody", "--tmpfs", "/helper", "--tmpfs", "/etc/pam.d",
        "--ro-bind", probe, "/probe", "--ro-bind", host, "/build/trial",
        "--ro-bind", agent, "/build/operator-agent",
        "--ro-bind", args.wm, "/build/wm", "--ro-bind", workload, "/windows",
        "--ro-bind", build / "sophia", "/build/sophia",
        "--ro-bind", build / "sophia-factotum", "/build/sophia-factotum",
        "--ro-bind", build / "sophia-factotum-pam", "/build/pam",
        "--chdir", "/tmp", "--clearenv", "--setenv", "PATH", "/usr/bin:/bin",
        "--setenv", "LANG", "C.UTF-8", "--setenv", "USER", "trial",
        "--setenv", "SOPHIA_TRIAL_ACTIONS", json.dumps(args.action),
        "--setenv", "TRIAL_EXPIRES", str(int(time.time()) + 300),
        "--setenv", "SOPHIA_TRIAL_RESTART", "1" if args.restart else "0",
        "--setenv", "SOPHIA_TRIAL_DISCONNECT", "1" if args.disconnect else "0",
        "/bin/bash", "-ec", """
umask 077
export XDG_RUNTIME_DIR=/tmp/runtime HOME=/tmp/home XDG_CONFIG_HOME=/tmp/config
export XDG_STATE_HOME=/tmp/state XDG_CACHE_HOME=/tmp/cache
install -m 755 /build/pam /helper/pam
printf 'auth required pam_deny.so\naccount required pam_deny.so\n' >/etc/pam.d/sophia-lock
exec /build/trial launch
""",
    ]
    if args.ssh_relay:
        # OpenSSH needs a name for the private user namespace's uid 0.
        (probe / "passwd").write_text("trial:x:0:0::/tmp:/bin/false\n")
        pos = cmd.index("--chdir")
        cmd[pos:pos] = ["--ro-bind", args.ssh_relay, "/build/ssh-relay"]
    if args.command_peer or args.observe_peer:
        # Only the agent passes the authorized streams to the SDK peer.
        pos = cmd.index("--chdir")
        target = "/build/command-peer" if args.command_peer else "/build/observe-peer"
        cmd[pos:pos] = ["--ro-bind", args.command_peer or args.observe_peer, target]
    # Only the inherited, private test barrier can request an acknowledgement.
    # Application output never drives the owner console.
    owner, child = socket.socketpair()
    with owner, child, tempfile.TemporaryFile() as output:
        with subprocess.Popen(cmd, stdin=child, stdout=output, stderr=subprocess.STDOUT) as process:
            child.close()
            owner.settimeout(12)
            try:
                first = review(owner, args.action, relay=bool(args.ssh_relay), disconnect=args.disconnect)
                if args.restart:
                    review(owner, args.action, first, relay=bool(args.ssh_relay))
            except (OSError, ValueError, KeyError, TypeError, KeyboardInterrupt) as error:
                owner.close()
                process.wait()
                output.seek(0)
                print(output.read().decode(errors="replace"), file=sys.stderr)
                raise SystemExit(f"desktop check failed during review ({error})") from error
        output.seek(0)
        log = output.read().decode()
    focus = re.findall(r"^operator_window (.)$", log, re.MULTILINE)
    rounds = 2 if args.restart else 1
    expected = ["AB"[i % 2] for i in range(2 + len(args.action))] * rounds
    required = [
        "operator_trial checkpoint=committed",
        "operator_trial stop=pass",
        "status=bounded_complete display=:95 ",
        "status=clean protocol_errors=0 pending_wm=0 pending_actions=0 pending_input=0 wm_degraded=false",
        "status=clean app_groups=0 frontend_workers=0 namespace=revoked xauthority=removed",
    ]
    if args.ssh_relay:
        required.append("operator_trial ssh_relay=pass")
    if args.command_peer:
        required.append("operator_trial command_peer=exited")
    if args.observe_peer:
        required.append("operator_trial sdk_inspection=pass")
    lost = log.count("operator_trial transport_lost=pass retained_streams=2")
    if (process.returncode or focus != expected or lost != int(args.disconnect)
            or any(log.count(check) != rounds for check in required)):
        print(log, file=sys.stderr)
        raise SystemExit(f"desktop check failed (exit {process.returncode}, focus {focus}, expected {expected})")
    for line in log.splitlines():
        if line.startswith(("operator_trial ", "sophia_live_session_health ", "sophia_live_session_cleanup ")):
            print(line)
    print("X11 focus sequence verified", " ".join(focus))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    def executable(value):
        path = Path(value).resolve()
        if not path.is_file() or not os.access(path, os.X_OK):
            raise argparse.ArgumentTypeError("expected an executable file")
        return path

    parser.add_argument("--installed", type=Path, metavar="BIN_DIR",
                        help="use a trusted installation of trial programs without building")
    parser.add_argument("--wm", type=executable, required=True, help="external 9P window manager")
    parser.add_argument("--workload", type=executable, help="trusted two-window X11 focus witness")
    parser.add_argument("--ssh-relay", type=executable,
                        help="trusted two-role SSH interoperability fixture for socket pairs")
    peers = parser.add_mutually_exclusive_group()
    peers.add_argument("--command-peer", type=executable,
                       help="SDK admin conformance peer for a single focus action")
    peers.add_argument("--observe-peer", type=executable,
                       help="SDK peer that also reads the before and after snapshots")
    parser.add_argument("--layout", required=True)
    parser.add_argument("--restart", action="store_true",
                        help="start a second Session and reapprove the restored policy")
    parser.add_argument("--disconnect", action="store_true",
                        help="cut SSH after the first workload with copies of both streams held open")
    parser.add_argument("action", nargs="+", help="one to eight policy actions, each must switch focus")
    options = parser.parse_args()
    if options.disconnect and not options.ssh_relay:
        parser.error("--disconnect requires --ssh-relay")
    if (options.command_peer or options.observe_peer) and len(options.action) != 1:
        parser.error("an SDK peer needs exactly one action")
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", options.layout):
        parser.error("invalid layout")
    if len(options.action) > 8 or any(not re.fullmatch(r"[A-Za-z0-9._-]{1,128}", a) for a in options.action):
        parser.error("expected up to eight command names")
    if not options.installed:
        if "CARGO_TARGET_DIR" not in os.environ:
            parser.error("run under cargo-slot sophia or use --installed")
        os.chdir(Path(__file__).resolve().parents[1])
    with tempfile.TemporaryDirectory() as work:
        run(Path(work), options)
