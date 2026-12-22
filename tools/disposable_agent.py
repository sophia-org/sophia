#!/usr/bin/python3 -IS
"""One bounded JSON request on stdin, one JSON result on stdout, one disposable desktop."""
import argparse
import base64
import contextlib
import hashlib
import io
import json
from pathlib import Path
import re
import runpy
import struct
import sys
import tempfile

trial = runpy.run_path(str(Path(__file__).with_name("check_operator_desktop.py")))
RIGHTS = ("commands", "invoke", "inspect", "type", "click", "drag", "capture", "copy", "paste")
KEYS = {letter: code for start, row in ((2, "1234567890"), (16, "qwertyuiop"), (30, "asdfghjkl"),
                                        (44, "zxcvbnm"), (57, " ")) for code, letter in enumerate(row, start)}


def require(ok):
    if not ok:
        raise ValueError("request or evidence refused")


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


class Request:
    def __init__(self, request, allowed, commands):
        require(type(request) is dict and type(request.get("op")) is str)
        self.mode = op = request["op"]
        self.actions = []
        self.intent = b""
        self.expected = ""
        self.count = 0
        require(op == "input" or (op in allowed and op not in ("type", "click", "drag")))
        field = {"invoke": "command", "input": "events", "paste": "text"}.get(op)
        require(set(request) == ({"op", field} if field else {"op"}))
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
        cmd[pos:pos] = ["--setenv", "SOPHIA_BRIDGE", self.mode,
                        "--setenv", "BRIDGE_COUNT", str(self.count) if self.count else "",
                        "--setenv", "BRIDGE_EXPECT", self.expected]

    def launched(self, wire):
        key = wire.read(32)
        require(len(key) == 32 and any(key))
        blob = struct.pack(">I11sI", 11, b"ssh-ed25519", 32) + key
        self.key = "SHA256:" + base64.b64encode(hashlib.sha256(blob).digest()).decode().rstrip("=")
        return self.key

    def receive(self, wire):
        header = wire.read(4)
        require(len(header) == 4)
        size = int.from_bytes(header, "little")
        limit = {"capture": 13_000_000, "inspect": 1 << 20}.get(self.mode, 4096)
        require(0 < size <= limit)
        self.data = wire.read(size)
        require(len(self.data) == size)

    def verified(self, log, focus):
        require(focus[:2] == ["A", "B"] and "operator_trial status=failed" not in log)
        result = dict(op=self.mode, key=self.key, desktop="disposable", stopped=True)
        lines = log.splitlines()
        if self.mode == "commands":
            require(json.loads(self.data) == self.actions)
            result.update(commands=self.actions)
        elif self.mode == "inspect":
            result.update(snapshot=json.loads(self.data))
        elif self.mode == "invoke":
            require(self.data == b"committed")
            result.update(committed=True, focus_changed=focus[-1] != focus[1])
        elif self.mode == "capture":
            header = re.match(rb"P6\n([0-9]{1,7}) ([0-9]{1,7})\n255\n", self.data)
            require(header)
            w, h = map(int, header.groups())
            require(0 < w*h <= 4194304 and len(self.data) == header.end() + w*h*3)
            result.update(width=w, height=h, ppm_base64=base64.b64encode(self.data).decode())
        elif self.mode == "input":
            require(self.data == b"applied" and lines.count("operator_window_driver status=pass") == 1
                    and lines.count(f"operator_trial window_input=pass applied={self.count} "
                                    "origin=synthetic grant=1 target=0000000000000001") == 1)
            result.update(applied=self.count, origin="synthetic", editor_verified=True)
        else:
            witness, _, host = trial["toggle_lines"](self.mode, "clipboard")
            require(lines.count(witness) == lines.count(host) == 1)
            if self.mode == "copy":
                result.update(text=self.data.decode("utf-8"))
            else:
                require(self.data == b"delivered")
                result.update(delivered=True)
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--installed", type=Path, default=Path(__file__).resolve().parent,
                        help="trusted trial installation (default: alongside this executable)")
    parser.add_argument("--wm", required=True)
    parser.add_argument("--layout", required=True)
    parser.add_argument("--allow", choices=RIGHTS, action="append", default=[])
    parser.add_argument("--command", action="append", default=[], help="permitted WM command, repeat up to eight times")
    args = parser.parse_args()
    require(re.fullmatch(r"[A-Za-z0-9_-]{1,64}", args.layout))
    require(len(args.command) <= 8 and all(re.fullmatch(r"[A-Za-z0-9._-]{1,128}", a) for a in args.command))
    raw = sys.stdin.buffer.read(32769)
    require(len(raw) <= 32768)
    request = Request(json.loads(raw.decode(), object_pairs_hook=unique), set(args.allow), set(args.command))
    options = trial["arguments"]().parse_args(["--installed", str(args.installed), "--wm", args.wm,
                                              "--layout", args.layout, "--", *request.actions])
    if request.mode in ("copy", "paste", "input"):
        options.native_peer = args.installed.resolve() / "sophia-operator-native"
    if request.mode in ("copy", "paste"):
        options.clipboard = request.mode
    with tempfile.TemporaryDirectory() as work, contextlib.redirect_stdout(io.StringIO()):
        result = trial["run"](Path(work), options, request)
    print(json.dumps(result, separators=(",", ":")))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, TypeError, KeyError, OSError, RecursionError, SystemExit) as error:
        if isinstance(error, SystemExit) and error.code == 0:
            raise
        print('{"error":"refused_or_unconfirmed"}')
        sys.exit(1)
