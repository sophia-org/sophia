"""Host checks for preparing and opening the ARM64 virt-full guest."""
from contextlib import chdir
import json
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile
import unittest

from full_guest import FullGuest, HERE
from prepare_full import DISABLED, JOBS, digest, partitions, stage_root
from puredarwin import verify


class LayoutTest(unittest.TestCase):
    def setUp(self):
        self.esp = dict(start=2048, size=131072, type="c12a7328-f81f-11d2-ba4b-00a0c93ec93b")
        self.root = dict(start=133120, size=16777216, name="Darwin ext4 Root",
                         type="0FC63DAF-8483-4772-8E79-3D69D8477DE4")
        self.table = dict(label="gpt", sectorsize=512, unit="sectors", lastlba=16912350,
                          partitions=[self.esp, self.root])
        self.size = 16912384 * 512

    def test_uses_actual_extents(self):
        self.assertEqual(partitions(self.table, self.size),
                         [(1 << 20, 64 << 20), (65 << 20, 8192 << 20)])
        self.root["start"] += 256
        self.assertEqual(partitions(self.table, self.size)[1][0], (65 << 20) + 256 * 512)

    def test_rejects_truncation_overlap_and_wrong_root(self):
        with self.assertRaises(ValueError):
            partitions(self.table, self.size // 2)
        for change in [dict(start=2048), dict(size=0), dict(name="other"), dict(type=self.esp["type"])]:
            with self.subTest(change=change), self.assertRaises(ValueError):
                partitions(dict(self.table, partitions=[self.esp, self.root | change]), self.size)


@unittest.skipUnless(shutil.which("debugfs") and shutil.which("mke2fs"), "requires e2fsprogs")
class StartupTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.enterContext(chdir(tmp.name))
        Path("bundle").mkdir()
        Path("root/etc").mkdir(parents=True)
        jobs = Path("root" + JOBS)
        jobs.mkdir(parents=True)
        for label in DISABLED:
            (jobs / f"{label}.plist").write_bytes(plistlib.dumps(dict(Label=label)))
        libs = Path("root/usr/lib")
        libs.mkdir(parents=True)
        for name in ("libIOKitCF.dylib", "libsandbox.1.dylib"):
            (libs / name).write_bytes(b"library")

    def prepare(self):
        subprocess.run(["mke2fs", "-q", "-F", "-t", "ext4", "-d", "root", "root.ext4", "16M"],
                       check=True)
        stage_root(Path("bundle"))

    def test_startup_hands_off_and_returns(self):
        self.prepare()
        hook = subprocess.check_output(["debugfs", "-R", "cat /etc/rc.server", "root.ext4"])
        self.assertIn(b"/bin/zsh -f /start-test", hook)
        self.assertTrue(hook.rstrip().endswith(b"&"))
        self.assertEqual(Path("start.check").read_bytes(), (HERE / "full_boot.zsh").read_bytes())

    def test_existing_boot_hook_is_never_replaced(self):
        Path("root/etc/rc.server").write_bytes(b"original")
        with self.assertRaisesRegex(ValueError, "existing rc.server"):
            self.prepare()
        hook = subprocess.check_output(["debugfs", "-R", "cat /etc/rc.server", "root.ext4"])
        self.assertEqual(hook, b"original")


class BundleTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.kernel = self.root / "kernel"
        self.kernel.write_bytes(b"development")
        (self.root / "libIOKitCF.dylib").write_bytes(b"library")
        subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "stock.qcow2", "1M"],
                       cwd=self.root, check=True)
        subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-F", "qcow2",
                        "-b", "stock.qcow2", "dev.qcow2"], cwd=self.root, check=True)
        self.manifest()

    def manifest(self):
        hashes = {name: digest(self.root / name)
                  for name in ("stock.qcow2", "dev.qcow2", "libIOKitCF.dylib", "kernel")}
        hashes["startup"] = digest(HERE / "full_boot.zsh")
        (self.root / "manifest.json").write_text(json.dumps(hashes))

    def test_kernel_and_bundle_must_match(self):
        FullGuest(self.root, self.kernel, verify)
        for name in ("kernel", "stock.qcow2", "dev.qcow2", "libIOKitCF.dylib"):
            path = self.root / name
            saved = path.read_bytes()
            path.write_bytes(b"changed")
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "checksum mismatch"):
                FullGuest(self.root, self.kernel, verify)
            path.write_bytes(saved)

    def test_overlay_must_reference_local_stock_image(self):
        subprocess.run(["qemu-img", "rebase", "-u", "-f", "qcow2", "-F", "qcow2",
                        "-b", "../stock.qcow2", "dev.qcow2"], cwd=self.root, check=True)
        self.manifest()
        with self.assertRaisesRegex(ValueError, "backing file"):
            FullGuest(self.root, self.kernel, verify)


if __name__ == "__main__":
    unittest.main()
