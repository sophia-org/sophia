#!/usr/bin/python3 -IS
"""Hold one fixed input or command grant on a disposable desktop, then choose how it ends.

Prints a held line once every party agrees. A command is queued only after the choice. Reads
{"op":"pause"}, motion, revoke or lock within five seconds. Anything else fails.
"""
import argparse
import contextlib
import io
import json
import os
from pathlib import Path
import re
import runpy
import sys
import tempfile
import time

agent = runpy.run_path(str(Path(__file__).with_name("disposable_agent.py")))
trial, require = agent["trial"], agent["require"]
APPLIED = {"key": 1, "drag": 3, "command": 0}
CAUSES = {"pause": b"\1", "motion": b"\2", "revoke": b"\3", "lock": b"\4"}
RENEWS = ("pause", "motion")
PREFIXES = ("operator_trial hold", "operator_hold_agent ", "operator_hold_witness ")


def expected(held, cause):
    """Session, agent and application lines, each in its own order."""
    applied = APPLIED[held]
    host = [f"operator_trial hold=outstanding grant=1 held={held} applied={applied}"]
    if cause == "lock":
        host.append("operator_trial hold_lock=entered cover=none synthetic=closed")
    host.append(f"operator_trial hold=ended grant=1 held={held} applied={applied} cause={cause} pending=grant_ended")
    app = ["pressed", "released", "quiet"]
    if cause in RENEWS:
        host.append(f"operator_trial hold=renewed grant=2 applied={1 if held == 'command' else 2}")
        app += ["next", "quiet"]
    elif cause == "revoke":
        host.append("operator_trial hold=refused admission=denied reenroll=denied replacement=denied rename=denied")
    # A command has no input to release. The focus sequence is its witness.
    app = [] if held == "command" else [PREFIXES[2] + line for line in app]
    return [host, ["operator_hold_agent result=none stream=closed"], app]


def passed(log, held, cause):
    lines = log.splitlines()
    return ("operator_trial status=failed" not in log and cause in CAUSES
            and [[line for line in lines if line.startswith(prefix)] for prefix in PREFIXES] == expected(held, cause))


class Hold(agent["Request"]):
    """One input or command grant and, after a local interruption, one fresh grant."""
    interactive = True
    grants = 2

    def __init__(self, held, command=None):
        require(held in APPLIED and (held == "command") == (command is not None))
        self.mode = "invoke" if command else "input"
        self.actions = [command] if command else []
        self.held = held
        self.cause = None
        self.grant = 1
        self.renewing = False
        self.intent = b""
        self.expected = ""
        self.count = 0
        self.output = sys.stdout

    def configure(self, cmd, probe):
        super().configure(cmd, probe)
        pos = cmd.index("/bin/bash")
        cmd[pos:pos] = ["--setenv", "SOPHIA_TRIAL_HOLD", self.held]
        if not self.actions:
            cmd[pos:pos] = ["--setenv", "SOPHIA_BRIDGE", "hold"]
            cmd[cmd.index("/windows")] = f"/windows-hold-{self.held}"

    def witnessed(self):
        """The application's own report. Never move the shared log offset."""
        fd = self.log.fileno()
        end = time.monotonic() + 2
        while f"{PREFIXES[2]}pressed".encode() not in os.pread(fd, os.fstat(fd).st_size, 0).splitlines():
            require(time.monotonic() < end)
            time.sleep(0.02)

    def interact(self, console, replies):
        if self.grant == 2:
            self.renewing = False
            return
        with agent["deadline"]():
            require(agent["read_exact"](replies, 1) == b"\1")
            if not self.actions:
                self.witnessed()
            print(json.dumps(dict(op="held", held=self.held, applied=APPLIED[self.held],
                                  desktop="disposable", stopped=False)), file=self.output, flush=True)
            request = agent["session_line"]()
            require(type(request) is dict and set(request) == {"op"} and request["op"] in tuple(CAUSES))
            self.cause = request["op"]
            console.sendall(CAUSES[self.cause])
        self.renewing = self.cause in RENEWS

    def verified(self, log, focus):
        # Focus moves once, and only for the second grant's own command.
        moved = ["A"] if self.actions and self.cause in RENEWS else []
        require(focus == ["A", "B"] + moved and passed(log, self.held, self.cause))
        return dict(op="ended", held=self.held, cause=self.cause, desktop="disposable", stopped=True,
                    released=int(not self.actions), replayed=0, regranted=self.cause in RENEWS)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--installed", type=Path, default=Path(__file__).resolve().parent,
                        help="trusted trial installation (default: alongside this executable)")
    parser.add_argument("--wm", required=True)
    parser.add_argument("--layout", required=True)
    parser.add_argument("--hold", choices=tuple(APPLIED), required=True)
    parser.add_argument("--command", help="focus command for --hold command")
    args = parser.parse_args()
    require(re.fullmatch(r"[A-Za-z0-9_-]{1,64}", args.layout))
    require(args.command is None or re.fullmatch(r"[A-Za-z0-9._-]{1,128}", args.command))
    request = Hold(args.hold, args.command)
    options = trial["arguments"]().parse_args(["--installed", str(args.installed), "--wm", args.wm,
                                               "--layout", args.layout, "--", *request.actions])
    with tempfile.TemporaryDirectory() as work, contextlib.redirect_stdout(io.StringIO()):
        result = trial["run"](Path(work), options, request)
    print(json.dumps(result))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, TypeError, KeyError, OSError, RecursionError, SystemExit) as error:
        if isinstance(error, SystemExit) and error.code in (0, 2):
            raise
        print('{"error":"refused_or_unconfirmed"}')
        sys.exit(1)
