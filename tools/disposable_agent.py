#!/usr/bin/python3 -IS
"""Bounded JSON on stdin and stdout for one disposable desktop."""
import argparse
import base64
import contextlib
import hashlib
import io
import json
from pathlib import Path
import re
import runpy
import signal
import struct
import sys
import tempfile

trial = runpy.run_path(str(Path(__file__).with_name("check_operator_desktop.py")))
RIGHTS = ("commands", "invoke", "inspect", "type", "click", "drag", "capture", "copy", "paste",
          "launch", "desktop-input", "frames")
KEYS = {letter: code for start, row in ((2, "1234567890"), (16, "qwertyuiop"), (30, "asdfghjkl"),
                                        (44, "zxcvbnm"), (57, " ")) for code, letter in enumerate(row, start)}


def require(ok):
    if not ok:
        raise ValueError("request or evidence refused")


def read_exact(wire, size):
    # The inspection reply precedes a descriptor. Never buffer past its last byte.
    data = bytearray()
    while len(data) < size:
        chunk = wire.read(size - len(data))
        require(chunk)
        data.extend(chunk)
    return bytes(data)


def read_result(wire, limit):
    size = int.from_bytes(read_exact(wire, 4), "little")
    require(0 < size <= limit)
    return read_exact(wire, size)


def unique(fields):
    result = dict(fields)
    require(len(result) == len(fields))
    return result


def point(value):
    require(type(value) is list and len(value) == 2
            and all(type(n) is int and -4096 <= n <= 4096 for n in value))
    return tuple(value)


def editor(events, allowed):
    """Only complete gestures. Independently predict the editor state checked by the app."""
    require(type(events) is list and 1 <= len(events) <= 8)
    records = bytearray()
    text = ""
    clicks = drags = dx = dy = 0

    def emit(kind, pressed, code, xy=(0, 0)):
        records.extend(struct.pack("<HBBIii", 16, kind, pressed, code, *xy))

    for event in events:
        require(type(event) is dict and len(event) == 1)
        kind, arg = next(iter(event.items()))
        require(kind in allowed)
        if kind == "type":
            require(type(arg) is str and 1 <= len(arg) <= 8 and all(c in KEYS for c in arg))
            text += arg
            for char in arg:
                emit(1, 1, KEYS[char])
                emit(1, 0, KEYS[char])
        elif kind == "click":
            at = point(arg)
            clicks += 1
            emit(2, 1, 272, at)
            emit(2, 0, 272, at)
        elif kind == "drag":
            require(type(arg) is list and len(arg) == 2)
            start, end = map(point, arg)
            require(start != end)
            dx += end[0] - start[0]
            dy += end[1] - start[1]
            drags += 1
            emit(2, 1, 272, start)
            emit(3, 0, 0, end)
            emit(2, 0, 272, end)
        else:
            raise ValueError("invalid gesture")
    require(len(records) <= 16 * 16 and len(text) <= 8)
    return records, text.encode() + struct.pack("<IIii", clicks, drags, dx, dy)


def image(data):
    header = re.match(rb"P6\n([0-9]{1,7}) ([0-9]{1,7})\n255\n", data)
    require(header)
    w, h = map(int, header.groups())
    require(0 < w*h <= 4194304 and len(data) == header.end() + w*h*3)
    return dict(width=w, height=h, ppm_base64=base64.b64encode(data).decode())


