#!/usr/bin/env python3
"""Check granted 9P focus actions in a device-hidden disposable Linux Session."""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def build_session():
    subprocess.run(
        ["cargo", "build", "--offline", "--locked", "--features", "sophia-cli/native-session",
         "-p", "sophia-cli", "-p", "sophia-factotum", "-p", "sophia-factotum-pam"], check=True,
    )
    result = subprocess.run(
        ["cargo", "test", "--offline", "--locked", "--features", "native-session",
         "-p", "sophia-session", "--lib", "--no-run", "--message-format=json"],
        stdout=subprocess.PIPE,
    )
    host = None
    for record in map(json.loads, result.stdout.splitlines()):
        if record["reason"] == "compiler-message":
            print(record["message"]["rendered"], file=sys.stderr)
        if record.get("executable") and record["target"]["name"] == "sophia_session":
            host = record["executable"]
    result.check_returncode()
    if not host:
        raise SystemExit("missing Session test host")
    return host


def run(probe, args):
    build = Path(os.environ["CARGO_TARGET_DIR"]) / "debug"
    host = build_session()
    workload = args.workload or probe / "windows"
    if not args.workload:
        subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror",
                        "tools/probes/operator_focus.c", "-lX11", "-o", workload], check=True)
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
        "--tmpfs", "/tmp", "--tmpfs", "/helper", "--tmpfs", "/etc/pam.d",
        "--ro-bind", probe, "/probe", "--ro-bind", host, "/build/trial",
        "--ro-bind", args.wm, "/build/wm", "--ro-bind", workload, "/windows",
        "--ro-bind", build / "sophia", "/build/sophia",
        "--ro-bind", build / "sophia-factotum", "/build/sophia-factotum",
        "--ro-bind", build / "sophia-factotum-pam", "/build/pam",
        "--chdir", "/tmp", "--clearenv", "--setenv", "PATH", "/usr/bin:/bin",
        "--setenv", "LANG", "C.UTF-8", "--setenv", "USER", "trial",
        "--setenv", "SOPHIA_TRIAL_ACTIONS", json.dumps(args.action),
        "/bin/bash", "-ec", """
umask 077
mkdir /tmp/{runtime,config,home,cache,state}
export XDG_RUNTIME_DIR=/tmp/runtime HOME=/tmp/home XDG_CONFIG_HOME=/tmp/config
export XDG_STATE_HOME=/tmp/state XDG_CACHE_HOME=/tmp/cache
install -m 755 /build/pam /helper/pam
printf 'auth required pam_deny.so\naccount required pam_deny.so\n' >/etc/pam.d/sophia-lock
/build/trial --ignored --exact live_session::tests::operator_desktop::delegated_desktop --nocapture
test -f /tmp/workload-done
cat /tmp/witness
""",
    ]
    result = subprocess.run(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, text=True)
    log = result.stdout
    focus = re.findall(r"^operator_window (.)$", log, re.MULTILINE)
    expected = ["AB"[i % 2] for i in range(2 + len(args.action))]
    required = [
        "operator_trial stop=pass",
        "status=bounded_complete display=:95 ",
        "status=clean protocol_errors=0 pending_wm=0 pending_actions=0 pending_input=0 wm_degraded=false",
        "status=clean app_groups=0 frontend_workers=0 namespace=revoked xauthority=removed",
    ]
    if result.returncode or focus != expected or any(check not in log for check in required):
        print(log, file=sys.stderr)
        raise SystemExit(f"desktop check failed (exit {result.returncode}, focus {focus}, expected {expected})")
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

    parser.add_argument("--wm", type=executable, required=True, help="external 9P window manager")
    parser.add_argument("--workload", type=executable, help="trusted two-window X11 focus witness")
    parser.add_argument("--layout", required=True)
    parser.add_argument("action", nargs="+", help="one to eight policy actions, each must switch focus")
    options = parser.parse_args()
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", options.layout):
        parser.error("invalid layout")
    if len(options.action) > 8 or any(not re.fullmatch(r"[A-Za-z0-9._-]{1,128}", a) for a in options.action):
        parser.error("expected up to eight command names")
    if "CARGO_TARGET_DIR" not in os.environ:
        parser.error("run under cargo-slot sophia")
    os.chdir(Path(__file__).resolve().parents[1])
    with tempfile.TemporaryDirectory() as work:
        run(Path(work), options)
