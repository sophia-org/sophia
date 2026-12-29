"""Check Sophia on an isolated PureDarwin ARM64 virt guest."""
from contextlib import chdir
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import time

RELEASE = "v2026.12.1"
ASSETS = "https://github.com/PureDarwin/PureDarwin/releases/download/" + RELEASE
GOP = "https://raw.githubusercontent.com/PureDarwin/PureDarwin/" + RELEASE + "/src/Libraries/PDGOP/"
IMAGE = "puredarwin-arm64-virt-minimal-2026.12.1.20261218.1115.111aea1-arm64.img.zst"
KERNEL = "kernel-arm64-virt-minimal.xz"
HERE = Path(__file__).resolve().parent
CACHE = Path.home() / "Library/Caches/sophia-puredarwin"
FRAME = 640 * 360 * 4
# Step through the first focus change, then restore the original scene.
SEQUENCE = ["reset"] + ["next"] * 8 + ["reset"]
# Click the overlap, then the uncovered back surface.
CLICKS = [(200, 160), (60, 64)]


def run(*args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)


def fetch(url, digest):
    CACHE.mkdir(mode=0o700, parents=True, exist_ok=True)
    path = CACHE / url.split("/")[-1]
    if not path.exists():
        with tempfile.NamedTemporaryFile(dir=CACHE) as download:
            run("curl", "-fsSL", "--proto", "=https", "--proto-redir", "=https",
                "--max-time", "240", url, stdout=download)
            verify(download.name, digest)
            os.link(download.name, path)
    verify(path, digest)
    return path


def verify(path, digest):
    with open(path, "rb") as source:
        if hashlib.file_digest(source, "sha256").hexdigest() != digest:
            raise ValueError(f"checksum mismatch: {path}")


def desktop_files(binary, debugfs, private=False):
    shutil.copy(binary, "payload")
    files = [("payload", "portable_scene"), ("virt-frame", "virt-frame")]
    # Engine links the Mac keyboard library even when using raw guest HID.
    # Relocate only our temporary executable. Keep the host binary intact.
    libraries = subprocess.check_output(["otool", "-L", "payload"], text=True)
    for line in libraries.splitlines()[1:]:
        library = Path(line.strip().split(" (compatibility version")[0])
        if library.name.startswith("libxkbcommon."):
            shutil.copy(library, "libxkbcommon.dylib")
            run("install_name_tool", "-change", library, "@executable_path/libxkbcommon.dylib", "payload")
            run("codesign", "--force", "--sign", "-", "payload")
            files.append(("libxkbcommon.dylib", "libxkbcommon.dylib"))
    source = fetch(GOP + "PDGOP.c", "cf33421d35371624694b2f2ccfd9273b79f214d44f7bd16ed80b5c0ac193bd87")
    fetch(GOP + "include/PDGOP.h", "37eef6a483eff5135dfc6dc5b018c0eefffd5fe25a66edba35fbef32f9b755b8")
    if debugfs is not None:
        run(debugfs, "-R", "dump /usr/lib/libIOKitCF.dylib libIOKitCF.dylib", "root.ext4")
    run("clang", "-O2", "-Wall", "-Werror", "-Wno-deprecated-declarations",
        *(["-DSOPHIA_PRIVATE_WM"] if private else []),
        "-I", CACHE, source, HERE / "virt_frame.c", HERE / "frame_transfer.c",
        "-L.", "-lIOKitCF", "-o", "virt-frame")
    return files


def sandbox_files():
    cc = ["clang", "-arch", "arm64", "-mmacosx-version-min=15.0", "-O2",
          "-std=c11", "-Wall", "-Wextra", "-Werror"]
    probe = HERE.parents[1] / "crates/sophia-runtime/tests/support/launch_channel_probe.c"
    run(*cc, HERE / "sandbox_check.c", "-o", "sandbox-check")
    run(*cc, "-DSOPHIA_PROBE_NO_PROCFS", "-DSOPHIA_PROBE_SINGLE_PROCESS",
        probe, HERE / "sandbox_resources.c", "-o", "wm-check")
    shutil.copy(HERE / "wm-check.sb", "wm-check.sb")
    return [(name, name) for name in ("sandbox-check", "wm-check", "wm-check.sb")]