class Request:
    interactive = False
    preview = False
    grants = 1
    application = False
    followup = None

    def __init__(self, request, allowed, commands):
        require(type(request) is dict and type(request.get("op")) is str)
        self.mode = op = request["op"]
        self.actions = []
        self.intent = b""
        self.expected = ""
        self.count = 0
        if op == "scroll":
            require("desktop-input" in allowed and set(request) == {"op", "at", "delta"})
            at, delta = point(request["at"]), point(request["delta"])
            require(min(at) >= 0 and delta in ((0, 120), (0, -120), (120, 0), (-120, 0)))
            self.intent = struct.pack("<iiii", *at, *delta)
            return
        require(op == "input" or (op in allowed and op not in ("type", "click", "drag", "desktop-input")))
        field = {"invoke": "command", "input": "events", "paste": "text"}.get(op)
        fields = {"op", field} if field else {"op"}
        if op == "input" and "capture" in request:
            require(request["capture"] is True)
            fields.add("capture")
            self.followup = Request({"op": "capture"}, allowed, commands)
        require(set(request) == fields)
        if op == "commands":
            require(commands)
            self.actions = sorted(commands)
        elif op == "invoke":
            require(request["command"] in commands)
            self.actions = [request["command"]]
        elif op == "input":
            self.intent, state = editor(request["events"], allowed)
            self.expected = hashlib.sha256(state).hexdigest()
            self.count = len(self.intent) // 16
        elif op == "paste":
            require(type(request["text"]) is str)
            self.intent = request["text"].encode()
            require(0 < len(self.intent) <= 4096)
            self.expected = hashlib.sha256(self.intent).hexdigest()

    def configure(self, cmd, probe):
        path = probe / "intent"
        path.write_bytes(self.intent)
        pos = cmd.index("--chdir")
        cmd[pos:pos] = ["--ro-bind", path, "/build/intent"]
        pos = cmd.index("/bin/bash")
        capture = "capture" in self.allowed if self.preview else bool(self.followup)
        cmd[pos:pos] = ["--setenv", "SOPHIA_BRIDGE", "input" if self.preview else self.mode,
                        "--setenv", "BRIDGE_INSPECT", "1" if self.preview else "",
                        "--setenv", "BRIDGE_GRANTS", str(self.grants),
                        "--setenv", "BRIDGE_COUNT", str(self.count) if self.count else "",
                        "--setenv", "BRIDGE_EXPECT", "" if self.application else self.expected,
                        "--setenv", "BRIDGE_CAPTURE", "1" if capture else "",
                        "--setenv", "BRIDGE_APPLICATION", "1" if self.application else ""]

    def launched(self, wire):
        key = read_exact(wire, 32)
        require(any(key))
        blob = struct.pack(">I11sI", 11, b"ssh-ed25519", 32) + key
        self.key = "SHA256:" + base64.b64encode(hashlib.sha256(blob).digest()).decode().rstrip("=")
        return self.key

    def receive(self, wire):
        limit = {"capture": 13_000_000, "frames": 13_000_000, "inspect": 1 << 20}.get(self.mode, 4096)
        self.data = read_result(wire, limit)

    def verified(self, log, focus):
        require((self.application or focus[:2] == ["A", "B"]) and "operator_trial status=failed" not in log)
        result = dict(op=self.mode, key=self.key, desktop="disposable", stopped=True)
        lines = log.splitlines()
        access = {"frames": "Frames", "scroll": "Input", "launch": "LaunchWitness"}.get(self.mode)
        if access:
            require([line for line in lines if line.startswith("operator_trial status=active ")] ==
                    [f"operator_trial status=active profile=operator access={access} consent=once"])
        if self.mode == "commands":
            require(json.loads(self.data) == self.actions)
            result.update(commands=self.actions)
        elif self.mode == "inspect":
            result.update(snapshot=json.loads(self.data))
        elif self.mode == "invoke":
            require(self.data == b"committed")
            result.update(committed=True, focus_changed=focus[-1] != focus[1])
        elif self.mode == "capture":
            result.update(image(self.data))
        elif self.mode == "frames":
            frames, offset, last = [], 0, 0
            for _ in range(2):
                require(offset + 8 <= len(self.data))
                serial, size = struct.unpack_from("<II", self.data, offset)
                offset += 8
                require(last < serial and offset + size <= len(self.data))
                frames.append(dict(serial=serial, **image(self.data[offset:offset + size])))
                last = serial
                offset += size
            require(offset == len(self.data))
            result.update(frames=frames)
        elif self.mode == "launch":
            require(self.data == b"started" and focus == ["A", "B", "C"])
            result.update(started=True, focused=True, application=trial["LAUNCH_APPLICATION"])
        elif self.mode == "scroll":
            require(self.data == b"applied" and self.application)
            require([line for line in lines if line.startswith("operator_trial desktop_input=")] ==
                    ["operator_trial desktop_input=pass applied=1 origin=synthetic grant=1"])
            result.update(applied=1, origin="synthetic")
        elif self.mode == "input":
            require(self.data == b"applied"
                    and (self.application or lines.count("operator_window_driver status=pass") == 1)
                    and "operator_window_driver status=fail" not in log
                    and lines.count(f"operator_trial window_input=pass applied={self.count} "
                                    "origin=synthetic grant=1 target=0000000000000001") == 1)
            result.update(applied=self.count, origin="synthetic", editor_verified=not self.application)
            if self.followup:
                result["capture"] = self.followup.verified(log, focus)
        else:
            witness, _, host = trial["toggle_lines"](self.mode, "clipboard")
            require(lines.count(witness) == lines.count(host) == 1)
            if self.mode == "copy":
                result.update(text=self.data.decode("utf-8"))
            else:
                require(self.data == b"delivered")
                result.update(delivered=True)
        return result


