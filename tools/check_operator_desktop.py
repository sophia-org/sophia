#!/usr/bin/env python3
"""Check granted 9P focus actions in a device-hidden disposable Linux Session."""

import argparse
import contextlib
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
WRITER_KEY = "SHA256:mwxnPXQQeKEs0JMCoXhSaUtXTbBYj3qBiEWkN69zHh0"


TRIAL_HOST = bytes.fromhex("cdbbff9d4ee265d3b47c1d036a5308ef474febfc850fcb1cb57bef5b8f8ea246")


# The window trial starts with fresh allocators, one confined X group and one
# driver. Session creates the shared, confined, WM and agent namespaces in order.
TRIAL_WINDOW = {"application_session": 1, "seat": 1, "target": "0000000000000001",
                "namespace": 2, "driver": 2, "driver_namespace": 4}
# The native trial has no confined X group. The application follows the driver.
NATIVE_WINDOW = dict(TRIAL_WINDOW, namespace=4, driver_namespace=3)
# The frame trial grants frames alone. Its peer runs where the window driver would.
FRAME_ACCESS = {"input": False, "frames": True}
INPUT_WARNING = ("WARNING desktop input | the peer can type and click in any ordinary window with"
                 " this account's authority | no frames, command or clipboard grant")
DESKTOP_WARNING = ("WARNING desktop input and frames | the peer can type and click in any ordinary"
                   " window with this account's authority and can read and save ordinary desktop"
                   " pixels | no command or clipboard grant")
# A toggle grant names the same native window. It carries no input.
TOGGLE_NOTICE = {
    "read": "Window toggle, read only | the peer can read whether one toggle published by this window"
            " is checked | no activation, input, capture or clipboard",
    "activate": "WARNING window toggle, read and activate | the peer can read one toggle published by this"
                " window and ask the application to flip it | no other input, capture or clipboard",
}
CLIPBOARD_NOTICE = {
    "copy": "Copy once from window to operator | operator can save up to 4096 bytes | no input",
    "paste": "Send text once from operator to window | app can use up to 4096 bytes | no input",
}
CLIPBOARD_FIELD = {"copy": "copy_from_window", "paste": "paste_to_window"}
# The launch trial adds a second confined X group, so the agent namespace is the fifth.
LAUNCH_APPLICATION = "launchproof"
LAUNCH_NOTICE = (f"One confined launch | registered application {LAUNCH_APPLICATION}, started once with"
                 " no arguments | no input, frames, clipboard or commands")


def remote_review(console, expires, disconnect, expire=False):
    """Confirm only the exact lines retired on the trial console, once."""
    host = f"SSH host SHA256 (hex)  |  {TRIAL_HOST.hex()}"
    key = f"Key fingerprint  |  {TRIAL_KEY}"
    expiry = f"Credential 1  |  Expires at Unix time {expires}"
    enrollment = [
        "Review enrollment  |  Human device 42  |  Disposable  |  Operator",
        key, re.escape(expiry) + r"  \|  Up to [1-6] min left at review",
        "Consent  |  Ask every time", host,
        "Desktop input  |  Keys, buttons, motion and scrolling in ordinary apps",
        "Desktop frames  |  Can view and save ordinary app pixels",
        "Warning  |  Input can act with this account's authority",
        "No clipboard, launch or command files", "No window inspection",
        r"Allowed commands: 0  \|  Catalog [1-9][0-9]{0,19}",
    ]
    arm = [
        "Remote access on the next lock  |  Disposable  |  Human device 42",
        key, host, expiry,
        f"Fresh PAM verification for trial  |  Once, up to {1500 if expire else 10000} ms",
        "Human device permission ceiling", "Desktop input with account authority",
        "Desktop frames can be saved",
        "No clipboard, commands or inspection  |  Local console stays locked",
        "Human device only  |  No agents",
    ]
    used = set()
    with console.makefile("rb") as replies:
        for tag, expected in ((b"E", enrollment), (b"A", arm)):
            receipt, lines = json.loads(replies.readline(4096))
            if (not isinstance(receipt, list) or len(receipt) != 16
                    or not all(type(b) is int and 0 <= b < 256 for b in receipt)
                    or bytes(receipt) in used or time.time() >= expires
                    or not isinstance(lines, list) or len(lines) != len(expected)):
                raise ValueError("invalid remote review")
            for i, (line, want) in enumerate(zip(lines, expected)):
                if not (re.fullmatch(want, line) if tag == b"E" and i in (2, 10) else line == want):
                    raise ValueError(f"unexpected remote review line {i}")
            used.add(bytes(receipt))
            console.sendall(tag + bytes(receipt))
        end = b"disconnected\n" if disconnect else b"stopped\n"
        if replies.readline(16) != b"active\n" or replies.readline(16) != end:
            raise ValueError("missing remote activation or stop")


@contextlib.contextmanager
def request_channel(console):
    tag, fds, flags, _ = socket.recv_fds(console, 1, 1, socket.MSG_CMSG_CLOEXEC)
    if len(fds) != 1:
        raise ValueError("missing request channel")
    with socket.socket(fileno=fds[0]) as requests:
        if tag != b"Q" or flags & socket.MSG_CTRUNC or requests.family != socket.AF_UNIX:
            raise ValueError("invalid request channel")
        yield requests