def prepare(binary, profiles=None):
    image = fetch(f"{ASSETS}/{IMAGE}", "2004c5a2c70ed3487934f074a4a5595b45a491f86c86ab92e66df589a125adcc")
    run("zstd", "-qd", image, "-o", "guest.img")
    if profiles and profiles.kernel:
        shutil.copyfile(profiles.kernel, "kernel")
        with open("kernel", "rb") as source:
            digest = hashlib.file_digest(source, "sha256").hexdigest()
        print(f"Development kernel SHA256 {digest}", flush=True)
    else:
        kernel = fetch(f"{ASSETS}-kernel-fix/{KERNEL}", "f9e7772e26cec5a12c0e6a00e7d69cb60a06338735a516221b1e7866f7f0f434")
        with open("kernel", "wb") as out:
            run("xz", "-dc", kernel, stdout=out)
    # These offsets belong to the pinned disk. Only the temporary copy is edited.
    run("mcopy", "-o", "-i", "guest.img@@1048576", "kernel", "::/EFI/BOOT/kernel")
    if profiles and profiles.kernel:
        run("mcopy", "-i", "guest.img@@1048576", "::/EFI/BOOT/kernel", "readback")
        verify("readback", digest)
    root_offset = 769 * 1024**2
    with open("guest.img", "r+b") as disk:
        disk.seek(root_offset)
        with open("root.ext4", "wb") as root:
            root_bytes = 512 * 1024**2
            for _ in range(512):
                root.write(disk.read(1024**2))
        if Path("root.ext4").stat().st_size != root_bytes:
            raise ValueError("missing guest root")
        debugfs = Path(subprocess.check_output(["brew", "--prefix", "e2fsprogs"], text=True).strip()) / "sbin/debugfs"
        files = desktop_files(binary, debugfs, profiles is not None) if binary else sandbox_files()
        if profiles:
            files.extend(profiles.files())
        if profiles and not binary:
            # Keep long suites off the serial input line. Verify the script with the binaries.
            Path("profile-tests").write_bytes(profiles.command() + b"\n")
            files.append(("profile-tests", "profile-tests"))
        for src, dest in files:
            run(debugfs, "-w", "-R", f"write {src} /{dest}", "root.ext4", stdout=sys.stderr)
            run(debugfs, "-R", f"dump /{dest} verify-{dest}", "root.ext4")
            if Path(f"verify-{dest}").read_bytes() != Path(src).read_bytes():
                raise ValueError(f"guest file mismatch: {dest}")
        disk.seek(root_offset)
        with open("root.ext4", "rb") as root:
            shutil.copyfileobj(root, disk)


def command(stream, name, **args):
    stream.write(json.dumps(dict(execute=name, arguments=args)).encode()+b"\n")
    while True:
        response = json.loads(stream.readline())
        if "error" in response:
            raise RuntimeError(response["error"])
        if "return" in response:
            return


def frame_matches(stream, reference):
    command(stream, "screendump", filename="screen.ppm")
    magic, size, maximum, data = Path("screen.ppm").read_bytes().split(b"\n", 3)
    width, height = map(int, size.split())
    if ((magic, maximum) != (b"P6", b"255") or width < 640 or height < 360
            or len(data) != width * height * 3):
        raise ValueError("unexpected virtual head")
    # The pinned guest doubles each pixel and centers the picture.
    if (width, height) != (1280, 800):
        raise ValueError("unexpected desktop geometry")
    border = bytes(40 * width * 3)
    if not data.startswith(border) or not data.endswith(border):
        return False
    row = width * 3
    doubled = bytearray(row * 360)
    for channel in range(6):
        doubled[channel::6] = reference[2 - channel % 3::4]
    return all(data[(40 + 2*y)*row:(42 + 2*y)*row] == doubled[y*row:(y+1)*row] * 2
               for y in range(360))


def compare(stream, reference):
    # The serial marker can precede the virtual head's next refresh. Keep
    # the guest on this frame until the exact image arrives or time expires.
    deadline = time.monotonic() + 1
    attempts = 1
    while not frame_matches(stream, reference):
        if time.monotonic() >= deadline:
            raise ValueError("QEMU pixels differ from the native scene")
        attempts += 1
        time.sleep(.05)
    print(f"Exact frame match after {attempts} readback(s)")


