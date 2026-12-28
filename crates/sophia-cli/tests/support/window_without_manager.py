"""Waits until no window manager runs, opens a window, asks for the window
manager, waits for the window's place and logs out. X11 by hand, so that nothing
but Python is needed."""
import os
import socket
import struct
import subprocess
import sys
import time


def msg(*words):
    return subprocess.run([sys.argv[1], "msg", *words], capture_output=True, text=True, timeout=20)


def until(what, check):
    end = time.monotonic() + 10
    while not (found := check()):
        assert time.monotonic() < end, what
        time.sleep(0.02)
    return found


def padded(data):
    return data + b"\0" * (-len(data) % 4)


started = time.monotonic()
until("no end of the restarts", lambda: "no-window-manager" in msg("session").stdout)
# The waits before the second and the third restart.
assert time.monotonic() - started > 1.0, "restarted without a pause"
commands = msg("commands").stdout
assert "logout" in commands and "restart-wm" in commands, commands
assert "reload-profile" not in commands and "focus-next" not in commands, commands

with open(os.environ["XAUTHORITY"], "rb") as authority:
    authority.read(2)
    fields = [authority.read(struct.unpack(">H", authority.read(2))[0]) for _ in range(4)]
name, cookie = fields[2:]
x = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
x.settimeout(10)
x.connect("/tmp/.X11-unix/X" + os.environ["DISPLAY"][1:])


def receive(length):
    data = b""
    while len(data) < length:
        chunk = x.recv(length - len(data))
        assert chunk, "the X connection closed"
        data += chunk
    return data


x.sendall(struct.pack("<BBHHHHH", ord("l"), 0, 11, 0, len(name), len(cookie), 0) + padded(name) + padded(cookie))
head = receive(8)
assert head[0] == 1, "X setup rejected"
setup = receive(struct.unpack_from("<H", head, 6)[0] * 4)
base, vendor, formats = struct.unpack_from("<I", setup, 4)[0], struct.unpack_from("<H", setup, 16)[0], setup[21]
root = struct.unpack_from("<I", setup, 32 + len(padded(b"v" * vendor)) + 8 * formats)[0]
window, gc = base + 1, base + 2
STRUCTURE = 1 << 17
x.sendall(
    struct.pack("<BBHIIhhHHHHIIII", 1, 0, 10, window, root, 0, 0, 300, 200, 0, 1, 0, 0x802, 0xFF336699, STRUCTURE)
    + struct.pack("<BBHIIII", 55, 0, 5, gc, window, 1 << 2, 0xFF336699)
    + struct.pack("<BBHI", 8, 0, 2, window)
    + struct.pack("<BBHIIhhHH", 70, 0, 5, window, gc, 0, 0, 300, 200)
)


def places():
    """The places this window was told of until GetInputFocus is answered."""
    x.sendall(struct.pack("<BBH", 43, 0, 1))
    found = []
    while (record := receive(32))[0] != 1:
        assert record[0] != 0, f"X error {record[1]}"
        if record[0] & 0x7F == 22:
            found.append(struct.unpack_from("<hh", record, 16))
    return found


assert not [place for place in places() if place[0] > 100], "a place without a window manager"
answer = msg("session", "restart-wm")
assert answer.returncode == 0, answer.stdout + answer.stderr
until("no place for the window", lambda: [place for place in places() if place[0] > 100])
assert "no-window-manager" not in msg("session").stdout
print("program: finished", flush=True)
msg("session", "logout")
time.sleep(20)