class DriverCancelled(ValueError):
    """A terminal window driver result on the private owner channel."""


# Cancellation causes in sophia-driver-files.md. Never forward other console bytes.
DRIVER_CAUSES = {
    b"cancelled 1\n": "not_targetable",
    b"cancelled 2\n": "protected",
    b"cancelled 3\n": "epoch_changed",
    b"cancelled 4\n": "grant_ended",
    b"cancelled 5\n": "target_retired",
    b"cancelled 6\n": "expired",
    b"cancelled 7\n": "unavailable",
}


def review(console, actions, previous=None, *, relay=False, disconnect=False, window=False, native=False,
           frames=False, desktop=False, launch=False, capture=False, toggle=None, clipboard=None, bridge=None,
           role=None, prior_grant=None, prior_keys=(), application=None):
    """The invocation preauthorizes this fixture only, for the exact named actions."""
    commands = sorted(set(actions))
    if (native and not window) or (window and (commands or relay or disconnect)):
        raise ValueError("window input takes no actions or relay")
    if toggle and (toggle not in TOGGLE_NOTICE or not native):
        raise ValueError("a toggle grant needs the native window and one known right")
    if clipboard and (clipboard not in CLIPBOARD_FIELD or not native or toggle):
        raise ValueError("a clipboard transfer requires a native window and one direction")
    notice = CLIPBOARD_NOTICE.get(clipboard) or TOGGLE_NOTICE.get(toggle)
    if (frames or desktop) and (window or commands or relay or disconnect):
        raise ValueError("desktop access takes no actions, relay or window")
    if capture and (window or frames or desktop or commands or relay or disconnect or launch):
        raise ValueError("one screenshot takes no other grant")
    if launch and (window or frames or desktop or commands or relay or disconnect):
        raise ValueError("a launch takes no actions, relay or other grant")
    target = NATIVE_WINDOW if native else TRIAL_WINDOW
    operator = frames or desktop or launch or capture
    scoped = window or operator
    screenshot = "One screenshot | can save ordinary app pixels | no stream, input, commands or clipboard"
    warning = DESKTOP_WARNING if frames else INPUT_WARNING
    source = ({"ssh_host_sha256": list(TRIAL_HOST)} if relay else
              {"principal": 42, "namespace": 5 if launch else target["driver_namespace"] if scoped else 3,
               "audience": 42})
    agent, credential, key = 42, 1, TRIAL_KEY
    resumed_attempt = 5 if role == "reader" else 3
    if role == "capture":
        if not (capture and bridge and prior_grant and len(prior_keys) == 1):
            raise ValueError("missing input grant")
        agent, credential = 43, 3
        source = {"principal": agent, "namespace": 5, "audience": agent}
    if role == "writer":
        agent, credential, key = 43, 3, WRITER_KEY
        source = {"principal": 43, "namespace": 4, "audience": 43}
    # A window, frame or launch grant carries no inspection generation.
    no_view = scoped or (bridge and bridge.mode in ("commands", "invoke"))
    numbers = ("session", "catalog", "expires") if no_view else ("session", "inspection", "catalog", "expires")
    # The next agent's review can immediately follow the first stop.
    interactive = bridge and bridge.interactive
    more = role in ("reader", "writer") or application or interactive or (bridge and bridge.followup)
    with console.makefile("rb", buffering=0 if more else -1) as replies:
        if interactive and previous:
            key = bridge.key
            resumed_attempt = bridge.grant + 1
        elif bridge:
            key = bridge.launched(replies)
            if key in prior_keys:
                raise ValueError("reused input key")
        policy = None
        earlier = previous or prior_grant
        receipts = earlier[1].copy() if earlier else set()
        enrolled = previous is not None
        if application:
            agent, namespace, credential, enrolled, resumed_attempt = application.admission(bridge, key)
            source = {"principal": agent, "namespace": namespace, "audience": agent}
            receipts = application.receipts.copy()
        client = application.enrollment if application else None
        stages = (("enroll", b"E"), ("admit", b"A"), ("active", b"V"))
        for stage, decision in stages[1:] if enrolled else stages:
            frame = json.loads(replies.readline(4096))
            if not isinstance(frame, dict):
                raise ValueError("invalid review")
            receipt = frame.get("receipt")
            if (not isinstance(receipt, list) or len(receipt) != 16
                    or not all(type(b) is int and 0 <= b < 256 for b in receipt)
                    or bytes(receipt) in receipts
                    or not all(type(frame.get(k)) is int and 0 < frame[k] < 2**64 for k in numbers)
                    or (no_view and frame.get("inspection", 0) is not None)
                    or frame["expires"] <= time.time()
                    or (frame["expires"] != client.expires_unix if client else frame["expires"] > time.time() + 3600)):
                raise ValueError("unapproved operator or scope")
            receipts.add(bytes(receipt))
            if policy is None:
                policy = {k: frame[k] for k in ("session", "inspection", "catalog", "expires")}
                if application:
                    application.check_policy(bridge.mode, policy)
                if previous is not None:
                    pinned = previous[0] if interactive else dict(previous[0], session=frame["session"])
                    if policy != pinned:
                        raise ValueError("restored policy changed")
                if prior_grant and policy != prior_grant[0]:
                    raise ValueError("agent grants belong to different sessions")
            expected = dict(policy, stage=stage, receipt=receipt, key=key,
                            commands=commands, epoch=0, credential=credential,
                            principal={"agent": agent}, source=source,
                            desktop="Disposable", profile="Operator" if operator else "Isolated",
                            consent="AskEveryTime",
                            attempt=resumed_attempt if enrolled else credential + int(stage != "enroll"),
                            lease=0 if stage == "enroll" else 10000)
            if capture:
                expected["capture"] = "once"
            if frames or desktop:
                expected["desktop_access"] = dict(input=desktop, frames=frames)
            if launch:
                expected["launch_application"] = LAUNCH_APPLICATION
            if window:
                field = CLIPBOARD_FIELD.get(clipboard, "window_semantics" if toggle else "window_input")
                expected[field] = "ask-every-time" if stage == "enroll" else target
            if toggle:
                expected["toggle"] = toggle
            # Match JSON types as well as values. Python equates true and 1.
            if json.dumps(frame, sort_keys=True) != json.dumps(expected, sort_keys=True):
                raise ValueError("unapproved operator or scope")
            if stage == "enroll":
                print(f"Disposable desktop | test agent {agent} |", "operator" if operator else "isolated",
                      "| one invocation")
                print(f"Key {key} expires at Unix time {frame['expires']}")
                if capture:
                    print(f"Policy {frame['catalog']} | no WM inspection | no actions")
                    print(screenshot, flush=True)
                elif launch:
                    print(f"Policy {frame['catalog']} | no WM inspection | no actions")
                    print(LAUNCH_NOTICE, flush=True)
                elif desktop:
                    print(f"Policy {frame['catalog']} | no WM inspection | no actions")
                    print(warning, flush=True)
                elif frames:
                    print(f"Policy {frame['catalog']} | no WM inspection | no actions")
                    print("Desktop frames | the peer can read and save ordinary desktop frames"
                          " | no input or command grant", flush=True)
                elif window:
                    print(f"Policy {frame['catalog']} | no WM inspection | no actions")
                    print(notice + " | target reviewed before access" if notice else
                          "Window input | each target reviewed before access", flush=True)
                else:
                    print(f"Policy {frame['catalog']} | WM inspection {frame['inspection']}")
                    print("Permitted actions", *commands, flush=True)
            elif stage == "admit" and window:
                w = target
                print(f"Window {w['target']} | application session {w['application_session']}"
                      f" | namespace {w['namespace']} | seat {w['seat']}")
                print(f"Driver {w['driver']} | namespace {w['driver_namespace']}")
                print("Verified for up to 10 seconds |", notice if notice else
                      "keys, buttons and drag to this window only | no actions, capture or clipboard",
                      flush=True)
            elif stage == "admit" and capture:
                print("Verified for up to 10 seconds |", screenshot, flush=True)
            elif stage == "admit" and launch:
                print("Verified for up to 10 seconds |", LAUNCH_NOTICE, flush=True)
            elif stage == "admit" and desktop:
                print("Verified for up to 10 seconds |", warning, flush=True)
            elif stage == "admit" and frames:
                print("Verified for up to 10 seconds | the peer can read and save ordinary desktop"
                      " frames | no input or command grant", flush=True)
            elif stage == "admit":
                print("Verified for up to 10 seconds | no typing, capture or clipboard", flush=True)
            else:
                print(f"CONTROL ARMED | test agent {agent} | Ctrl+C ends this disposable run", flush=True)
            console.sendall(decision + bytes(receipt))
        if replies.readline(16) != b"active\n":
            raise ValueError("no grant confirmation")
        print(f"CONTROL ACTIVE | test agent {agent} | Ctrl+C ends this disposable run", flush=True)
        if interactive:
            with request_channel(console) as requests, requests.makefile("rb") as results:
                bridge.interact(requests, results)
        end = replies.readline(16)
        if (window and not native and bridge and bridge.mode == "input" and bridge.application
                and end in DRIVER_CAUSES):
            raise DriverCancelled(DRIVER_CAUSES[end])
        if end != (b"disconnected\n" if disconnect else b"stopped\n"):
            raise ValueError("no stop confirmation")
        if bridge and not bridge.interactive:
            bridge.receive(replies)
        print("CONTROL STOPPED", flush=True)
        return policy, receipts


