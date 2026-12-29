"""Build and observe a protected, two-surface Session in the ARM64 virt guest."""
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import time

HERE = Path(__file__).resolve().parent


class PrivateSession:
    def __init__(self, pd, fork, kernel, wm, profile):
        self.pd, self.fork, self.kernel, self.wm, self.profile = (
            Path(value).resolve(strict=True) for value in (pd, fork, kernel, wm, profile)
        )

    def build(self):
        cargo = subprocess.check_output(["rustup", "which", "cargo"], cwd=HERE, text=True).strip()
        env = dict(os.environ, PATH=f"{Path(cargo).parent}:{os.environ['PATH']}", CARGO_SLOTS="1")
        subprocess.run(["cargo-slot", "sophia-procage", "bash", HERE / "build-private-session",
                        self.pd, self.fork, Path.cwd()], check=True, env=env, cwd=HERE)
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

        def frame(epoch, serial):
            prefix = f"WM rect {epoch} {serial} ".encode()
            wait(prefix + b"0 ")
            wait(prefix + b"1 ")
            rows = [list(map(int, line[len(prefix):].split())) for line in
                    Path("serial").read_bytes().splitlines() if line.startswith(prefix)]
            if len(rows) != 2 or sum(row[-1] for row in rows) != 1:
                raise ValueError(f"expected two placements and one focus: {rows}")
            picture = bytearray(bytes([34, 26, 22, 255]) * (640 * 360))
            windows = {}
            for index, x, y, width, height, active in rows:
                if not (0 <= x < x+width <= 640 and 0 <= y < y+height <= 360
                        and width > 20 and height > 30):
                    raise ValueError(f"window outside fixture: {rows}")
                windows[index] = (x, y, width, height)
                body = (bytes([160, 136, 49, 255]), bytes([95, 108, 206, 255]))[index]
                for dy in range(height):
                    line = (bytes([65, 50, 43, 255]) if dy < 26 else body) * width
                    if active:
                        edge = bytes([178, 236, 255, 255])
                        line = edge * width if dy < 4 or dy >= height-4 else edge*4 + line[16:-16] + edge*4
                    offset = 4 * (640 * (y + dy) + x)
                    picture[offset:offset+len(line)] = line
                if active:
                    focus = index
            compare(stream, picture)
            print(f"WM epoch {epoch}, cycle {serial}, focus {focus}, windows {windows}", flush=True)
            return windows, focus

        initial, focus = frame(1, 1)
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
        events = [dict(type="abs", data=dict(axis="x", value=(2*x+width)*32768//1280)),
                  dict(type="abs", data=dict(axis="y", value=(40+2*y+height)*32768//800))]
        for down in (True, False):
            command(stream, "input-send-event", events=events + [dict(type="btn", data=dict(button="left", down=down))])
            time.sleep(.06)
        if frame(1, 4) != (initial, 1-focus):
            raise ValueError("tablet focus mismatch")
        press("r")
        wait(b"WM refreshed 2")
        if frame(2, 2) != (initial, 1-focus):
            raise ValueError("WM restart changed committed layout")
        press("meta_l", "h" if focus == left else "l")
        if frame(2, 3) != (initial, focus):
            raise ValueError("replacement WM did not respond")
        press("ret")
        wait(b"EXIT=0")
        lines = Path("serial").read_bytes().splitlines()
        denials = {line for line in lines if re.fullmatch(
            rb"Sandbox: portable_scene\([0-9]+\) deny file-read-data /private/var/empty", line)}
        if len(denials) != 2 or [line for line in lines if line.startswith(b"WM retired ")] != [
                b"WM retired 1", b"WM retired 2"]:
            raise ValueError("missing sandbox or retirement evidence")
        command(stream, "quit")
        print("PASS  Protected WM, two surfaces, keyboard, tablet, restart and exit")
