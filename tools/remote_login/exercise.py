"""Bounded QMP check on one software output. Retain no screen dumps."""
from collections import Counter
import os
import re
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
NOTICE = bytes.fromhex("7e1925")
WINDOW = [bytes.fromhex(c) for c in ("6f12ce", "2360de", "179954", "9136c3", "e2a13f", "e01218")]
STRIPE = bytes.fromhex("e3e3e3")


def press(*codes, duration=.045):
    with QmpClient(qmp) as client:
        for down, keys in ((True, codes), (False, reversed(codes))):
            client.execute("input-send-event", {"events": [key_event(k, down) for k in keys]})
            time.sleep(duration if down else .055)


PEER_FAILURE = re.compile(
    rb"peer-failed (changed_image|changed_route|withdrawn|notice|alpha|pixels_refused|"
    rb"header_refused|header_format|transport|timeout|refused|result_refused|lost-hold|exit|other) "
    rb"device-(up|down) peer-(up|down) (held|released|other|unknown) (hangup|no-hangup)"
)


def failed_sample_context(stream):
    """Only after failure. Limit both time and bytes, including incomplete lines."""
    deadline = time.monotonic() + .5
    data = bytearray()
    while len(data) < 8192 and (left := deadline - time.monotonic()) > 0:
        if not select.select([stream], [], [], left)[0]:
            break
        chunk = os.read(stream.fileno(), 8192 - len(data))
        if not chunk:
            break
        data.extend(chunk)
    for line in data.split(b"\n")[:-1]:
        if line.startswith(b"remote_test="):
            stage = line.strip().removeprefix(b"remote_test=")
            if PEER_FAILURE.fullmatch(stage) or stage in (
                    b"held", b"watching", b"closed", b"withdrawn", b"removing",
                    b"switching", b"observer-lost", b"observer-timeout", b"ended"):
                print("guest after failure", stage.decode("ascii"), flush=True)


def event(timeout):
    """The next guest stage, or None after a quiet interval."""
    deadline = time.monotonic() + timeout
    while select.select([process.stdout], [], [], max(0, deadline - time.monotonic()))[0]:
        line = process.stdout.readline()
        if not line:
            raise RuntimeError("guest ended")
        if line.startswith(b"remote_test="):
            marker = line.strip().removeprefix(b"remote_test=")
            if marker.startswith(b"peer-failed"):
                raise RuntimeError(marker.decode("ascii") if PEER_FAILURE.fullmatch(marker)
                                   else "invalid peer failure")
            stage = marker.decode()
            if stage in ("observer-timeout", "observer-premature", "observer-mismatch", "observer-lost"):
                raise RuntimeError(stage)
            return stage
    return None


def expect(stage, timeout=20):
    found = event(timeout)
    assert found == stage, (stage, found)
    print("guest", stage, flush=True)


def connect_head(head):
    """Advertise a virtual monitor on the guest-only QEMU display bus."""
    bus = ["busctl", "--address=" + os.environ["DBUS_SESSION_BUS_ADDRESS"]]
    deadline = time.monotonic() + 5
    while subprocess.call([*bus, "status", "org.qemu"], stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL, timeout=2):
        assert time.monotonic() < deadline, "missing QEMU display"
        time.sleep(.05)
    subprocess.run([*bus, "call", "org.qemu", f"/org/qemu/Display1/Console_{head}",
                    "org.qemu.Display1.Console", "SetUIInfo", "qqiiuu", "0", "0", "0", "0",
                    "1280", "720"], check=True, timeout=2)


def capture(head=0):
    path = Path(qmp).with_suffix(".ppm")
    with QmpClient(qmp) as client:
        client.execute("screendump", {"filename": str(path), "device": "guestgpu", "head": head})
    with path.open("rb") as data:
        path.unlink()
        header = data.readline(), data.readline(), data.readline()
        pixels = data.read()
    if header != (b"P6\n", b"1280 720\n", b"255\n"):
        return None
    assert len(pixels) == 1280 * 720 * 3
    return pixels


def locked(pixels, context=()):
    """Require the bare lock. Return whether it carries the activity line."""
    line = 40 * 1280 * 3  # One row of text and its padding.
    assert pixels[line:] == bytes(len(pixels) - line), ("not the bare lock", *context)
    colors = Counter(pixels[i:i + 3] for i in range(0, line, 3))
    if set(colors) == {bytes(3)}:
        return False
    assert colors[NOTICE] > 20000 and not any(colors[c] for c in (*WINDOW, STRIPE)), ("not the notice", *context)
    return True


def active_sample(stage, count, start):
    pixels = capture()
    context = (stage, count, round((time.monotonic() - start) * 1000))
    try:
        assert pixels is not None, ("wrong scanout mode", *context)
        assert locked(pixels, context) or stage == "prompt", ("missing activity line", *context)
    except AssertionError:
        try:
            failed_sample_context(process.stdout)
        except (OSError, ValueError):
            pass  # Keep the original scanout verdict if the guest has gone.
        raise