def two_agents_passed(log):
    """Keep each focus sequence and revocation verdict inside its own checkpoint."""
    parts = re.split(r"^operator_trial checkpoint=committed round=[01]$", log, flags=re.MULTILINE)
    if len(parts) != 3:
        return False
    stop = "operator_trial stop=pass"
    pending = "operator_trial writer=pending"
    removed = "operator_trial writer=removed"
    closed = "operator_trial writer=closed"
    refused = "operator_trial writer=refused admission=denied reenroll=denied replacement=denied rename=denied"
    before = [stop, pending, closed, removed, stop]
    for session, focus, verdicts in zip(parts, ("ABABA", "ABA", ""), (before, [refused, stop], [])):
        evidence = [line for line in session.splitlines()
                    if line.startswith(("operator_trial writer=", "operator_trial stop="))]
        if (re.findall(r"^operator_window (.)$", session, re.MULTILINE) != list(focus)
                or evidence != verdicts):
            return False
    return True


def clean_rounds(log, rounds, x11_window=False):
    """Each checkpoint needs its own application checks, health and cleanup."""
    health = ("sophia_live_session_health schema=1 status=clean protocol_errors=0 pending_wm=0"
              " pending_actions=0 pending_input=0 wm_degraded=false")
    cleanup = ("sophia_live_session_cleanup schema=1 status=clean app_groups=0 frontend_workers=0"
               " namespace=revoked xauthority=removed")
    discovery = ["operator_xtest status=absent"] if x11_window else []
    prefix = ("operator_xtest ", "sophia_live_session_health ", "sophia_live_session_cleanup ",
              "operator_trial checkpoint=")
    return [line for line in log.splitlines() if line.startswith(prefix)] == [
        line for i in range(rounds)
        for line in (*discovery, health, cleanup, f"operator_trial checkpoint=committed round={i}")
    ]


