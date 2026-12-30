"""Build and observe a protected Session in the ARM64 virt guest."""
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import time

HERE = Path(__file__).resolve().parent


def expected_frame(rows, count):
    """Paint just the visible parts of the committed rectangles, in stacking order."""
    colors = (bytes([160, 136, 49, 255]), bytes([95, 108, 206, 255]), bytes([113, 168, 77, 255]))
    if count not in (0, 2, 3) or len(rows) != count or {row[0] for row in rows} != set(range(count)):
        raise ValueError(f"unexpected placements: {rows}")
    picture = bytearray(bytes([34, 26, 22, 255]) * (640 * 360))
    windows = {}
    focus = None
    for index, x, y, width, height, active in rows:
        if not (20 < width <= 640 and 30 < height <= 360 and 0 <= y <= 360-height):
            raise ValueError(f"invalid column: {rows}")
        windows[index] = (x, y, width, height)
        if active:
            if active != 1 or focus is not None or x < 0 or x + width > 640:
                raise ValueError(f"expected one fully visible focus: {rows}")
            focus = index
        left, right = max(x, 0), min(x + width, 640)
        if left >= right:
            continue
        for dy in range(height):
            line = (bytes([65, 50, 43, 255]) if dy < 26 else colors[index]) * width
            if active:
                edge = bytes([178, 236, 255, 255])
                line = edge * width if dy < 4 or dy >= height-4 else edge*4 + line[16:-16] + edge*4
            offset = 4 * (640 * (y + dy) + left)
            picture[offset:offset+4*(right-left)] = line[4*(left-x):4*(right-x)]
    if count and focus is None:
        raise ValueError(f"missing focus: {rows}")
    return picture, windows, focus


def read_frame(lines, epoch, serial, count, indicators=None, *, rejected=False):
    def records(kind):
        prefix = f"WM {kind} {epoch} {serial} ".encode()
        return [list(map(int, line[len(prefix):].split()))
                for line in lines if line.startswith(prefix)]

    prefix = f"WM outcome {epoch} {serial} ".encode()
    outcomes = [line[len(prefix):] for line in lines if line.startswith(prefix)]
    expected = b"RejectedInvalid" if rejected else b"Committed"
    if outcomes != [expected]:
        raise ValueError(f"expected {expected!r}, got {outcomes!r}")
    if indicators is not None:
        actual = records("indicator")
        if len(actual) != len(indicators) or dict(actual) != indicators:
            raise ValueError(f"expected indicators {indicators}, got {actual}")
    return expected_frame(records("rect"), count)


def two_windows(press, click, frame):
    initial, focus = frame(1, 1)
    if any(x < 0 or x+w > 640 for x, _, w, _ in initial.values()):
        raise ValueError("two-window control requires both columns in view")
    order = sorted(initial, key=lambda i: initial[i][0])
    left, right = order
    if initial[left][0] + initial[left][2] > initial[right][0]:
        raise ValueError("expected two side-by-side columns")
    print("Leaving the protected session idle for 47 seconds", flush=True)
    time.sleep(47)
    serial = 1
    for target in ([right, left] if focus == left else [left, right]):
        press("meta_l", "h" if target == left else "l")
        serial += 1
        if frame(1, serial) != (initial, target):
            raise ValueError("keyboard focus mismatch")
    x, y, width, height = initial[1-focus]
    click(x + width // 2, y + height // 2)
    if frame(1, 4) != (initial, 1-focus):
        raise ValueError("tablet focus mismatch")
    press("r")
    if frame(2, 2) != (initial, 1-focus):
        raise ValueError("WM restart changed committed layout")
    press("meta_l", "h" if focus == left else "l")
    if frame(2, 3) != (initial, focus):
        raise ValueError("replacement WM did not respond")


class PrivateSession:
    def __init__(self, pd, fork, kernel, wm, profile, scenario=two_windows, *, policy_9p=False,
                 checkpoint_9p=False):
        if checkpoint_9p and not policy_9p:
            raise ValueError("checkpoint recovery requires private policy")
        self.checkpoint_9p = checkpoint_9p
        self.policy_9p = policy_9p
        self.scenario = scenario
        self.pd, self.fork, self.kernel, self.wm, self.profile = (
            Path(value).resolve(strict=True) for value in (pd, fork, kernel, wm, profile)
        )

    def build(self):
        cargo = subprocess.check_output(["rustup", "which", "cargo"], cwd=HERE, text=True).strip()
        env = dict(os.environ, PATH=f"{Path(cargo).parent}:{os.environ['PATH']}", CARGO_SLOTS="1")
        mode = "checkpoint" if self.checkpoint_9p else ("policy" if self.policy_9p else "wm")
        subprocess.run(["cargo-slot", "sophia-procage", "bash", HERE / "build-private-session",
                        self.pd, self.fork, Path.cwd(), mode],
                       check=True, env=env, cwd=HERE)
        return Path("session")

    def extra_drives(self):
        return []

    def files(self):
        shutil.copy(self.wm, "wm")
        shutil.copy(self.profile, "desktop.kdl")
        for name in ("wm", "desktop.kdl", "payload", "virt-frame"):
            print(f"{name} SHA256 {hashlib.sha256(Path(name).read_bytes()).hexdigest()}", flush=True)
        return [("wm", "wm"), ("desktop.kdl", "desktop.kdl")]

    def check(self, stream, wait, command, compare):
        def press(*keys):
            command(stream, "send-key", keys=[dict(type="qcode", data=k) for k in keys],
                    **{"hold-time": 60})
            time.sleep(.12)

        def click(x, y):
            if not (0 <= x < 640 and 0 <= y < 360):
                raise ValueError("click outside scene")
            events = [dict(type="abs", data=dict(axis="x", value=2*x*32768//1280)),
                      dict(type="abs", data=dict(axis="y", value=(40+2*y)*32768//800))]
            for down in (True, False):
                button = dict(type="btn", data=dict(button="left", down=down))
                command(stream, "input-send-event", events=events + [button])
                time.sleep(.06)

        def frame(epoch, serial, count=2, *, indicators=None, rejected=False):
            if (self.checkpoint_9p or not self.policy_9p) and epoch == 2 and serial == 2:
                wait(b"WM refreshed 2")
            wait(f"WM frame {epoch} {serial} done".encode())
            lines = Path("serial").read_bytes().splitlines()
            if self.checkpoint_9p:
                prefix = f"WM checkpoint {epoch} {serial} ".encode()
                saved = [line for line in lines if line.startswith(prefix)]
                if len(saved) != (0 if rejected else 1):
                    raise ValueError(f"wrong checkpoint count at {epoch}/{serial}")
            picture, windows, focus = read_frame(
                lines, epoch, serial, count, indicators, rejected=rejected)
            if rejected:
                print(f"WM epoch {epoch}, cycle {serial}, RejectedInvalid", flush=True)
            compare(stream, picture)
            print(f"WM epoch {epoch}, cycle {serial}, focus {focus}, windows {windows}", flush=True)
            return windows, focus

        self.scenario(press, click, frame)
        press("ret")
        wait(b"EXIT=0")
        lines = Path("serial").read_bytes().splitlines()
        denials = {line for line in lines if re.fullmatch(
            rb"Sandbox: portable_scene\([0-9]+\) deny file-read-data /private/var/empty", line)}
        if len(denials) != 2 or [line for line in lines if line.startswith(b"WM retired ")] != [
                b"WM retired 1", b"WM retired 2"]:
            raise ValueError("missing sandbox or retirement evidence")
        command(stream, "quit")
        print("PASS  Protected WM, input, restart and exit")
