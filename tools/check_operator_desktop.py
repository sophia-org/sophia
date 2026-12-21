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


# The window trial starts with fresh allocators, one confined X group and one
# driver. Session creates the shared, confined, WM and agent namespaces in order.
TRIAL_WINDOW = {"application_session": 1, "seat": 1, "target": "0000000000000001",
                "namespace": 2, "driver": 2, "driver_namespace": 4}
# The native trial has no confined X group. The application follows the driver.
NATIVE_WINDOW = dict(TRIAL_WINDOW, namespace=4, driver_namespace=3)
# The frame trial grants frames alone. Its peer runs where the window driver would.
FRAME_ACCESS = {"input": False, "frames": True}
DESKTOP_WARNING = ("WARNING desktop input and frames | the peer can type and click in any ordinary"
                   " window with this account's authority and can read and save ordinary desktop"
                   " pixels | no command or clipboard grant")
# The launch trial adds a second confined X group, so the agent namespace is the fifth.
LAUNCH_APPLICATION = "launchproof"
LAUNCH_NOTICE = (f"One confined launch | registered application {LAUNCH_APPLICATION}, started once with"
                 " no arguments | no input, frames, clipboard or commands")


def review(console, actions, previous=None, *, relay=False, disconnect=False, window=False, native=False,
           frames=False, desktop=False, launch=False):
    """The invocation preauthorizes this fixture only, for the exact named actions."""
    commands = sorted(set(actions))
    if (native and not window) or (window and (commands or relay or disconnect)):
        raise ValueError("window input takes no actions or relay")
    if frames and (window or commands or relay or disconnect):
        raise ValueError("frame access takes no actions, relay or window")
    if desktop and not frames:
        raise ValueError("desktop input comes only with frame access")
    if launch and (window or frames or commands or relay or disconnect):
        raise ValueError("a launch takes no actions, relay or other grant")
    target = NATIVE_WINDOW if native else TRIAL_WINDOW
    scoped = window or frames or launch
    source = ({"ssh_host_sha256": list(TRIAL_HOST)} if relay else
              {"principal": 42, "namespace": 5 if launch else target["driver_namespace"] if scoped else 3,
               "audience": 42})
    # A window, frame or launch grant carries no inspection generation.
    numbers = ("session", "catalog", "expires") if scoped else ("session", "inspection", "catalog", "expires")
    with console.makefile("rb") as replies:
        policy = None
        receipts = set() if previous is None else previous[1].copy()
        stages = (("enroll", b"E"), ("admit", b"A"), ("active", b"V"))
        for stage, decision in stages if previous is None else stages[1:]:
            frame = json.loads(replies.readline(4096))
            if not isinstance(frame, dict):
                raise ValueError("invalid review")
            receipt = frame.get("receipt")
            if (not isinstance(receipt, list) or len(receipt) != 16
                    or not all(type(b) is int and 0 <= b < 256 for b in receipt)
                    or bytes(receipt) in receipts
                    or not all(type(frame.get(k)) is int and 0 < frame[k] < 2**64 for k in numbers)
                    or (scoped and frame.get("inspection", 0) is not None)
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
                            desktop="Disposable", profile="Operator" if frames or launch else "Isolated",
                            consent="AskEveryTime",
                            attempt=3 if previous is not None else (1 if stage == "enroll" else 2),
                            lease=0 if stage == "enroll" else 10000)
            if frames:
                expected["desktop_access"] = dict(FRAME_ACCESS, input=desktop)
            if launch:
                expected["launch_application"] = LAUNCH_APPLICATION
            if window:
                expected["window_input"] = "ask-every-time" if stage == "enroll" else target
            # Match JSON types as well as values. Python equates true and 1.
            if json.dumps(frame, sort_keys=True) != json.dumps(expected, sort_keys=True):
                raise ValueError("unapproved operator or scope")
            if stage == "enroll":
                print("Disposable desktop | test agent 42 |", "operator" if frames or launch else "isolated",
                      "| one invocation")
                print(f"Key {TRIAL_KEY} expires at Unix time {frame['expires']}")
                if launch:
                    print(f"Policy {frame['catalog']} | no WM inspection | no actions")
                    print(LAUNCH_NOTICE, flush=True)
                elif desktop:
                    print(f"Policy {frame['catalog']} | no WM inspection | no actions")
                    print(DESKTOP_WARNING, flush=True)
                elif frames:
                    print(f"Policy {frame['catalog']} | no WM inspection | no actions")
                    print("Desktop frames | the peer can read and save ordinary desktop frames"
                          " | no input or command grant", flush=True)
                elif window:
                    print(f"Policy {frame['catalog']} | no WM inspection | no actions")
                    print("Window input | each target reviewed before access", flush=True)
                else:
                    print(f"Policy {frame['catalog']} | WM inspection {frame['inspection']}")
                    print("Permitted actions", *commands, flush=True)
            elif stage == "admit" and window:
                w = target
                print(f"Window {w['target']} | application session {w['application_session']}"
                      f" | namespace {w['namespace']} | seat {w['seat']}")
                print(f"Driver {w['driver']} | namespace {w['driver_namespace']}")
                print("Verified for up to 10 seconds | keys, buttons and drag to this window only"
                      " | no actions, capture or clipboard", flush=True)
            elif stage == "admit" and launch:
                print("Verified for up to 10 seconds |", LAUNCH_NOTICE, flush=True)
            elif stage == "admit" and desktop:
                print("Verified for up to 10 seconds |", DESKTOP_WARNING, flush=True)
            elif stage == "admit" and frames:
                print("Verified for up to 10 seconds | the peer can read and save ordinary desktop"
                      " frames | no input or command grant", flush=True)
            elif stage == "admit":
                print("Verified for up to 10 seconds | no typing, capture or clipboard", flush=True)
            else:
                print("CONTROL ARMED | test agent 42 | Ctrl+C ends this disposable run", flush=True)
            console.sendall(decision + bytes(receipt))
        if replies.readline(16) != b"active\n":
            raise ValueError("no grant confirmation")
        print("CONTROL ACTIVE | test agent 42 | Ctrl+C ends this disposable run", flush=True)
        if replies.readline(16) != (b"disconnected\n" if disconnect else b"stopped\n"):
            raise ValueError("no stop confirmation")
        print("CONTROL STOPPED", flush=True)
        return policy, receipts


