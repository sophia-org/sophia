"""Check a Sophia CPU scene on an isolated PureDarwin ARM64 virt guest."""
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


def report_probe(host, output):
    result = json.loads(output)
    with open("peer-probe", "rb") as binary:
        digest = hashlib.file_digest(binary, "sha256").hexdigest()
    # A supervised fixture has no Session epoch or negotiated Mach transport.
    blockers = ["session_binding_unproved", "mach_transport_unnegotiated"]
    supervisor = result["supervisor"]
    if (not supervisor["initial"] or not supervisor["recheck"] or supervisor["other_matched"]
            or not supervisor["observed_exit"] or supervisor["stale_matched"]):
        blockers.append("supervised_child_match_unproved")
    for kind, expected in (("mach_share", "updated"), ("mach_copy", "original")):
        entry = result[kind]
        if (entry["create_kr"] or entry["read_kr"] or not entry["zero_padding"] or not entry["oversize_kr"]
                or not entry["write_kr"] or entry["reader_upgrade"] or not entry[expected]):
            blockers.append(f"{kind}_view_unproved")
    if result["seqpacket_errno"]:
        blockers.append("seqpacket_unavailable")
    peer = result["peer"]
    if not all(peer[key] for key in ("child_pid", "credentials", "token_matches", "exit_event", "eof")):
        blockers.append("child_identity_or_exit_unconfirmed")
    stream = result["stream"]
    if not stream["associated"]:
        blockers.append("record_association_unproved")
    for case in ("missing", "extra", "late", "partial", "overflow"):
        if not stream[case]["rejected"]:
            blockers.append(f"{case}_accepted")
        if not stream[case]["pipe_eof"]:
            blockers.append(f"{case}_cleanup_unproved")
    if not stream["overflow"]["ctrunc"]:
        blockers.append("truncation_unobserved")
    for kind in ("file", "shm"):
        source = result[kind]
        if "open_errno" in source:
            blockers.append(f"{kind}_unavailable")
            continue
        if not source["cloexec"]:
            blockers.append(f"{kind}_received_without_cloexec")
        if source["producer_change_visible"]:
            blockers.append(f"{kind}_mutable")
        if not source["regular"] or source["producer_grow"] or source["producer_shrink"]:
            blockers.append(f"{kind}_ring_source_unsuitable")
        if any(source[key] for key in ("reader_write", "reader_upgrade", "reader_map_write", "reader_resize")):
            blockers.append(f"{kind}_reader_writable")
    print(json.dumps(dict(host=host, probe_sha256=digest, decision="hold",
                          blockers=blockers, observations=result), sort_keys=True), flush=True)


def native_probe():
    run("clang", "-Wall", "-Wextra", "-Werror", HERE / "peer_probe.c",
        HERE / "frame_transfer.c", "-o", "peer-probe")
    output = subprocess.check_output(["./peer-probe"], timeout=25)
    report_probe("macOS", output)


def prepare(binary, session=False, app=False):
    image = fetch(f"{ASSETS}/{IMAGE}", "2004c5a2c70ed3487934f074a4a5595b45a491f86c86ab92e66df589a125adcc")
    kernel = fetch(f"{ASSETS}-kernel-fix/{KERNEL}", "f9e7772e26cec5a12c0e6a00e7d69cb60a06338735a516221b1e7866f7f0f434")
    run("zstd", "-qd", image, "-o", "guest.img")
    with open("kernel", "wb") as out:
        run("xz", "-dc", kernel, stdout=out)
    # These offsets belong to the exact image pinned above. Only the temporary
    # uncompressed copy is edited. The first partition holds the fixed kernel.
    run("mcopy", "-o", "-i", "guest.img@@1048576", "kernel", "::/EFI/BOOT/kernel")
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
        shutil.copy(binary, "payload")
        files = [("payload", "session" if session else "portable_scene")]
        if app:
            shutil.copy(binary.with_name("sophia-darwin-app"), "companion")
            files.append(("companion", "sophia-darwin-app"))
        if not session:
            source = fetch(GOP + "PDGOP.c", "cf33421d35371624694b2f2ccfd9273b79f214d44f7bd16ed80b5c0ac193bd87")
            fetch(GOP + "include/PDGOP.h", "37eef6a483eff5135dfc6dc5b018c0eefffd5fe25a66edba35fbef32f9b755b8")
            run(debugfs, "-R", "dump /usr/lib/libIOKitCF.dylib libIOKitCF.dylib", "root.ext4")
            run("clang", "-O2", "-Wall", "-Werror", "-Wno-deprecated-declarations",
                "-I", CACHE, source, HERE / "virt_frame.c", HERE / "frame_transfer.c",
                "-L.", "-lIOKitCF", "-o", "virt-frame")
            files.extend([("virt-frame", "virt-frame"), ("peer-probe", "peer-probe")])
        for src, dest in files:
            run(debugfs, "-w", "-R", f"write {src} /{dest}", "root.ext4", stdout=sys.stderr)
            run(debugfs, "-R", f"dump /{dest} verify-{dest}", "root.ext4")
            if Path(f"verify-{dest}").read_bytes() != Path(src).read_bytes():
                raise ValueError(f"guest executable mismatch: {dest}")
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
    # The guest console owns the pixels outside the scene.
    command(stream, "screendump", filename="screen.ppm")
    magic, size, maximum, data = Path("screen.ppm").read_bytes().split(b"\n", 3)
    width, height = map(int, size.split())
    if ((magic, maximum) != (b"P6", b"255") or width < 640 or height < 360
            or len(data) != width * height * 3):
        raise ValueError("unexpected virtual head")
    pixels = b"".join(data[y*width*3:y*width*3+1920] for y in range(360))
    return all(pixels[channel::3] == reference[2-channel::4] for channel in range(3))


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