def window_passed(log, rounds, stop, edit=False, display_loss=None):
    """Require the application, peer and host records for this exact mode."""
    lines = log.splitlines()
    witness = "operator_window_driver status=pass" + (f" revoked={stop}" if stop else "")
    if edit:
        witness = "operator_edit_witness status=pass target=B source=keys length=3 clicks=1 drags=1"
    applied = {None: 11 if edit else 5, "key": 1, "drag": 3}[stop]
    cause = f"display=supplied-{display_loss}" if display_loss else "takeover=supplied-pause"
    host = (f"operator_trial window_input=pass applied={applied}"
            + (f" revoked={stop} {cause}" if stop else "")
            + f" origin=synthetic grant=1 target={TRIAL_WINDOW['target']}")
    return ([line for line in lines if line.startswith(("operator_window_driver ", "operator_edit_witness "))] == [witness] * rounds
            and [line for line in lines if line.startswith("operator_trial window_peer=")]
            == ["operator_trial window_peer=exited"] * rounds
            and [line for line in lines if line.startswith("operator_trial window_input=")] == [host] * rounds)


def toggle_lines(right, role="toggle"):
    return [f"operator_{role}_witness status=pass target=B right={right}",
            f"operator_trial {role}_peer=exited right={right}",
            f"operator_trial {role}=pass grant=1 target={NATIVE_WINDOW['target']} right={right}"]


def toggle_passed(log, rounds, right, role="toggle"):
    """One matching native verdict per peer and round, without any other grant."""
    sessions = log.split("operator_trial checkpoint=committed")
    prefixes = (f"operator_{role}_witness ", f"operator_trial {role}_peer=", f"operator_trial {role}=")
    other = "clipboard" if role == "toggle" else "toggle"
    return (len(sessions) == rounds + 1
            and all([line for line in session.splitlines() if line.startswith(prefix)] == [exact]
                    for session in sessions[:-1]
                    for prefix, exact in zip(prefixes, toggle_lines(right, role)))
            and not any(line.startswith(prefixes) for line in sessions[-1].splitlines())
            and not any(line.startswith((
                f"operator_{other}_witness ", f"operator_trial {other}",
                "operator_window_driver ", "operator_trial window_", "operator_desktop_witness ",
                "operator_trial desktop_", "operator_trial capture_peer=", "operator_trial frame_peer=", "operator_launch_witness ",
                "operator_trial launch")) for line in log.splitlines()))


def desktop_lines(stop=None, keys=False, display_loss=None):
    """The peer, host and witness verdicts. A stop lands while the fifth event, a motion, is pending."""
    cause = f" display=supplied-{display_loss}" if display_loss else " takeover=supplied-motion"
    if stop == "expiry":
        cause = " lease=expired"
    cut = " interrupted=drag" if stop else ""
    return ["operator_trial input_peer=exited" if keys else "operator_trial desktop_peer=exited",
            f"operator_trial desktop_input=pass applied={2 if keys else 4 if stop else 6} origin=synthetic grant=1{cut}"
            + (cause if stop else ""),
            f"operator_desktop_witness status=pass target=B{cut}"]


def desktop_passed(log, rounds, stop=None, keys=False, display_loss=None):
    """Each verdict once per round, for this exact mode, and no other verdict."""
    lines = log.splitlines()
    prefixes = (("operator_trial desktop_peer=", "operator_trial input_peer=", "operator_trial frame_peer="),
                "operator_trial desktop_input=", "operator_desktop_witness ")
    return all([line for line in lines if line.startswith(prefix)] == [exact] * rounds
               for prefix, exact in zip(prefixes, desktop_lines(stop, keys, display_loss)))


