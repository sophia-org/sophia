"""Drive only this child QEMU's synthetic virtio keyboard."""
from pathlib import Path
import re, subprocess, sys, threading, time

root, log = sys.argv[1:]
args = """timeout -k 3s 100s env -i PATH=/usr/bin:/bin LANG=C
bwrap --die-with-parent --unshare-net --unshare-pid --ro-bind /usr /usr
--symlink usr/lib /lib --symlink usr/lib /lib64 --proc /proc --dev /dev
--dev-bind /dev/kvm /dev/kvm""".split()
for name in ('kernel', 'initrd'):
    args.extend(['--ro-bind', str(Path(root)/name), '/'+name])
args += """--tmpfs /tmp -- qemu-system-x86_64 -nodefaults -no-user-config
-display none -no-reboot -machine q35,accel=kvm -cpu host -smp 4 -m 6144
-net none -monitor none -device virtio-vga,max_outputs=1
-device virtio-keyboard-pci -device virtio-mouse-pci -serial mon:stdio
-kernel /kernel -initrd /initrd -append""".split()
args.append("console=ttyS0 quiet loglevel=3 rdinit=/init sophia.t461=disposable panic=-1")
events = {
    b"desktop refocus first": [(1, "meta_l-f8"), (5, "spc")],
    b"desktop pressure cold applied": [(2, "meta_l-f10")],
    b"desktop sample=cold-ready": [
        (1, "meta_l-f10"), (2, "spc"), (3, "meta_l-f11"), (4, "spc"),
        (5, "meta_l-f9"), (6, "spc"), (7, "meta_l-spc"), (8, "a"), (9, "esc")],
    b"desktop pressure warm applied": [(2, "meta_l-f10")],
    b"desktop sample=warm-ready": [
        (1, "spc"), (2, "meta_l-f10"), (3, "spc"),
        (4, "meta_l-spc"), (5, "a"), (6, "esc")],
}


def keys(schedule):
    try:
        start = time.monotonic()
        for second, key in schedule:
            time.sleep(max(0, start + second - time.monotonic()))
            if vm.poll() is not None:
                break
            vm.stdin.write(b'\x01c'+f'sendkey {key}\n'.encode()+b'\x01c')
            vm.stdin.flush()
    except (BrokenPipeError, ValueError):
        pass

def boot_ack(line, seen):
    if line.startswith(b"desktop pressure boot applied "):
        seen.add(b"boot")
    if b"boot" not in seen:
        return False
    if line.startswith(b"sophia_live_session schema=1 status=desktop_ready "):
        seen.add(b"ready")
    match = re.match(rb"sophia_pixel_pressure role=(shell|native) state=(restricted|critical|normal) ", line)
    if match:
        if match[2] == b"normal":
            seen.discard(match[1])
        else:
            seen.add(match[1])
    if len(seen) == 4:
        seen.clear()
        return True
    return False


seen = set()
with open(log, 'xb') as out, subprocess.Popen(args, stdin=subprocess.PIPE,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as vm:
    for line in vm.stdout:
        out.write(line.replace(b'\r',b''))
        out.flush()
        if boot_ack(line, seen):
            vm.stdin.write(b"observed\n")
            vm.stdin.flush()
        for marker, schedule in events.items():
            if line.startswith(marker):
                threading.Thread(target=keys, args=(schedule,), daemon=True).start()
    sys.exit(vm.wait())