def exercise(vm, reference, frames=None, stream_seconds=0):
    def wait(marker):
        deadline = time.monotonic() + 120 + stream_seconds
        while time.monotonic() < deadline:
            log = Path("serial").read_bytes()
            if vm.poll() is not None or b"panic(cpu" in log or any(line.startswith(b"EXIT=") and line != b"EXIT=0" for line in log.splitlines()):
                break
            if marker in log:
                return
            time.sleep(.1)
        raise RuntimeError(f"guest did not reach {marker!r}: {log[-800:]!r}")

    wait(b"2004h")
    if reference is None:
        if stream_seconds:
            # Only bounded integers from the host runner enter this command.
            slow_seconds = min(10, stream_seconds)
            script = (f"uname -a; /session --stream {stream_seconds} && "
                      f"/session --stream {slow_seconds} --slow; echo EXIT=$?\r")
            vm.stdin.write(script.encode("ascii"))
        elif frames is None:
            vm.stdin.write(b"uname -a; /session --check; echo EXIT=$?\r")
        elif frames["case"] == "app":
            vm.stdin.write(b"uname -a; /session --app; echo EXIT=$?\r")
        else:
            vm.stdin.write(b"uname -a; /session --frames; echo EXIT=$?\r")
        vm.stdin.flush()
        wait(b"\nEXIT=0")
        log = Path("serial").read_bytes()
        if b"DEBUG_ARM64_VIRT" not in log:
            raise ValueError("unexpected guest kernel")
        cases = [json.loads(line) for line in log.splitlines() if line.startswith(b'{"case":')]
        if stream_seconds:
            from check_stream import check_pair
            check_pair(cases, stream_seconds, slow_seconds)
            return
        if frames is not None:
            if cases != [frames]:
                raise ValueError(f"guest frames differ from native Session: {cases!r}")
            print(json.dumps(frames, sort_keys=True))
            return
        if [row["case"] for row in cases] != ["controls", "exit", "loss", "grant", "pending", "idle", "wrong-channel"]:
            raise ValueError("missing guest lifecycle result")
        for row in cases:
            print(json.dumps(row, sort_keys=True))
        return
    with socket.socket(socket.AF_UNIX) as monitor:
        monitor.settimeout(8)
        monitor.connect("qmp")
        with monitor.makefile("rwb", buffering=0) as stream:
            if "QMP" not in json.loads(stream.readline()):
                raise ValueError("missing QMP greeting")
            command(stream, "qmp_capabilities")
            # Keep the long diagnostic line off the guest console during readback.
            vm.stdin.write(b"uname -a; /portable_scene 1 && /virt-frame && /peer-probe; echo EXIT=$?\r")
            vm.stdin.flush()
            for index, action in enumerate(SEQUENCE):
                if index:
                    key = "spc" if action == "next" else "r"
                    command(stream, "send-key", keys=[dict(type="qcode", data=key)], **{"hold-time": 30})
                wait(f"SOPHIA_MACH_FRAME {index + 1} {action[0].upper()}".encode())
                compare(stream, reference[index])
                print(f"Mach frame {index + 1} {action} BGRA control SHA256 "
                      f"{hashlib.sha256(reference[index]).hexdigest()}")
            command(stream, "send-key", keys=[dict(type="qcode", data="ret")])
            wait(b"EXIT=0")
            command(stream, "quit")
    vm.wait(timeout=8)
    log = Path("serial").read_bytes()
    if b"DEBUG_ARM64_VIRT" not in log or b"IOVirtIOGPU" not in log:
        raise ValueError("wrong kernel or framebuffer")
    records = [line for line in log.splitlines() if line.startswith(b'{"kernel"')]
    if len(records) != 1:
        raise ValueError("missing or duplicate guest probe result")
    report_probe("PureDarwin", records[0])
    for line in log.splitlines():
        if line.startswith((b"Darwin puredarwin", b'{"scene"', b"display ")):
            print(line.decode())
    print(f"PASS  {len(SEQUENCE)} Mach frames matched the Mac through guest USB stepping and reset")