LAUNCH_LINES = ["operator_trial launch_peer=exited",
                f"operator_trial launch=started grant=1 application={LAUNCH_APPLICATION}",
                "operator_launch_witness status=pass target=C"]


def launch_passed(log, rounds, *, peer=True):
    """Each launch verdict once per round, no other launch verdict and no desktop verdict."""
    lines = log.splitlines()
    prefixes = ("operator_trial launch_peer=", "operator_trial launch=", "operator_launch_witness ")
    return (all([line for line in lines if line.startswith(prefix)] == ([exact] * rounds if i or peer else [])
                for i, (prefix, exact) in enumerate(zip(prefixes, LAUNCH_LINES)))
            and not any(line.startswith(("operator_desktop_witness ", "operator_trial desktop_",
                                         "operator_trial capture_peer=", "operator_trial frame_peer=")) for line in lines))


def frames_drained(log, rounds, desktop, stop=None, launch=False, keys=False, display_loss=None,
                   single=False, launch_peer=True):
    sessions = log.split("operator_trial checkpoint=committed")
    if len(sessions) != rounds + 1:
        return False
    for session in sessions[:-1]:
        layouts = re.findall(r"^sophia_live_wm schema=1 status=layout_committed transaction=\d+ surfaces=(\d+) ",
                             session, re.MULTILINE)
        if single and set(layouts) != {"0", "1"}:
            return False
        if (not single and "2" not in layouts) or layouts[-1] != "0":
            return False
        if desktop and not desktop_passed(session, 1, stop, keys, display_loss):
            return False
        # The launched window joins the two startup windows in the same Session.
        if launch and ("3" not in layouts or not launch_passed(session, 1, peer=launch_peer)):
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


def remote_policy(probe):
    service = probe / "sophia-remote"
    service.write_text("auth required pam_permit.so\naccount required pam_permit.so\n")
    service.chmod(0o600)
    return service