def session_line():
    line = sys.stdin.buffer.readline(4097)
    require(len(line) <= 4096)
    return json.loads(line.decode(), object_pairs_hook=unique) if line else {"op": "stop"}


@contextlib.contextmanager
def deadline():
    def expired(*_):
        raise TimeoutError("disposable session expired")

    previous = signal.signal(signal.SIGALRM, expired)
    signal.alarm(7)
    try:
        yield
    finally:
        signal.alarm(0)
        signal.signal(signal.SIGALRM, previous)


class Application(Request):
    """Bounded choices on one application, with a separate grant for each operation."""
    preview = True
    enrollment = None

    def __init__(self, allowed, grants=1):
        require(1 <= grants <= 5)
        self.grants = grants
        self.steps = []
        self.captures = 0
        self.result = None
        self.keys = {}
        self.credentials = {}
        self.next_attempt = 1
        self.reviews = 0
        self.roles = {"inspect": (43, 5), "input": (42, 4), "capture": (44, 6)}
        self.policies = {}
        self.receipts = set()
        gestures = {"type", "click", "drag"}
        require(allowed & gestures and allowed <= gestures | {"inspect", "capture"})
        super().__init__({"op": "inspect"}, allowed, set())
        self.allowed = allowed
        self.output = sys.stdout

    def choose(self, channel):
        with deadline():
            print(json.dumps(dict(op="inspect", desktop="disposable", key=self.key,
                                  stopped=False, snapshot=json.loads(self.data)),
                             separators=(",", ":")), file=self.output, flush=True)
            raw = session_line()
            if raw == {"op": "stop"}:
                channel.sendall(b"\0\0")
                return None
            choice = Request(raw, self.allowed, set())
            require(choice.mode == "input")
            choice.application = True
            if choice.followup:
                choice.followup.application = True
            channel.sendall(bytes([choice.count, int(bool(choice.followup))]) + choice.intent)
            return choice

    def authorize(self, console, request):
        mode = request.mode
        policy, self.receipts = trial["review"](console, [], window=mode == "input", capture=mode == "capture",
                                                bridge=request, application=self)
        self.policies[mode] = policy
        self.reviews += 1

    def admission(self, request, key):
        mode = request.mode
        if mode in self.keys:
            require(self.keys[mode] == key)
        else:
            require(key not in self.keys.values())
            self.keys[mode] = key
        principal, namespace = self.roles[mode]
        enrolled = mode in self.credentials
        credential = self.credentials.setdefault(mode, self.next_attempt)
        self.next_attempt += 1 if enrolled else 2
        return principal, namespace, credential, enrolled, self.next_attempt - 1

    def check_policy(self, mode, policy):
        for prior in self.policies.values():
            require(all(policy[k] == prior[k] for k in ("session", "catalog", "expires")))
        require(mode not in self.policies or self.policies[mode] == policy)

    def run(self, console):
        if self.enrollment:
            state = self.enrollment.read_state(console)
            self.next_attempt = state["next_attempt"]
            for role, facts in self.enrollment.roles.items():
                mode = "input" if role == "driver" else role
                self.roles[mode] = (facts["principal"], facts["namespace"])
                self.keys[mode] = facts["fingerprint"]
                if (credential := state["credentials"][role]) is not None:
                    self.credentials[mode] = credential
        for cycle in range(1, self.grants + 1):
            self.authorize(console, self)
            with trial["request_channel"](console) as channel:
                choice = self.choose(channel)
            if not choice:
                return
            self.authorize(console, choice)
            require(choice.data == b"applied")
            self.steps.append(choice.count)
            result = dict(op="input", key=choice.key, desktop="disposable", stopped=cycle == self.grants,
                          applied=choice.count, origin="synthetic", editor_verified=False)
            if choice.followup:
                self.authorize(console, choice.followup)
                result["capture"] = choice.followup.verified("", [])
                self.captures += 1
            if cycle == self.grants:
                self.result = result
                return
            with trial["request_channel"](console) as channel, deadline():
                print(json.dumps(result, separators=(",", ":")), file=self.output, flush=True)
                raw = session_line()
                if raw == {"op": "stop"}:
                    channel.sendall(b"\0")
                    return
                require(raw == {"op": "inspect"})
                channel.sendall(b"\1")

    def verified(self, log, focus):
        require("operator_trial status=failed" not in log and "operator_window_driver status=fail" not in log)
        deliveries = [line for line in log.splitlines() if line.startswith("operator_trial window_input=")]
        require(deliveries == [f"operator_trial window_input=pass applied={count} "
                               f"origin=synthetic grant={i} target=0000000000000001"
                               for i, count in enumerate(self.steps, 1)])
        return self.result or dict(op="stop", key=self.key, desktop="disposable", stopped=True)


