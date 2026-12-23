"""Bounded QMP check on one software output. Retain no screen dumps."""
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from qemu_qmp_type import QmpClient, key_event

# Public QEMU test account only. All keyboard input comes from QMP.
FIXTURE = "sophialock"


def press(*codes, duration=.045):
    with QmpClient(qmp) as client:
        for down, keys in ((True, codes), (False, reversed(codes))):
            client.execute("input-send-event", {"events": [key_event(k, down) for k in keys]})
            time.sleep(duration if down else .055)


def expect(stage):
    while select.select([process.stdout], [], [], 20)[0]:
        line = process.stdout.readline()
        if not line:
            break
        if line.startswith(b"remote_test="):
            assert line.strip() == ("remote_test=" + stage).encode(), stage
            print("guest", stage, flush=True)
            return
    raise RuntimeError("missing stage " + stage)


def screen(want):
    """Check the virtual scanout independently of the 9P peer's pixels."""
    path = Path(qmp).with_suffix(".ppm")
    deadline = time.monotonic() + 5
    while True:
        with QmpClient(qmp) as client:
            client.execute("screendump", {"filename": str(path)})
        with path.open("rb") as data:
            path.unlink()
            header = data.readline(), data.readline(), data.readline()
            pixels = data.read()
        if header == (b"P6\n", b"1280 720\n", b"255\n"):
            assert len(pixels) == 1280 * 720 * 3
            red = pixels.count(bytes.fromhex("7e1925"))
            window = [pixels.count(bytes.fromhex(c)) for c in
                      ("6f12ce", "2360de", "179954", "9136c3", "e2a13f", "e01218")]
            if want in ("active", "covered"):
                assert not any(window), "application on the locked output"
                assert pixels.count(bytes(3)) > 800000, "missing lock fill"
                ready = red > 20000 if want == "active" else red == 0
            elif want == "review":
                ready = red > 100000
            else:
                ready = red == 0 and window[4 if want == "released" else 0] > 100000
            if ready:
                print("scanout", want, flush=True)
                return
        assert time.monotonic() < deadline, want
        time.sleep(.1)


def login(case):
    expect("account " + case)
    for k in [*FIXTURE, "ret"]:
        press(k)
    expect("accepted " + case)
    screen("review")
    press("f12", duration=1.45)
    if case == "enroll":
        expect("enrolled")
    screen("ready")
    if case != "enroll":
        press("meta_l", "esc")
        expect("prompt")
        if case == "admit":
            expect("held")
            screen("active")
        else:
            screen("covered")
        # The same first key must end access and reach the local locker.
        press(FIXTURE[0])
        expect("withdrawn")
        screen("covered")
        for k in [*FIXTURE[1:], "ret"]:
            press(k)
        screen("released" if case == "admit" else "ready")
        time.sleep(.4)
        screen("released" if case == "admit" else "ready")
    expect("logout " + case)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        qmp = directory + "/monitor"
        cmd = [
            "/usr/bin/qemu-system-x86_64", "-machine", "q35,accel=kvm", "-cpu", "host",
            "-smp", "4", "-m", "4096", "-nodefaults", "-no-reboot", "-nic", "none",
            "-display", "none", "-monitor", "none", "-serial", "stdio",
            "-qmp", "unix:" + qmp + ",server=on,wait=off",
            "-device", "virtio-vga,max_outputs=1,xres=1280,yres=720",
            "-device", "virtio-mouse-pci", "-kernel", "/boot/vmlinuz-" + os.uname().release,
            "-initrd", sys.argv[1], "-append",
            "console=ttyS0 quiet loglevel=3 rdinit=/usr/bin/remote-init panic=-1",
        ]
        process = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                   stderr=subprocess.STDOUT, bufsize=0)
        try:
            for operation in ("enroll", "cancel", "admit"):
                login(operation)
            expect("complete")
            assert process.wait(timeout=6) == 0
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()