def run(probe, args, bridge=None):
    # The toggle trial reuses the native window trial. Only the right and the peer differ.
    toggle = args.toggle if args.semantic_peer else None
    clipboard = args.clipboard
    preview = bool(bridge and bridge.preview)
    window = bool(args.window_peer or toggle or clipboard or preview or (bridge and bridge.mode == "input"))
    native = bool(args.native_peer)
    mode = bridge.mode if bridge else None
    keys = bool(args.input_peer or mode == "scroll")
    desktop = bool(args.desktop_peer) or keys
    capture = bool(args.capture_peer or mode == "capture")
    frames = bool(args.frame_peer or args.desktop_peer or mode == "frames")
    remote = bool(args.desktop_peer and args.ssh_relay)
    client = bridge.enrollment if preview else None
    expires = client.expires_unix if client else int(time.time()) + 300
    custody = client.binds if client else ["--tmpfs", "/custody"]
    launch = bool(args.launch_peer or mode == "launch")
    # The launch trial starts the frame witness as the frame trials do.
    confined = frames or desktop or launch or capture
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
                        f"tools/probes/operator_{witness}.c", "-lX11",
                        *(["-lcrypto"] if witness == "window" else []), "-o", workload], check=True)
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
    elif (window and not native) or frames or desktop or capture:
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
        focus = """#!/bin/sh
timeout -k 1s 4s /windows 2>/tmp/witness
case $? in 0|124) touch /tmp/workload-done ;; esac
"""
        if bridge and bridge.interactive:
            focus = f"""#!/bin/sh
timeout -k 1s {10 * bridge.grants - 1}s /windows 2>/tmp/witness &
pid=$!
while [ ! -f /tmp/end-focus ]; do sleep 0.05; done
kill -TERM "$pid" || exit 1
wait "$pid"
if [ $? = 143 ]; then touch /tmp/workload-done; fi
"""
        (probe / "focus").write_text(focus)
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
    limit = max(25, 10 * bridge.grants + 10) if bridge else 25
    cmd = [
        "timeout", "-k", "3s", f"{limit}s", "bwrap", "--die-with-parent", "--new-session",
        "--unshare-user", "--unshare-all",
        "--uid", "0", "--gid", "0", "--cap-add", "CAP_SETFCAP",
        "--ro-bind", "/usr", "/usr", "--ro-bind-try", "/nix/store", "/nix/store",
        "--ro-bind", "/etc/ld.so.cache", "/etc/ld.so.cache",
        "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib64", "/lib64",
        "--symlink", "usr/bin", "/bin", "--dev", "/dev", "--proc", "/proc",
        "--tmpfs", "/tmp", *custody, "--tmpfs", "/helper", "--tmpfs", "/etc/pam.d",
        "--ro-bind", probe, "/probe", "--ro-bind", host, "/build/trial",
        "--ro-bind", agent, "/build/operator-agent",
        "--ro-bind", args.wm, "/build/wm",
        # The X witness reads the expected stop from its own name.
        "--ro-bind", workload, "/build/native-peer" if native else
        ("/windows-input" if keys else "/windows-edit" if args.edit else
         f"/windows-{args.stop_during}" if args.stop_during else "/windows"),
        "--ro-bind", build / "sophia", "/build/sophia",
        "--ro-bind", build / "sophia-factotum", "/build/sophia-factotum",
        "--ro-bind", build / "sophia-factotum-pam", "/build/pam",
        "--chdir", "/tmp", "--clearenv", "--setenv", "PATH", "/usr/bin:/bin",
        "--setenv", "LANG", "C.UTF-8", "--setenv", "USER", "trial",
        "--setenv", "SOPHIA_TRIAL_ACTIONS", json.dumps(args.action),
        "--setenv", "TRIAL_EXPIRES", str(expires),
        "--setenv", "BRIDGE_CLIENT", "1" if client else "",
        "--setenv", "SOPHIA_TRIAL_RESTART", "1" if args.restart else "0",
        "--setenv", "SOPHIA_TRIAL_TWO_AGENTS", "1" if args.two_agents else "0",
        "--setenv", "SOPHIA_TRIAL_DISCONNECT", "1" if args.disconnect else "0",
        "--setenv", "SOPHIA_TRIAL_STOP_DURING", args.stop_during or "",
        "--setenv", "SOPHIA_TRIAL_EXPIRE", "1" if args.expire else "0",
        "--setenv", "SOPHIA_TRIAL_DISPLAY_LOSS", args.display_loss or "",
        "--setenv", "SOPHIA_TRIAL_TOGGLE", toggle or "",
        "--setenv", "SOPHIA_TRIAL_CLIPBOARD", clipboard or "",
        "--setenv", "SOPHIA_TRIAL_EDIT", "1" if args.edit else "",
        "/bin/bash", "-ec", """
umask 077
export XDG_RUNTIME_DIR=/tmp/runtime HOME=/tmp/home XDG_CONFIG_HOME=/tmp/config
export XDG_STATE_HOME=/tmp/state XDG_CACHE_HOME=/tmp/cache
install -m 755 /build/pam /helper/pam
printf 'auth required pam_deny.so\naccount required pam_deny.so\n' >/etc/pam.d/sophia-lock
exec /build/trial launch
""",
    ]
    if bridge:
        bridge.configure(cmd, probe)
    if args.ssh_relay:
        # The SSH client and the remote PAM helper each resolve their own uid 0.
        (probe / "passwd").write_text("trial:x:0:0::/tmp:/bin/false\n")
        if remote:
            print("Disposable SSH desktop with simulated lock and PAM verdict |", DESKTOP_WARNING, flush=True)
            pos = cmd.index("--chdir")
            cmd[pos:pos] = ["--ro-bind", remote_policy(probe), "/etc/pam.d/sophia-remote",
                            "--ro-bind", probe / "passwd", "/etc/passwd"]
        pos = cmd.index("--chdir")
        cmd[pos:pos] = ["--ro-bind", args.ssh_relay, "/build/ssh-relay"]
    for peer, target in ((args.command_peer, "command-peer"), (args.observe_peer, "observe-peer"),
                         (args.window_peer, "window-peer"), (args.frame_peer, "frame-peer"),
                         (args.desktop_peer, "desktop-peer"), (args.launch_peer, "launch-peer"),
                         (args.input_peer, "input-peer"), (args.capture_peer, "capture-peer"),
                         (args.semantic_peer, "semantic-peer"), (args.clipboard_peer, "clipboard-peer")):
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
    stops = 1
    owner, child = socket.socketpair()
    with owner, child, tempfile.TemporaryFile() as output:
        with subprocess.Popen(cmd, stdin=child, stdout=output, stderr=subprocess.STDOUT) as process:
            child.close()
            owner.settimeout(12)
            try:
                role = "reader" if args.two_agents else None
                actions = args.action[:1] if args.two_agents else args.action
                if preview:
                    bridge.run(owner)
                    stops = bridge.reviews
                else:
                    first = remote_review(owner, expires, args.disconnect, args.expire) if remote else review(
                        owner, actions, relay=bool(args.ssh_relay), role=role, disconnect=args.disconnect,
                        window=window, native=native, frames=frames, bridge=bridge, desktop=desktop,
                        launch=launch, capture=capture, toggle=toggle, clipboard=clipboard)
                if bridge and bridge.followup:
                    review(owner, [], capture=True, role="capture", bridge=bridge.followup,
                           prior_grant=first, prior_keys=(bridge.key,))
                    stops += 1
                if bridge and bridge.interactive:
                    while bridge.renewing:
                        bridge.grant += 1
                        first = review(owner, actions, first, bridge=bridge)
                if args.two_agents:
                    first = review(owner, args.action, role="writer", prior_grant=first)
                if args.restart:
                    review(owner, actions, first, role=role, relay=bool(args.ssh_relay), window=window, native=native,
                           frames=frames, desktop=desktop, launch=launch, capture=capture, toggle=toggle, clipboard=clipboard)
            except (OSError, ValueError, KeyError, TypeError, KeyboardInterrupt) as error:
                owner.close()
                process.wait()
                if isinstance(error, DriverCancelled):
                    raise
                output.seek(0)
                if not bridge:
                    print(output.read().decode(errors="replace"), file=sys.stderr)
                raise SystemExit(f"desktop check failed during review ({error})") from error
        output.seek(0)
        log = output.read().decode()
    focus = re.findall(r"^operator_window (.)$", log, re.MULTILINE)
    rounds = 2 if args.restart else 1
    expected = (list("ABC") if launch else ["AB"[i % 2] for i in range(2 + len(args.action))]) * rounds
    required = ["status=bounded_complete display=:95 "]
    if not args.two_agents and not bridge:
        required.append("operator_trial stop=pass")
    if bridge:
        if (process.returncode or not clean_rounds(log, 1, x11_window=window and not native and not bridge.application)
                or log.splitlines().count("operator_trial stop=pass") != stops
                or any(log.count(check) != 1 for check in required)
                or (native and log.count("operator_trial native_peer=exited") != 1)
                or ((confined or bridge.followup or (preview and bridge.captures))
                    and not frames_drained(log, 1, False, single=bridge.application, launch=launch, launch_peer=False))):
            raise ValueError("incomplete agent session")
        return bridge.verified(log, focus)
    if args.ssh_relay:
        required.append("operator_trial ssh_relay=pass")
    if remote:
        required.extend(["operator_trial remote_cover=pass runtime=session input_epoch=applied ordinary_injection=closed",
                         "operator_trial remote_pam=submitted",
                         "operator_trial remote=active holder=human42 pam=fixture outputs=1 heads=2 console=locked",
                         "operator_trial remote=stopped console=locked"])
        if args.expire:
            required.append("operator_trial remote=expired relay_live_at_deadline=true console=locked")
        elif args.stop_during:
            required.append("operator_trial remote=interrupted console=locked")
    if args.command_peer:
        required.append("operator_trial command_peer=exited")
    if args.observe_peer:
        required.append("operator_trial sdk_inspection=pass")
    if native:
        required.append("operator_trial native_peer=exited")
    if capture:
        required.extend(["operator_trial capture_peer=exited", "profile=operator access=Capture consent=once"])
    if frames and not desktop:
        required.append("operator_trial frame_peer=exited")
    desktop_stop = "expiry" if args.expire else args.stop_during
    lost = log.count("operator_trial transport_lost=pass retained_streams=2")
    if args.two_agents:
        expected = list("ABABA") + list("ABA")
    witnessed = two_agents_passed(log) if args.two_agents else focus == expected
    if (process.returncode or not witnessed or lost != int(args.disconnect)
            or not clean_rounds(log, rounds, x11_window=window and not native)
            or "operator_window_driver status=fail" in log
            or "operator_toggle_witness status=fail" in log
            or (toggle and not toggle_passed(log, rounds, toggle))
            or (clipboard and not toggle_passed(log, rounds, clipboard, "clipboard"))
            or ("operator_edit_witness " in log and not args.edit)
            or (args.window_peer and (not window_passed(log, rounds, args.stop_during, args.edit, args.display_loss)
                or any(not window_passed(session, 1, args.stop_during, args.edit, args.display_loss)
                       for session in log.split("operator_trial checkpoint=committed")[:-1])))
            or (desktop and not desktop_passed(log, rounds, desktop_stop, keys, args.display_loss))
            or ((frames or desktop or capture) and not frames_drained(
                log, rounds, desktop, desktop_stop, keys=keys, display_loss=args.display_loss))
            or (launch and not frames_drained(log, rounds, False, launch=True))
            or any(log.count(check) != rounds for check in required)):
        print(log, file=sys.stderr)
        raise SystemExit(f"desktop check failed (exit {process.returncode}, focus {focus}, expected {expected})")
    for line in log.splitlines():
        if line.startswith(("operator_trial ", "operator_desktop_witness ", "operator_launch_witness ",
                            "operator_toggle_witness ", "operator_clipboard_witness ", "operator_edit_witness ", "operator_xtest ",
                            "sophia_live_session_health ", "sophia_live_session_cleanup ")):
            print(line)
    print("Native" if native else "X11", "focus sequence verified", " ".join(focus))
    if toggle:
        print("Toggle verified |", TOGGLE_NOTICE[toggle])
    elif clipboard:
        print("Clipboard verified |", CLIPBOARD_NOTICE[clipboard])
    elif launch:
        print("Launch verified |", LAUNCH_NOTICE)
    elif desktop and args.stop_during:
        print("Desktop stop verified | four synthetic events applied, stopped with a motion pending"
              " | window B received only the cleanup release after the press")
    elif args.display_loss:
        print(f"Window stop verified | supplied indicator display {args.display_loss}"
              f" during {args.stop_during} | only the cleanup release reached B after the press")
    elif args.stop_during == "key":
        print("Window stop verified | key down, then only its cleanup release, reached window B")
    elif args.stop_during == "drag":
        print("Window stop verified | key, button down, then only its cleanup release at the"
              " press, reached window B")
    elif args.edit:
        print("Window edit verified | application mapped three keys, toggled once and moved a marker")
    elif window:
        print("Window input verified | key, button and drag reached window B only")
    elif keys:
        print("Desktop input verified | key press and release reached window B | no frame grant")
    elif desktop:
        print("Desktop input verified | six synthetic events applied and witnessed"
              " | no command or clipboard grant")
    elif capture:
        print("Capture peer exited | one screenshot only")
    elif frames:
        print("Frame peer exited | frames grant only | no input or command grant")