def main(binary):
    commands = "".join(action + "\n" for action in SEQUENCE).encode()
    raw = subprocess.check_output([binary, "window"], input=commands, timeout=10)
    reference = [raw[i:i+FRAME] for i in range(0, len(raw), FRAME)]
    if (len(raw) != FRAME * len(SEQUENCE) or reference[-1] != reference[0]
            or len(set(reference[:-1])) != len(SEQUENCE) - 1):
        raise ValueError("native control did not step and reset")
    boot(binary, reference)


def boot(binary, reference, frames=None, stream_seconds=0):
    prepare(binary, session=reference is None, app=frames is not None and frames["case"] == "app")
    firmware = Path(subprocess.check_output(["brew", "--prefix", "qemu"], text=True).strip()) / "share/qemu/edk2-aarch64-code.fd"
    args = ["qemu-system-aarch64", "-machine", "virt,highmem=off,gic-version=3",
            "-cpu", "host", "-accel", "hvf", "-smp", "2", "-m", "2048", "-bios", firmware,
            "-device", "virtio-gpu-pci",
            "-drive", "file=guest.img,format=raw,if=none,snapshot=on,id=disk",
            "-device", "virtio-blk-pci,drive=disk", "-nic", "none", "-display", "none",
            "-serial", "stdio", "-no-reboot"]
    if reference is not None:
        args.extend(["-device", "qemu-xhci", "-device", "usb-kbd", "-qmp", "unix:qmp,server=on,wait=off"])
    with open("serial","wb") as log, subprocess.Popen(args, stdin=subprocess.PIPE, stdout=log, stderr=log) as vm:
        try:
            exercise(vm, reference, frames, stream_seconds)
        finally:
            if vm.poll() is None:
                vm.kill()


if __name__ == "__main__":
    binary = None if sys.argv[1] == "--probe" else Path(sys.argv[1]).resolve(strict=True)
    with tempfile.TemporaryDirectory() as tmp:
        os.chdir(tmp)
        if sys.argv[2:] in (["--frames"], ["--ring"], ["--app"]):
            case = sys.argv[2][2:]
            expected = 2 if case == "frames" else 16
            mode = "--app" if case == "app" else "--frames"
            frames = json.loads(subprocess.check_output([binary, mode], timeout=10))
            if case == "app" and len(bytes.fromhex(frames["sequence_sha256"])) != 32:
                raise ValueError("missing app frame sequence digest")
            if (frames["case"] != case or frames["accepted"] != expected or frames["discarded"] != 3
                    or frames["bytes_per_frame"] != FRAME or len(set(frames["sha256"])) != 2
                    or not all(frames[key] for key in ("reset_denied", "revoked", "reaped", "stale_denied"))):
                raise ValueError("incomplete native frame proof")
            boot(binary, None, frames)
        elif sys.argv[2:3] == ["--stream"]:
            seconds = int(sys.argv[3]) if len(sys.argv) == 4 else 3
            if len(sys.argv) > 4 or not 1 <= seconds <= 120:
                raise ValueError("stream duration must be 1 to 120 seconds")
            boot(binary, None, stream_seconds=seconds)
        elif sys.argv[2:] == ["--session"]:
            boot(binary, None)
        else:
            native_probe()
            if binary is not None:
                main(binary)