def window_passed(log, rounds, stop):
    """One witness line and one host line per round, both for this exact mode."""
    lines = log.splitlines()
    witness = "operator_window_driver status=pass" + (f" revoked={stop}" if stop else "")
    applied = {None: 5, "key": 1, "drag": 3}[stop]
    host = (f"operator_trial window_input=pass applied={applied}"
            + (f" revoked={stop}" if stop else "")
            + f" origin=synthetic grant=1 target={TRIAL_WINDOW['target']}")
    return ([line for line in lines if line.startswith("operator_window_driver ")] == [witness] * rounds
            and [line for line in lines if line.startswith("operator_trial window_input=")] == [host] * rounds)


def desktop_lines(stop=None):
    """The peer, host and witness verdicts. A stop lands while the fifth event, a motion, is pending."""
    cut = " interrupted=drag" if stop else ""
    return ["operator_trial desktop_peer=exited",
            f"operator_trial desktop_input=pass applied={4 if stop else 6} origin=synthetic grant=1{cut}",
            f"operator_desktop_witness status=pass target=B{cut}"]


def desktop_passed(log, rounds, stop=None):
    """Each verdict once per round, for this exact mode, and no other verdict."""
    lines = log.splitlines()
    prefixes = ("operator_trial desktop_peer=", "operator_trial desktop_input=", "operator_desktop_witness ")
    return all([line for line in lines if line.startswith(prefix)] == [exact] * rounds
               for prefix, exact in zip(prefixes, desktop_lines(stop)))


LAUNCH_LINES = ["operator_trial launch_peer=exited",
                f"operator_trial launch=started grant=1 application={LAUNCH_APPLICATION}",
                "operator_launch_witness status=pass target=C"]


def launch_passed(log, rounds):
    """Each launch verdict once per round, no other launch verdict and no desktop verdict."""
    lines = log.splitlines()
    prefixes = ("operator_trial launch_peer=", "operator_trial launch=", "operator_launch_witness ")
    return (all([line for line in lines if line.startswith(prefix)] == [exact] * rounds
                for prefix, exact in zip(prefixes, LAUNCH_LINES))
            and not any(line.startswith(("operator_desktop_witness ", "operator_trial desktop_",
                                         "operator_trial frame_peer=")) for line in lines))


def frames_drained(log, rounds, desktop, stop=None, launch=False):
    sessions = log.split("operator_trial checkpoint=committed")
    if len(sessions) != rounds + 1:
        return False
    for session in sessions[:-1]:
        layouts = re.findall(r"^sophia_live_wm schema=1 status=layout_committed transaction=\d+ surfaces=(\d+) ",
                             session, re.MULTILINE)
        if "2" not in layouts or layouts[-1] != "0" or (desktop and not desktop_passed(session, 1, stop)):
            return False
        # The launched window joins the two startup windows in the same Session.
        if launch and ("3" not in layouts or not launch_passed(session, 1)):
            return False
    return True


def build_session():
    subprocess.run(
        ["cargo", "build", "--offline", "--locked", "--features", "sophia-cli/native-session",
         "-p", "sophia-cli", "-p", "sophia-factotum", "-p", "sophia-factotum-pam"], check=True,
    )
    for kind, target in (("--bin", "sophia-operator-trial"), ("--example", "sophia-operator-agent")):
        subprocess.run(["cargo", "build", "--offline", "--locked", "-p", "sophia-session",
                        "--features", "operator-trial", kind, target], check=True)