def arguments():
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
    parser.add_argument("--two-agents", action="store_true",
                        help="with --restart and two focus actions, revoke the agent allowed both")
    parser.add_argument("--edit", action="store_true",
                        help="with --window-peer, verify application editing, click and drag effects")
    parser.add_argument("--disconnect", action="store_true",
                        help="cut SSH after the first workload with copies of both streams held open")
    peers.add_argument("--window-peer", type=executable,
                       help="SDK peer that drives one reviewed window in a confined namespace")
    peers.add_argument("--capture-peer", type=executable,
                       help="SDK peer that reads one ordinary desktop image without streaming")
    peers.add_argument("--frame-peer", type=executable,
                       help="SDK peer that reads ordinary desktop frames with no input or command grant")
    peers.add_argument("--input-peer", type=executable,
                       help="SDK peer with desktop input only, no frame, command or clipboard grant")
    peers.add_argument("--desktop-peer", type=executable,
                       help="SDK peer with desktop input and ordinary frames, no command or clipboard grant")
    peers.add_argument("--launch-peer", type=executable,
                       help="SDK peer that starts one registered confined application once, no other grant")
    peers.add_argument("--clipboard-peer", type=executable,
                       help="SDK peer for a single one-way text transfer with the native witness")
    parser.add_argument("--clipboard", choices=tuple(CLIPBOARD_NOTICE),
                        help="copy from the reviewed window or paste into it")
    peers.add_argument("--semantic-peer", type=executable,
                       help="SDK peer that reads, or with --toggle activate flips, one toggle of the"
                       " reviewed native window. No input grant")
    parser.add_argument("--toggle", choices=tuple(TOGGLE_NOTICE),
                        help="the single right granted to --semantic-peer")
    parser.add_argument("--native-peer", type=executable,
                        help="trusted native application witness for input, toggle or clipboard")
    parser.add_argument("--stop-during", choices=("key", "drag"),
                        help="with --window-peer, stop the grant while a key or button is held."
                        " With --desktop-peer, drag only")
    parser.add_argument("--expire", action="store_true",
                        help="let the locked SSH lease expire with a drag motion pending")
    parser.add_argument("--display-loss", choices=("rebind", "suspend"),
                        help="simulate rebind or suspend and resume on the indicator display only"
                        " during a window or locked SSH desktop stop check")
    parser.add_argument("action", nargs="*", help="one to eight policy actions, each must switch focus")
    return parser