def confirm_hold(case, stage):
    # Keep sampling during the quiet period, including just before the cut.
    start = time.monotonic()
    duration = .8 if case == "forced" else .6
    count = 0
    while True:
        active_sample(stage, count, start)
        count += 1
        assert event(0) is None, "premature end before acknowledgement"
        elapsed = time.monotonic() - start
        if count >= 2 and elapsed >= duration:
            break
    print("scanout active", count, "samples over", round(elapsed * 1000), "ms", flush=True)
    ack = (case + "\n").encode()
    if process.stdin.write(ack) != len(ack):
        raise RuntimeError("short acknowledgement")


def painted(stages):
    """Sample until each stage ends. One whole sample must fit inside each."""
    for stage, following in zip(stages, stages[1:]):
        inside = 0
        start = time.monotonic()
        while True:
            active_sample(stage, inside, start)
            found = event(0)
            if found:
                break
            inside += 1
        assert found == following, (following, found)
        assert inside or stage == "prompt", "no sample at " + stage
        print("guest", following, "after", inside, "locked samples", flush=True)


def ending(timeout, removing=False):
    """Sample the bare lock until access ends. The activity line may go first."""
    deadline = time.monotonic() + timeout
    samples = 0
    while True:
        pixels = capture()
        assert pixels
        locked(pixels)
        samples += 1
        found = event(0)
        assert time.monotonic() < deadline, "access did not end"
        if found:
            if not removing:
                break
            assert found == "removing", "missing removal marker"
            print("guest removing", flush=True)
            removing = False
    assert found == "closed", found
    print("guest closed, locked samples", samples, flush=True)


def screen(want, previous=None):
    """Check the virtual scanout independently of the 9P peer's pixels."""
    deadline = time.monotonic() + 5
    while True:
        pixels = capture()
        if pixels:
            red = pixels.count(NOTICE)
            window = [pixels.count(c) for c in WINDOW]
            if want in ("active", "covered"):
                ready = locked(pixels) == (want == "active")
            elif want in ("key-held", "drag-held"):
                ready = 20000 < red < 100000 and window[1 if want == "key-held" else 3] > 100000
            elif want == "review":
                ready = red > 100000 and pixels != previous
            else:
                ready = red == 0 and window[4 if want == "released" else 0] > 100000
            if ready:
                print("scanout", want, flush=True)
                return pixels
        assert time.monotonic() < deadline, want
        time.sleep(.1)


def check_vt_return():
    expect("released-away", 3)
    screen("covered")
    deadline = time.monotonic() + 3
    before = 0
    while True:
        pixels = capture()
        assert pixels and pixels == bytes(len(pixels)), "visible pixels during VT return"
        stage = event(.005)
        if stage:
            break
        assert time.monotonic() < deadline, "VT did not return"
        before += 1
    assert stage == "back" and before, (stage, before)
    expect("withdrawn")
    for _ in range(40):
        pixels = capture()
        assert pixels and pixels == bytes(len(pixels)), "visible pixels after VT return"
        time.sleep(.015)
    print("black samples before and after VT return", before, 40, flush=True)


def seat_check():
    for case in ("key-motion", "drag-motion", "key-lock", "drag-lock", "key-expire"):
        expect("account " + case)
        for key in [*FIXTURE, "ret"]:
            press(key)
        first = None
        for stage in ("enroll", "admit"):
            expect(stage)
            first = screen("review", previous=first)
            press("f12", duration=1.45)
        if case == "key-expire":
            expect("pending")
            expect("expired", 13)
            expect("logout " + case)
            continue
        if case.endswith("motion"):
            expect("pending")
            screen(case.split("-")[0] + "-held")
            assert event(.1) is None
            with QmpClient(qmp) as client:
                client.execute("input-send-event", {"events": [
                    {"type": "rel", "data": {"axis": "x", "value": 6}}
                ]})
            expect("cancelled", 1)
        else:
            expect("cancelled")
            deadline = time.monotonic() + 2
            while not (pixels := capture()) or any(pixels):
                assert time.monotonic() < deadline, "no lock cover"
            screen("covered")
            for key in [*FIXTURE, "ret"]:
                press(key)
        screen("released")
        time.sleep(.5)
        screen("released")
        expect("logout " + case)
    for case in ("startup", "emergency", "short"):
        expect("account " + case)
        for key in [*FIXTURE, "ret"]:
            press(key)
        if case == "emergency":
            expect("enroll")
            screen("review")
            press("ctrl", "alt", "backspace")
        if case == "short":
            expect("enroll")
            screen("review")
            press("f12", duration=.3)
        expect("restored " + case, 6)