def run(probe, args):
    window = bool(args.window_peer)
    native = bool(args.native_peer)
    desktop = bool(args.desktop_peer)
    frames = bool(args.frame_peer) or desktop
    launch = bool(args.launch_peer)
    # The launch trial starts the frame witness as the frame trials do.
    confined = frames or launch
    witness = "frame" if confined else "window" if window else "focus"
    if args.installed:
        build = args.installed.resolve()
        agent = build / "sophia-operator-agent"
        workload = args.native_peer or args.workload or build / f"sophia-operator-{witness}"
        proof = build / "sophia-operator-launch"
    else:
        build_session()
        build = Path(os.environ["CARGO_TARGET_DIR"]) / "debug"
        agent = build / "examples/sophia-operator-agent"
        workload = args.native_peer or args.workload or probe / "windows"
        proof = probe / "launch-proof"
    host = build / "sophia-operator-trial"
    if not args.workload and not args.installed and not native:
        subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror",
                        f"tools/probes/operator_{witness}.c", "-lX11", "-o", workload], check=True)
    if launch and not args.installed:
        subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror",
                        "tools/probes/operator_launch.c", "-lX11", "-o", proof], check=True)
    for path in (host, agent, workload, build / "sophia", build / "sophia-factotum",
                 build / "sophia-factotum-pam") + ((proof,) if launch else ()):
        if not path.is_file() or not os.access(path, os.X_OK):
            raise SystemExit(f"missing executable: {path}")
    if launch:
        # A second registration in its own confined X group. It holds no grant.
        (probe / "core.kdl").write_text(f"""schema 2
session {{
    application-catalog "probe" launch-policy="trusted-host" {{
        application "terminal"
        application "{LAUNCH_APPLICATION}"
    }}
    namespace-policy {{
        recipe "witness" profile="confined-x" group=1
        recipe "proof" profile="confined-x" group=2
        application "registered:terminal" recipe="witness"
        application "registered:{LAUNCH_APPLICATION}" recipe="proof"
    }}
}}
""")
    elif (window and not native) or frames:
        # Session launches /windows itself: a confined client sees only its own
        # program, and its private /tmp cannot return a witness file.
        (probe / "core.kdl").write_text("""schema 2
session {
    application-catalog "probe" launch-policy="trusted-host" { application "terminal"; }
    namespace-policy {
        recipe "witness" profile="confined-x" group=1
        application "registered:terminal" recipe="witness"
    }
}
""")
    else:
        (probe / "core.kdl").write_text("""schema 2
session { application-catalog "probe" launch-policy="trusted-host" { application "terminal"; }; }
""")
    if not window and not confined:
        # Let the WM settle the removals before Session's bounded shutdown.
        (probe / "focus").write_text("""#!/bin/sh
timeout -k 1s 4s /windows 2>/tmp/witness
case $? in 0|124) touch /tmp/workload-done ;; esac
""")
        (probe / "focus").chmod(0o700)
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
        "--ro-bind", args.wm, "/build/wm",
        # The X witness reads the expected stop from its own name.
        "--ro-bind", workload, "/build/native-peer" if native else
        (f"/windows-{args.stop_during}" if args.stop_during else "/windows"),
        "--ro-bind", build / "sophia", "/build/sophia",
        "--ro-bind", build / "sophia-factotum", "/build/sophia-factotum",
        "--ro-bind", build / "sophia-factotum-pam", "/build/pam",
        "--chdir", "/tmp", "--clearenv", "--setenv", "PATH", "/usr/bin:/bin",
        "--setenv", "LANG", "C.UTF-8", "--setenv", "USER", "trial",
        "--setenv", "SOPHIA_TRIAL_ACTIONS", json.dumps(args.action),
        "--setenv", "TRIAL_EXPIRES", str(int(time.time()) + 300),
        "--setenv", "SOPHIA_TRIAL_RESTART", "1" if args.restart else "0",
        "--setenv", "SOPHIA_TRIAL_DISCONNECT", "1" if args.disconnect else "0",
        "--setenv", "SOPHIA_TRIAL_STOP_DURING", args.stop_during or "",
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
    for peer, target in ((args.command_peer, "command-peer"), (args.observe_peer, "observe-peer"),
                         (args.window_peer, "window-peer"), (args.frame_peer, "frame-peer"),
                         (args.desktop_peer, "desktop-peer"), (args.launch_peer, "launch-peer")):
        if peer:
            # Only the agent passes the authorized streams to the SDK peer.
            pos = cmd.index("--chdir")
            cmd[pos:pos] = ["--ro-bind", peer, f"/build/{target}"]
    if launch:
        # Session starts the registered proof itself, under the launch grant.
        pos = cmd.index("--chdir")
        cmd[pos:pos] = ["--ro-bind", proof, "/launch-proof"]
    # Only the inherited, private test barrier can request an acknowledgement.
    # Application output never drives the owner console.
    owner, child = socket.socketpair()
    with owner, child, tempfile.TemporaryFile() as output:
        with subprocess.Popen(cmd, stdin=child, stdout=output, stderr=subprocess.STDOUT) as process:
            child.close()
            owner.settimeout(12)
            try:
                first = review(owner, args.action, relay=bool(args.ssh_relay),
                               disconnect=args.disconnect, window=window, native=native, frames=frames,
                               desktop=desktop, launch=launch)
                if args.restart:
                    review(owner, args.action, first, relay=bool(args.ssh_relay), window=window, native=native,
                           frames=frames, desktop=desktop, launch=launch)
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
    expected = (list("ABC") if launch else ["AB"[i % 2] for i in range(2 + len(args.action))]) * rounds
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
    if window:
        required.append("operator_trial window_peer=exited")
    if native:
        required.append("operator_trial native_peer=exited")
    if frames and not desktop:
        required.append("operator_trial frame_peer=exited")
    lost = log.count("operator_trial transport_lost=pass retained_streams=2")
    if (process.returncode or focus != expected or lost != int(args.disconnect)
            or "operator_window_driver status=fail" in log
            or (window and not window_passed(log, rounds, args.stop_during))
            or (desktop and not desktop_passed(log, rounds, args.stop_during))
            or (frames and not frames_drained(log, rounds, desktop, args.stop_during))
            or (launch and not frames_drained(log, rounds, False, launch=True))
            or any(log.count(check) != rounds for check in required)):
        print(log, file=sys.stderr)
        raise SystemExit(f"desktop check failed (exit {process.returncode}, focus {focus}, expected {expected})")
    for line in log.splitlines():
        if line.startswith(("operator_trial ", "operator_desktop_witness ", "operator_launch_witness ",
                            "sophia_live_session_health ", "sophia_live_session_cleanup ")):
            print(line)
    print("Native" if native else "X11", "focus sequence verified", " ".join(focus))
    if launch:
        print("Launch verified |", LAUNCH_NOTICE)
    elif desktop and args.stop_during:
        print("Desktop stop verified | four synthetic events applied, stopped with a motion pending"
              " | window B received only the cleanup release after the press")
    elif args.stop_during == "key":
        print("Window stop verified | key down, then only its cleanup release, reached window B")
    elif args.stop_during == "drag":
        print("Window stop verified | key, button down, then only its cleanup release at the"
              " press, reached window B")
    elif window:
        print("Window input verified | key, button and drag reached window B only")
    elif desktop:
        print("Desktop input verified | six synthetic events applied and witnessed"
              " | no command or clipboard grant")
    elif frames:
        print("Frame peer exited | frames grant only | no input or command grant")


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
    peers.add_argument("--window-peer", type=executable,
                       help="SDK peer that drives one reviewed window in a confined namespace")
    peers.add_argument("--frame-peer", type=executable,
                       help="SDK peer that reads ordinary desktop frames with no input or command grant")
    peers.add_argument("--desktop-peer", type=executable,
                       help="SDK peer with desktop input and ordinary frames, no command or clipboard grant")
    peers.add_argument("--launch-peer", type=executable,
                       help="SDK peer that starts one registered confined application once, no other grant")
    parser.add_argument("--native-peer", type=executable,
                        help="trusted native application witness for --window-peer")
    parser.add_argument("--stop-during", choices=("key", "drag"),
                        help="with --window-peer, stop the grant while a key or button is held."
                        " With --desktop-peer, drag only")
    parser.add_argument("action", nargs="*", help="one to eight policy actions, each must switch focus")
    options = parser.parse_args()
    if options.disconnect and not options.ssh_relay:
        parser.error("--disconnect requires --ssh-relay")
    if options.window_peer:
        if options.action or options.ssh_relay or options.workload:
            parser.error("--window-peer takes no actions, --ssh-relay or --workload")
    elif options.native_peer or (options.stop_during
                                 and not (options.desktop_peer and options.stop_during == "drag")):
        parser.error("--native-peer requires --window-peer. --stop-during requires --window-peer,"
                     " or drag with --desktop-peer")
    elif options.frame_peer or options.desktop_peer or options.launch_peer:
        if options.action or options.ssh_relay or options.workload:
            parser.error("--frame-peer, --desktop-peer and --launch-peer take no actions, --ssh-relay"
                         " or --workload")
    elif not options.action:
        parser.error("expected one to eight policy actions")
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