if __name__ == "__main__":
    parser = arguments()
    options = parser.parse_args()
    if options.two_agents and (not options.restart or options.ssh_relay or options.command_peer
                               or options.observe_peer or len(options.action) != 2
                               or len(set(options.action)) != 2):
        parser.error("--two-agents needs --restart and two distinct local focus actions")
    if options.expire and not (options.desktop_peer and options.ssh_relay and options.stop_during == "drag"
                               and not options.disconnect and not options.display_loss):
        parser.error("--expire requires --desktop-peer --ssh-relay --stop-during drag without other interruptions")
    if options.display_loss and not (options.stop_during and (
            options.window_peer or (options.desktop_peer and options.ssh_relay))):
        parser.error("--display-loss needs --stop-during and either --window-peer or a locked SSH desktop")
    if options.edit and (not options.window_peer or options.stop_during):
        parser.error("--edit requires --window-peer without --stop-during")
    if options.disconnect and not options.ssh_relay:
        parser.error("--disconnect requires --ssh-relay")
    if bool(options.semantic_peer) != bool(options.toggle):
        parser.error("--semantic-peer and --toggle come together")
    if bool(options.clipboard_peer) != bool(options.clipboard):
        parser.error("--clipboard-peer and --clipboard come together")
    if options.semantic_peer or options.clipboard_peer:
        if (not options.native_peer or options.action or options.ssh_relay or options.workload
                or options.stop_during):
            parser.error("toggle and clipboard require --native-peer and take no actions, --ssh-relay,"
                         " --workload or --stop-during")
    elif options.window_peer:
        if options.action or options.ssh_relay or options.workload:
            parser.error("--window-peer takes no actions, --ssh-relay or --workload")
    elif options.native_peer or (options.stop_during
                                 and not (options.desktop_peer and options.stop_during == "drag")):
        parser.error("--native-peer requires --window-peer. --stop-during requires --window-peer,"
                     " or drag with --desktop-peer")
    elif options.ssh_relay and options.desktop_peer:
        if options.action or options.workload or options.restart:
            parser.error("remote desktop needs one trial without other workloads")
        if options.stop_during and options.disconnect:
            parser.error("choose local takeover or SSH disconnect")
    elif options.capture_peer or options.frame_peer or options.input_peer or options.desktop_peer or options.launch_peer:
        if options.action or options.ssh_relay or options.workload:
            parser.error("desktop trials take no actions, --ssh-relay"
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