def login(case):
    expect("account " + case)
    for k in [*FIXTURE, "ret"]:
        press(k)
    expect("accepted " + case)
    first = screen("review")
    press("f12", duration=1.45)
    if case == "enroll":
        if pair:
            screen("review", previous=first)
            # The first hold cannot confirm the second principal.
            assert event(.25) is None
            press("f12", duration=1.45)
        expect("enrolled")
    screen("ready")
    if case != "enroll":
        locking = time.monotonic()
        press("meta_l", "esc")
        expect("prompt")
        prompted = time.monotonic()
        if pair:
            painted(["prompt", *("paint %d" % n for n in range(6)), "watching"])
        elif case != "cancel":
            painted(["prompt", *("color %d" % n for n in range(4)), "held"])
        removing = case in ("human-loss", "agent-loss", "revoke")
        if removing or case == "forced":
            confirm_hold(case, "watching" if pair else "held")
        else:
            screen("covered" if case == "cancel" else "active")
            # An access that ends by itself must not pass as a local takeover.
            assert event(.3) is None, "premature end"
        # The same first key must end access and reach the local locker.
        takeover = case in ("admit", "cancel", "delegate")
        if takeover:
            pressed = time.monotonic()
            press(FIXTURE[0])
        elif case == "vt":
            press("ctrl", "alt", "f1", duration=.12)
        elif case == "attach":
            connect_head(1)
        elif case == "drag":
            with QmpClient(qmp) as client:
                client.execute("input-send-event", {"events": [
                    {"type": "rel", "data": {"axis": "x", "value": 6}}
                ]})
        if case == "forced":
            expect("switching", 2)
            expect("away", 2)
            expect("closed", 1)
            expect("released-away", 1)
            assert time.monotonic() < locking + 20, "lease could have ended"
            expect("withdrawn")
            expect("interrupted", 10)
            return
        if takeover or case == "vt":
            expect("closed", 1)
        else:
            ending(7 if case == "expiry" else 1, removing)
        closed = time.monotonic()
        if case == "expiry":
            # The six-second lease starts after the lock and before PAM.
            assert locking + 6 <= closed < prompted + 6.5, "outside lease window"
            print("closed in lease window", flush=True)
        elif case in ("human-loss", "agent-loss", "revoke", "attach", "drag"):
            assert closed < locking + (6 if pair else 20), "the lease could have ended"
        if takeover:
            print("closed within", round((closed - pressed) * 1000), "ms", flush=True)
        if case == "vt":
            check_vt_return()
        else:
            if case == "attach":
                expect("two-enabled", 4)
            expect("withdrawn")
            screen("covered")
        if case == "attach":
            deadline = time.monotonic() + 2
            while capture(1) is None:
                assert time.monotonic() < deadline, "secondary mode"
                time.sleep(.02)
            for _ in range(20):
                for head in (0, 1):
                    pixels = capture(head)
                    assert pixels and pixels == bytes(len(pixels)), ("uncovered", head)
                time.sleep(.015)
            print("both heads black across 20 samples each", flush=True)
        for k in [*FIXTURE[1 if takeover else 0:], "ret"]:
            press(k)
        expected = "ready" if pair or case == "cancel" else "released"
        screen(expected)
        time.sleep(.4)
        screen(expected)
    expect("logout " + case)


if __name__ == "__main__":
    assert sys.argv[2] in ("human", "pair", "vt", "credential", "attach", "seat", "heads")
    heads = sys.argv[2] == "heads"
    seat = heads or sys.argv[2] == "seat"
    pair = sys.argv[2] == "pair"
    vt = sys.argv[2] == "vt"
    expire = sys.argv[2] == "credential"
    attach = sys.argv[2] == "attach"
    with tempfile.TemporaryDirectory() as directory:
        qmp = directory + "/monitor"
        cmd = [
            "/usr/bin/qemu-system-x86_64", "-machine", "q35,accel=kvm", "-cpu", "host",
            "-smp", "4", "-m", "4096", "-nodefaults", "-no-reboot", "-nic", "none",
            *(["-S", "-display", "dbus,gl=off"] if attach else ["-display", "none"]),
            "-monitor", "none", "-serial", "stdio",
            "-qmp", "unix:" + qmp + ",server=on,wait=off",
            "-device", f"virtio-vga,id=guestgpu,max_outputs={2 if attach or heads else 1},xres=1280,yres=720",
            "-device", "virtio-mouse-pci", "-kernel", "/boot/vmlinuz-" + os.uname().release,
            "-initrd", sys.argv[1], "-append",
            f"console=ttyS0 quiet loglevel=3 rdinit=/usr/bin/remote-init panic=-1 "
            f"sophia.seat_check={int(seat)} sophia.pair={int(pair)} sophia.vt={int(vt)} sophia.credential={int(expire)} sophia.attach={int(attach)}"
            # No display backend: force the second connector on.
            + " sophia.heads=1 video=Virtual-2:1280x720@60e" * heads,
        ]
        process = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                   stderr=subprocess.STDOUT, bufsize=0)
        try:
            if attach:
                connect_head(0)
                with QmpClient(qmp) as monitor:
                    monitor.execute("cont")
            if not seat:
                login("enroll")
            if seat:
                seat_check()
            elif expire:
                expect("credential-expired", 50)
            elif vt:
                login("vt")
                login("forced")
            elif attach:
                login("drag")
                login("attach")
            else:
                for case in (("delegate", "human-loss", "agent-loss", "expiry") if pair
                             else ("cancel", "admit", "expiry", "human-loss")):
                    login(case)
                login("revoke")
                expect("retired")
            expect("complete")
            assert process.wait(timeout=6) == 0
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()