class Session(Request):
    """One scoped pair of streams. Only catalog indices cross the request barrier."""
    interactive = True

    def __init__(self, allowed, commands, grants=1):
        require(1 <= grants <= 5)
        self.grants = grants
        self.grant = 1
        require({"commands", "inspect"} <= allowed <= {"commands", "inspect", "invoke"})
        super().__init__({"op": "commands"}, allowed, commands)
        self.mode = "control" if "invoke" in allowed else "browse"
        self.allowed = allowed
        self.output = sys.stdout

    def interact(self, console, replies):
        with deadline():
            inspected = False
            if self.grant > 1:
                print(json.dumps(dict(op="renew", grant=self.grant, desktop="disposable",
                                      key=self.key, stopped=False)), file=self.output, flush=True)
            for i in range(9):
                raw = session_line()
                self.renewing = raw == {"op": "renew"}
                if self.renewing or raw == {"op": "stop"}:
                    require(i > 0 and (not self.renewing or self.grant < self.grants))
                    console.sendall(b"\x0b" if self.renewing else b"\0")
                    self.count += i
                    return
                require(i < 8)
                if raw == {"op": "wait"}:
                    require(inspected)
                    console.sendall(b"\x0c")
                    update = json.loads(read_result(replies, (1 << 20) + 64), object_pairs_hook=unique)
                    require(update == {"status": "timeout"} or
                            (type(update) is dict and set(update) == {"status", "snapshot"}
                             and update["status"] in ("changed", "gap") and type(update["snapshot"]) is dict))
                    result = dict(op="wait", desktop="disposable", key=self.key, stopped=False, **update)
                    print(json.dumps(result, separators=(",", ":")), file=self.output, flush=True)
                    continue
                request = Request(raw, self.allowed, self.actions)
                result = dict(op=request.mode, desktop="disposable", key=self.key, stopped=False)
                if request.mode == "invoke":
                    op = 3 + self.actions.index(request.actions[0])
                else:
                    op = {"commands": 1, "inspect": 2}[request.mode]
                console.sendall(bytes([op]))
                request.receive(replies)
                if request.mode == "invoke":
                    if request.data in (b"committed", b"switched"):
                        result.update(committed=True, focus_changed=request.data == b"switched")
                    else:
                        require(request.data in (b"rejected", b"stale", b"denied",
                                                 b"unavailable", b"overloaded", b"timed-out"))
                        result.update(committed=False, outcome=request.data.decode("ascii"))
                elif request.mode == "inspect":
                    result.update(snapshot=json.loads(request.data))
                    inspected = True
                else:
                    require(json.loads(request.data) == self.actions)
                    result.update(commands=self.actions)
                print(json.dumps(result, separators=(",", ":")), file=self.output, flush=True)

    def verified(self, log, focus):
        require(focus[:2] == ["A", "B"] and "operator_trial status=failed" not in log)
        require(log.splitlines().count("operator_trial renewal=retired") == self.grant - 1)
        require(all(letter in ("A", "B") for letter in focus))
        return dict(op="stop", key=self.key, desktop="disposable", stopped=True,
                    requests=self.count, focus=focus)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--installed", type=Path, default=Path(__file__).resolve().parent,
                        help="trusted trial installation (default: alongside this executable)")
    parser.add_argument("--wm", required=True)
    parser.add_argument("--layout", required=True)
    parser.add_argument("--x11", action="store_true", help="send input to the confined X11 editor")
    parser.add_argument("--application", type=Path,
                        help="trusted native input target or one X11 window for input or capture with --x11")
    parser.add_argument("--session", action="store_true",
                        help="inspect then act on an X11 application, or use commands, inspect, wait and invoke (up to eight WM requests per grant)")
    parser.add_argument("--grants", type=int, default=1, help="maximum WM grants or application cycles (1 to 5)")
    parser.add_argument("--client", help="enrolled disposable X11 application client")
    parser.add_argument("--enrollment-root", type=Path, help="private enrollment directory for --client")
    parser.add_argument("--allow", choices=RIGHTS, action="append", default=[])
    parser.add_argument("--command", action="append", default=[], help="permitted WM command, repeat up to eight times")
    args = parser.parse_args()
    require(re.fullmatch(r"[A-Za-z0-9_-]{1,64}", args.layout))
    require(len(args.command) <= 8 and all(re.fullmatch(r"[A-Za-z0-9._-]{1,128}", a) for a in args.command))
    require((args.client is None) == (args.enrollment_root is None))
    require(args.client is None or (args.session and args.application and args.x11))
    if args.session and args.application:
        require(args.x11 and not args.command)
        request = Application(set(args.allow), args.grants)
        with deadline():
            require(session_line() == {"op": "inspect"})
    elif args.session:
        request = Session(set(args.allow), set(args.command), args.grants)
    else:
        require(args.grants == 1)
        raw = sys.stdin.buffer.read(32769)
        require(len(raw) <= 32768)
        request = Request(json.loads(raw.decode(), object_pairs_hook=unique), set(args.allow), set(args.command))
    options = trial["arguments"]().parse_args(["--installed", str(args.installed), "--wm", args.wm,
                                              "--layout", args.layout, "--", *request.actions])
    if request.followup:
        require(args.application and args.x11)
        request.followup.application = True
    if request.mode == "scroll":
        require(args.application and args.x11)
    if args.application:
        require(request.preview or request.mode == "input"
                or (args.x11 and request.mode in ("capture", "frames", "scroll")))
        request.application = True
        if args.x11:
            options.workload = args.application.resolve(strict=True)
        else:
            options.native_peer = args.application.resolve(strict=True)
    elif args.x11:
        require(request.mode == "input")
    elif request.mode in ("copy", "paste", "input"):
        options.native_peer = args.installed.resolve() / "sophia-operator-native"
    if request.mode in ("copy", "paste"):
        options.clipboard = request.mode
    with contextlib.ExitStack() as stack, tempfile.TemporaryDirectory() as work, contextlib.redirect_stdout(io.StringIO()):
        if args.client is not None:
            enrollment = runpy.run_path(str(Path(__file__).with_name("operator_enrollment.py")))
            request.enrollment = stack.enter_context(enrollment["client"](args.enrollment_root, args.client))
        result = trial["run"](Path(work), options, request)
    print(json.dumps(result, separators=(",", ":")))


if __name__ == "__main__":
    try:
        main()
    except trial["DriverCancelled"] as error:
        print(json.dumps({"error": "refused_or_unconfirmed", "driver_cancelled": str(error)}))
        sys.exit(1)
    except (ValueError, TypeError, KeyError, OSError, RecursionError, SystemExit) as error:
        if isinstance(error, SystemExit) and error.code == 0:
            raise
        print('{"error":"refused_or_unconfirmed"}')
        sys.exit(1)
