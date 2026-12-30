"""Use a read-only virt-full bundle and a fresh ext4 input disk per boot."""
import json
from pathlib import Path
import shutil
import subprocess

HERE = Path(__file__).resolve().parent


class FullGuest:
    def __init__(self, directory, kernel, verify, *, development_control=False):
        self.development_control = development_control
        self.root = Path(directory).resolve(strict=True)
        hashes = json.loads((self.root / "manifest.json").read_text())
        for name in ["stock.qcow2", "dev.qcow2", "libIOKitCF.dylib"]:
            verify(self.root / name, hashes[name])
        verify(kernel, hashes["kernel"])
        verify(HERE / "full_boot.zsh", hashes["startup"])
        for name, parent in [("stock.qcow2", None), ("dev.qcow2", "stock.qcow2")]:
            info = json.loads(subprocess.check_output(
                ["qemu-img", "info", "-f", "qcow2", "--output=json", self.root / name]))
            if (info.get("backing-filename") != parent or
                    (parent and info.get("backing-filename-format") != "qcow2")):
                raise ValueError(f"unexpected backing file for {name}")
        print("Full guest SHA256", hashes, flush=True)

    def stage(self, binary, profiles, desktop_files):
        control = binary is None
        # Give the VM a stable relative disk name even when the bundle's path
        # contains commas. Keep the relative backing file beside its overlay.
        Path("bundle").symlink_to(self.root, target_is_directory=True)
        image = "stock" if control and not self.development_control else "dev"
        subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-F", "qcow2",
                        "-b", f"bundle/{image}.qcow2", "guest.img"], check=True)
        sbin = Path(subprocess.check_output(
            ["brew", "--prefix", "e2fsprogs"], text=True).strip()) / "sbin"
        files = []
        if control:
            Path("control").touch()
            files.append(("control", "control"))
        else:
            shutil.copyfile(self.root / "libIOKitCF.dylib", "libIOKitCF.dylib")
            files.extend(desktop_files(binary, None, True))
        files.extend(profiles.files())
        subprocess.run(["clang", "-arch", "arm64", "-O2", "-Wall", "-Werror",
                        HERE / "check_library.c", "-o", "check-library"], check=True)
        files.append(("check-library", "check-library"))
        staging = Path("input")
        staging.mkdir()
        for src, name in files:
            shutil.copy(src, staging / name)
        subprocess.run([sbin / "mke2fs", "-q", "-F", "-t", "ext4", "-b", "4096",
                        "-O", "^orphan_file", "-d", staging, "input.ext4", "96M"], check=True)
        for src, name in files:
            copy = Path("verify-" + name)
            subprocess.run([sbin / "debugfs", "-R", f"dump /{name} {copy}", "input.ext4"],
                           check=True)
            if copy.read_bytes() != Path(src).read_bytes():
                raise ValueError(f"input disk mismatch for {name}")
        return ["-drive", "file=input.ext4,format=raw,if=none,snapshot=on,id=payload",
                "-device", "virtio-blk-pci,drive=payload"]
