"""Prepare a local ARM64 virt-full test disk on the Linux build host."""
import hashlib
import json
import os
from pathlib import Path
import plistlib
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
JOBS = "/System/Library/LaunchDaemons"
DISABLED = ("org.puredarwin.argon", "com.apple.getty")
BOOT = "/etc/rc.server"


def digest(path):
    with open(path, "rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def partitions(table, size):
    if table["label"] != "gpt" or table["sectorsize"] != 512 or table["unit"] != "sectors":
        raise ValueError("expected a 512-byte GPT disk")
    esp, root = table["partitions"]
    if (esp["type"].upper() != "C12A7328-F81F-11D2-BA4B-00A0C93EC93B"
            or root["type"].upper() != "0FC63DAF-8483-4772-8E79-3D69D8477DE4"
            or root["name"] != "Darwin ext4 Root"
            or not (0 < esp["start"] < esp["start"] + esp["size"] <= root["start"]
                    < root["start"] + root["size"] <= table["lastlba"] + 1 <= size // 512)):
        raise ValueError("unexpected ARM64 virt partition layout")
    return [(p["start"] * 512, p["size"] * 512) for p in (esp, root)]


def run(*args):
    subprocess.run(args, check=True)


def stage_root(dest):
    def edit(command):
        run("debugfs", "-w", "-R", command, "root.ext4")

    def extract(path, local):
        run("debugfs", "-R", f"dump {path} {local}", "root.ext4")
        if not Path(local).stat().st_size:
            raise ValueError(f"empty guest file {path}")

    # The fixture needs both the virtual head and an uninterrupted serial
    # console. The stock getty can reset the terminal during test startup.
    for label in DISABLED:
        path = f"{JOBS}/{label}.plist"
        extract(path, label)
        if plistlib.loads(Path(label).read_bytes())["Label"] != label:
            raise ValueError(f"unexpected launch job at {path}")
        edit("rm " + path)
    extract("/usr/lib/libIOKitCF.dylib", "libIOKitCF.dylib")
    extract("/usr/lib/libsandbox.1.dylib", "sandbox")
    Path("libIOKitCF.dylib").replace(dest / "libIOKitCF.dylib")
    listing = subprocess.check_output(["debugfs", "-R", f"ls -p {JOBS}", "root.ext4"])
    if any((label + ".plist").encode() in listing for label in (*DISABLED, "org.sophia.test")):
        raise ValueError("unexpected competing launch job")
    # launchctl runs rc.server before it submits the system jobs. Hand off
    # once and return so the rest of the full userland starts normally.
    entries = subprocess.check_output(["debugfs", "-R", "ls -p /etc", "root.ext4"])
    if b"/rc.server/" in entries:
        raise ValueError("existing rc.server must be preserved")
    Path("job").write_bytes(b"#!/bin/sh\n/bin/zsh -f /start-test </dev/null >/dev/console 2>&1 &\n")
    Path("start").write_bytes((HERE / "full_boot.zsh").read_bytes())
    for local, guest in [("job", BOOT), ("start", "/start-test")]:
        edit(f"write {local} {guest}")
        for field, value in [("uid", 0), ("gid", 0), ("mode", "0100644")]:
            edit(f"set_inode_field {guest} {field} {value}")
        extract(guest, local + ".check")
        if digest(local) != digest(local + ".check"):
            raise ValueError(f"guest readback failed for {guest}")


def prepare(source, kernel, dest):
    table = json.loads(subprocess.check_output(["sfdisk", "--json", source]))["partitiontable"]
    (offset, size), (start, length) = partitions(table, source.stat().st_size)
    dest.mkdir()
    run("cp", "--sparse=always", "--reflink=auto", source, "disk.raw")
    # A Nix store image is read-only. Only our scratch copy needs writes.
    Path("disk.raw").chmod(0o600)
    run("dd", "if=disk.raw", "of=root.ext4", "bs=1M", f"skip={start}B", f"count={length}B",
        "conv=sparse", "status=none")
    stage_root(dest)
    run("dd", "if=root.ext4", "of=disk.raw", "bs=1M", f"seek={start}B", "conv=notrunc", "status=none")
    os.chdir(dest)
    run("qemu-img", "convert", "-c", "-f", "raw", "-O", "qcow2", "../disk.raw", "stock.qcow2")
    # A relative backing file keeps the pair movable. Only the ESP differs.
    run("dd", "if=../disk.raw", "of=esp", "bs=1M", f"skip={offset}B", f"count={size}B", "status=none")
    run("mcopy", "-i", "esp", "::/EFI/BOOT/kernel", "../stock")
    run("mcopy", "-o", "-i", "esp", kernel, "::/EFI/BOOT/kernel")
    run("mcopy", "-i", "esp", "::/EFI/BOOT/kernel", "../dev")
    if digest("../dev") != digest(kernel) or Path("esp").stat().st_size != size:
        raise ValueError("development kernel readback failed")
    run("qemu-img", "create", "-f", "qcow2", "-F", "qcow2", "-b", "stock.qcow2", "dev.qcow2")
    run("qemu-io", "-f", "qcow2", "-c", f"write -s esp {offset} {size}", "dev.qcow2")
    run("dd", "if=esp", "of=../disk.raw", "bs=1M", f"seek={offset}B", "conv=notrunc", "status=none")
    run("qemu-img", "compare", "-f", "raw", "-F", "qcow2", "../disk.raw", "dev.qcow2")
    Path("esp").unlink()
    hashes = {name: digest(name) for name in ["stock.qcow2", "dev.qcow2", "libIOKitCF.dylib"]}
    hashes.update(image=digest(source), stock=digest("../stock"), kernel=digest(kernel),
                  sandbox=digest("../sandbox"), startup=digest("../start"))
    Path("manifest.json").write_text(json.dumps(hashes, indent=2) + "\n")


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit("usage: prepare_full.py RAW_IMAGE DEVELOPMENT_KERNEL NEW_DIRECTORY")
    image, kernel, output = [Path(name).resolve() for name in sys.argv[1:]]
    if output.exists():
        raise SystemExit(f"output already exists: {output}")
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        os.chdir(tmp)
        prepare(image, kernel, Path(tmp) / "bundle")
        os.chdir(output.parent)
        (Path(tmp) / "bundle").rename(output)