def check_tablet(stream, pictures):
    for (x, y), expected in zip(CLICKS, pictures, strict=True):
        events = [dict(type="abs", data=dict(axis="x", value=x * 2 * 32768 // 1280)),
                  dict(type="abs", data=dict(axis="y", value=(40 + y * 2) * 32768 // 800))]
        for down in (True, False):
            button = dict(type="btn", data=dict(button="left", down=down))
            command(stream, "input-send-event", events=events + [button])
            time.sleep(.05)
        compare(stream, expected)
        print(f"USB tablet selected surface at {x}, {y}", flush=True)
    command(stream, "send-key", keys=[dict(type="qcode", data="r")])


def guest_status(log):
    # A long echoed command can wrap immediately before the literal EXIT=$?.
    for line in log.splitlines(keepends=True):
        if line.startswith(b"EXIT=") and line.endswith((b"\r", b"\n")):
            code = line[5:].rstrip(b"\r\n")
            if code.isdigit():
                return int(code)
    return None


def interact(vm, private=False):
    keys = ("3 adds a window, Super+h/l move focus, Super+1/2/3 switch workspaces, "
            "R restarts the WM") if private else "Space steps, R resets"
    print(f"PureDarwin ready. Click to focus, {keys}, Return or Esc quits.", flush=True)
    with open("serial", "rb") as serial:
        serial.seek(max(0, os.fstat(serial.fileno()).st_size - 1024))
        tail = b""
        while vm.poll() is None:
            tail = tail[-1024:] + serial.read(4096)
            if b"panic(cpu" in tail:
                raise RuntimeError(f"desktop stopped: {tail!r}")
            status = guest_status(tail)
            if status == 0:
                return
            if status is not None:
                raise RuntimeError(f"desktop stopped: {tail!r}")
            time.sleep(.25)
    if vm.returncode:
        raise RuntimeError(f"QEMU exited with {vm.returncode}: {tail!r}")


def exercise(vm, reference, sandbox, profiles=None, full=None):
    def wait(marker):
        deadline = time.monotonic() + 120
        while time.monotonic() < deadline:
            log = Path("serial").read_bytes()
            status = guest_status(log)
            if vm.poll() is not None or b"panic(cpu" in log or status not in (None, 0):
                break
            if (status == 0 if marker == b"EXIT=0" else marker in log):
                return
            time.sleep(.1)
        raise RuntimeError(f"guest did not reach {marker!r}: {log[-800:]!r}")

    if full:
        wait(b"SOPHIA_FULL_BOOT")
        wait(b"SOPHIA_LIBRARY_OK")
        print("PASS  Guest libsandbox compiled and freed a profile", flush=True)
        if sandbox:
            wait(b"EXIT=0")
            profiles.check(Path("serial").read_bytes())
            return
    else:
        wait(b"2004h")
    if sandbox:
        guest_command = b"uname -a; /sandbox-check"
        if profiles:
            guest_command += b" && . /profile-tests"
        vm.stdin.write(guest_command + b"; echo EXIT=$?\r")
        vm.stdin.flush()
        wait(b"EXIT=0")
        log = Path("serial").read_bytes()
        if b"DEBUG_ARM64_VIRT" not in log or b"SOPHIA_SANDBOX_OK" not in log.splitlines():
            raise RuntimeError(f"sandbox check failed: {log[-1200:]!r}")
        if profiles:
            profiles.check(log)
        print("PASS  PureDarwin enforced the file grants and the child used both streams")
        return
    if not full:
        vm.stdin.write(b"uname -a; /virt-frame --desktop; echo EXIT=$?\r")
        vm.stdin.flush()
    wait(b"SOPHIA_MACH_FRAME 1 R")
    log = Path("serial").read_bytes()
    if b"DEBUG_ARM64_VIRT" not in log or b"IOVirtIOGPU" not in log:
        raise ValueError("wrong desktop kernel or framebuffer")
    if reference is None:
        return interact(vm, profiles is not None)
    with socket.socket(socket.AF_UNIX) as monitor:
        monitor.settimeout(8)
        monitor.connect("qmp")
        with monitor.makefile("rwb", buffering=0) as stream:
            if "QMP" not in json.loads(stream.readline()):
                raise ValueError("missing QMP greeting")
            command(stream, "qmp_capabilities")
            if profiles:
                profiles.check(stream, wait, command, compare)
                vm.wait(timeout=8)
                return
            for index, action in enumerate(SEQUENCE):
                if index == 1:
                    check_tablet(stream, reference[len(SEQUENCE):])
                    print("Waiting past the old 45-second guest timeout", flush=True)
                    time.sleep(47)
                if index:
                    key = "spc" if action == "next" else "r"
                    command(stream, "send-key", keys=[dict(type="qcode", data=key)], **{"hold-time": 30})
                compare(stream, reference[index])
                print(f"Mach frame {index + 1} {action} BGRA control SHA256 "
                      f"{hashlib.sha256(reference[index]).hexdigest()}")
            command(stream, "send-key", keys=[dict(type="qcode", data="ret")])
            wait(b"EXIT=0")
            command(stream, "quit")
    vm.wait(timeout=8)
    print("PASS  Desktop survived idle, matched all full-screen frames and exited on Return")


def native_frames(binary):
    actions = SEQUENCE + [f"{x} {y}" for x, y in CLICKS]
    commands = "".join(action + "\n" for action in actions).encode()
    raw = subprocess.check_output([binary], input=commands, timeout=10)
    reference = [raw[i:i+FRAME] for i in range(0, len(raw), FRAME)]
    steps = reference[:len(SEQUENCE)]
    if (len(raw) != FRAME * len(actions) or steps[-1] != steps[0]
            or len(set(steps[:-1])) != len(SEQUENCE) - 1):
        raise ValueError("native control did not step and reset")
    if reference[-2] == reference[0] or reference[-1] != reference[0]:
        raise ValueError("native control did not change focus and restore it")
    return reference


def boot(binary, reference, profiles=None, full=None):
    if full:
        extra = full.stage(binary, profiles, desktop_files)
        machine = "virt,highmem=on,highmem-mmio=off,highmem-ecam=off,highmem-redists=off,gic-version=3"
        memory = "6144"
        disk = "file=guest.img,format=qcow2,if=none,id=disk"
    else:
        prepare(binary, profiles)
        extra = profiles.extra_drives() if profiles else []
        machine = "virt,highmem=off,gic-version=3"
        memory = "2048"
        disk = "file=guest.img,format=raw,if=none,snapshot=on,id=disk"
    firmware = Path(subprocess.check_output(["brew", "--prefix", "qemu"], text=True).strip()) / "share/qemu/edk2-aarch64-code.fd"
    args = ["qemu-system-aarch64", "-machine", machine,
            "-cpu", "host", "-accel", "hvf", "-smp", "2", "-m", memory, "-bios", firmware,
            "-device", "virtio-gpu-pci",
            "-drive", disk,
            "-device", "virtio-blk-pci,drive=disk", "-nic", "none",
            "-display", "cocoa,show-cursor=on" if binary and reference is None else "none",
            "-serial", "stdio", "-no-reboot"]
    args.extend(extra)
    args.extend(["-device", "qemu-xhci", "-device", "usb-kbd", "-device", "usb-tablet"])
    if reference is not None:
        args.extend(["-qmp", "unix:qmp,server=on,wait=off"])
    elif binary is not None:
        args.extend(["-name", "Sophia | PureDarwin ARM64"])
    with open("serial", "wb") as log, subprocess.Popen(args, stdin=subprocess.PIPE, stdout=log, stderr=log) as vm:
        try:
            exercise(vm, reference, binary is None, profiles, full)
        finally:
            if vm.poll() is None:
                vm.kill()


def run_wm(session, bundle, checking):
    """Run the CLI fixture or an external desktop's input and frame checks."""
    from full_guest import FullGuest
    from sandbox_profiles import RustCheck

    full = FullGuest(bundle, session.kernel, verify) if bundle else None
    if full and checking:
        with tempfile.TemporaryDirectory() as tmp, chdir(tmp):
            boot(None, None, RustCheck(session.pd, session.fork), full)
    with tempfile.TemporaryDirectory() as tmp, chdir(tmp):
        boot(session.build(), True if checking else None, session, full)


if __name__ == "__main__":
    from sandbox_profiles import PROFILES, ProfileCheck, RustCheck

    profiles = None
    if sys.argv[1:2] in (["wm"], ["wm-check"]):
        from private_session import PrivateSession
        if len(sys.argv) != 7 and not (len(sys.argv) == 9 and sys.argv[7] == "--full"):
            raise SystemExit("expected wm or wm-check PD PROCAGE KERNEL WM PROFILE [--full BUNDLE]")
        session = PrivateSession(*sys.argv[2:7])
        run_wm(session, sys.argv[8] if len(sys.argv) == 9 else None, sys.argv[1] == "wm-check")
        raise SystemExit(0)
    if len(sys.argv) in (4, 5) and sys.argv[1] == "rust-check":
        binary = None
        profiles = RustCheck(*sys.argv[2:])
    elif len(sys.argv) in (3, 4) and sys.argv[1] in PROFILES:
        binary = None
        profiles = ProfileCheck(*sys.argv[1:])
    elif sys.argv[1:] == ["sandbox-check"]:
        binary = None
    elif len(sys.argv) == 3 and sys.argv[2] in ("desktop", "desktop-check"):
        binary = Path(sys.argv[1]).resolve(strict=True)
    else:
        modes = " | ".join(PROFILES)
        raise SystemExit(f"expected sandbox-check, rust-check PD_TREE PROCAGE_TREE [KERNEL], ({modes}) PD_TREE [KERNEL], or a binary and desktop or desktop-check")
    with tempfile.TemporaryDirectory() as tmp:
        os.chdir(tmp)
        boot(binary, native_frames(binary) if binary and sys.argv[-1] == "desktop-check" else None, profiles)
