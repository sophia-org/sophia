"""Small offline controls for the t256 guest comparison. No QEMU or root required."""
import importlib.util
from pathlib import Path
import tempfile
import unittest

SOURCE = Path(__file__).resolve().parents[1] / "probes/t256/verify.py"
SPEC = importlib.util.spec_from_file_location("native_roles", SOURCE)
check = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(check)

ELF = b"\x7fELF"
LIB = "nix/store/example/lib/"
PINS = {
    "roles": {"usr/bin/wm-example": check.digest(ELF)},
    "shell": {"usr/bin/menu-example": check.digest(ELF), "usr/bin/bar-test": check.digest(ELF)},
}
SHELL = """launcher guest=test uid=1000 lock=65536
test fixture::menu_input_while_the_panel_is_drawing ... native-bar allocation=1280x24
native-bar generation=1 bytes=122880 prepared=1 presented=1
native-bar generation=2 bytes=122880 prepared=1 presented=1
paired menu=aaaaaaaaaaaaaaaa edited=bbbbbbbbbbbbbbbb panel-frames=2 readers=1
ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 8 filtered out; finished in 2.0s
pull-intake pids_peak=2 memory_peak=20480 final=empty
launcher guest complete owner=0 p1=empty p2=empty parent=empty
"""
ROLES = """launcher guest=test uid=1000 lock=65536
test fixture::direct_lock_replaces_the_revoked_renderer_and_retains_its_sealed_frame ... ok
test fixture::native_broker_proves_identity_disclosure_and_reaping ... ok
test fixture::native_wm_recovers_with_the_session_broker_connected ... WM backend LinuxWmProbe
WM frame 1 2 done
WM frame 1 3 done
WM retiring 1
WM frame 2 2 done
WM retiring 2
ok
test fixture::native_proof_peer_uses_direct_output_and_owner_settlement ... ok
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 8 filtered out; finished in 2.0s
pull-intake pids_peak=0 memory_peak=0 final=empty
launcher guest complete owner=0 p1=empty p2=empty parent=empty
"""


def entry(path, data=b"", mode=0o100755):
    name = path.encode() + b"\0"
    fields = [1, mode, 0, 0, 1, 0, len(data), 0, 0, 0, 0, len(name), 0]
    header = b"070701" + b"".join(b"%08x" % field for field in fields) + name
    return header + bytes(-len(header) % 4) + data + bytes(-len(data) % 4)


TRAILER = entry("TRAILER!!!", mode=0)


def archive(guest, session=ELF, extra=b""):
    dirs = [".", "usr", "usr/bin", "nix", "nix/store", "nix/store/example", LIB[:-1]]
    entries = [entry(d, mode=0o40755) for d in dirs]
    entries += [entry("init", ELF), entry(check.SESSION[guest], session),
                entry(LIB + "ld-linux-x86-64.so.2", ELF), entry(LIB + "libc.so.6", ELF)]
    names = ("lock-peer", "output-peer", "sophia-metadata-broker") if guest == "roles" else (
        "menu-example", "bar-test")
    suffix = ".sophia-elf" if guest == "roles" else ".sophia-runtime"
    digest = check.digest(ELF)
    manifest = (f"program {digest}\nloader {digest} /{LIB}ld-linux-x86-64.so.2\n"
                f"library {digest} /{LIB}libc.so.6\n").encode()
    for name in names:
        entries.append(entry("usr/bin/" + name, ELF))
        entries.append(entry("usr/bin/" + name + suffix, manifest, 0o100644))
    for name in (("false", "wm-example") if guest == "roles" else ("sophia-intake",)):
        entries.append(entry("usr/bin/" + name, ELF))
    return b"".join(entries) + extra + TRAILER


class NativeRoleEvidence(unittest.TestCase):
    def test_receipt_checks_session_images_and_serial_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            files = {"portable/session": ELF, "shell/initrd": archive("shell"),
                     "roles/initrd": archive("roles"), "shell/compared.log": SHELL.encode(),
                     "roles/compared.log": ROLES.encode()}
            for name, data in files.items():
                (root / name).parent.mkdir(exist_ok=True)
                (root / name).write_bytes(data)
            receipt = "".join(f"{check.digest(data)}  {name}\n" for name, data in files.items())
            (root / "receipt").write_text(receipt)
            client_file = root / "clients"
            reviewed = "".join(f"{pin}  {guest}/{path}\n" for guest, programs in PINS.items()
                               for path, pin in programs.items())
            for bad in (reviewed + reviewed, reviewed.replace("roles/", "../"),
                        reviewed.split("\n", 1)[1], reviewed.replace(check.digest(ELF), check.digest(b"other"))):
                client_file.write_text(bad)
                with self.assertRaises(ValueError):
                    check.verify(root, client_file)
            client_file.write_text(reviewed)
            self.assertEqual(check.verify(root, client_file), check.digest(ELF))
            for name, data in files.items():
                with self.subTest(name=name), self.assertRaises(ValueError):
                    (root / name).write_bytes(data + b"changed")
                    check.verify(root, client_file)
                (root / name).write_bytes(data)
            for bad in (receipt + receipt, receipt.split("\n", 1)[1], receipt.replace("roles/", "../")):
                with self.assertRaises(ValueError):
                    (root / "receipt").write_text(bad)
                    check.verify(root, client_file)

    def test_no_wrapper_extra_program_alias_or_second_archive(self):
        for extra in (entry("usr/bin/bwrap", ELF), entry("nix/store/a-bubblewrap", mode=0o40755),
                      entry("usr/bin/helper", ELF), entry("usr/bin/false", ELF),
                      entry("usr/bin/../helper", ELF), entry("lib", b"usr/bin/bwrap", 0o120777)):
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                check.inspect_image(archive("roles", extra=extra), "roles", check.digest(ELF), PINS["roles"])
        image = archive("roles")
        for data in (image[:-1], image + archive("shell"), image[2:], image + b"\0more"):
            with self.assertRaises(ValueError):
                check.inspect_image(data, "roles", check.digest(ELF), PINS["roles"])

    def test_distinct_builds_or_damaged_package(self):
        with self.assertRaisesRegex(ValueError, "Session differs"):
            check.inspect_image(archive("roles", session=ELF + b"old"), "roles", check.digest(ELF), PINS["roles"])
        image = archive("shell")
        for bad in (image.replace(b"loader ", b"broken "), image.replace(b"library ", b"font    "),
                    image.replace(b"program ", b"changed "), image.replace(b"/libc.so.6\n", b"/libd.so.6\n")):
            with self.assertRaises(ValueError):
                check.inspect_image(bad, "shell", check.digest(ELF), PINS["shell"])

    def test_package_alias_uses_the_file_in_the_archive(self):
        target_dir = "nix/store/other/lib"
        target = target_dir + "/libc.so.6"
        alias = entry(LIB + "libc.so.6", b"../../other/lib/libc.so.6", 0o120777)
        image = archive("roles").replace(entry(LIB + "libc.so.6", ELF), alias)
        dirs = entry("nix/store/other", mode=0o40755) + entry(target_dir, mode=0o40755)
        image = image[:-len(TRAILER)] + dirs
        check.inspect_image(image + entry(target, ELF) + TRAILER, "roles", check.digest(ELF), PINS["roles"])
        with self.assertRaisesRegex(ValueError, "package target mismatch"):
            check.inspect_image(image + entry(target, ELF + b"old") + TRAILER, "roles", check.digest(ELF), PINS["roles"])
        with self.assertRaisesRegex(ValueError, "unresolved"):
            check.inspect_image(image + TRAILER, "roles", check.digest(ELF), PINS["roles"])

    def test_clients_selected_by_reviewed_path_and_bytes(self):
        renamed = archive("roles").replace(b"wm-example", b"another-wm")
        check.inspect_image(renamed, "roles", check.digest(ELF), {"usr/bin/another-wm": check.digest(ELF)})
        with self.assertRaises(ValueError):
            check.inspect_image(renamed, "roles", check.digest(ELF), PINS["roles"])
        alias = entry("nix/store/example/target", mode=0o40755) + entry(
            "nix/store/example/target/release", mode=0o40755)
        for data in (ELF, ELF + b"other"):
            image = archive("shell", extra=alias + entry("nix/store/example/target/release/client", data))
            if data == ELF:
                check.inspect_image(image, "shell", check.digest(ELF), PINS["shell"])
            else:
                with self.assertRaisesRegex(ValueError, "package copy differs"):
                    check.inspect_image(image, "shell", check.digest(ELF), PINS["shell"])

    def test_success_cannot_move_between_tests(self):
        moved = ROLES.replace("frame ... ok", "frame ... ", 1).replace(
            "reaping ... ok", "reaping ... ok\nok")
        with self.assertRaises(ValueError):
            check.check_log(moved, "roles")

    def test_require_the_specific_tests_and_complete_retirement(self):
        for guest, log in [("roles", ROLES), ("shell", SHELL)]:
            for bad in (log + log, log.replace("uid=1000", "uid=0"), log.replace("owner=0", "owner=1"),
                        log.replace("0 ignored", "1 ignored"), log.replace("final=empty", "final=busy"),
                        log.replace("fixture::", "fixture::other_"), log + "child panicked at fixture\n"):
                with self.assertRaises(ValueError):
                    check.check_log(bad, guest)
        for bad in (ROLES.replace("LinuxWmProbe", "LinuxNamespace"), ROLES.replace("WM retiring 1", "")):
            with self.assertRaises(ValueError):
                check.check_log(bad, "roles")
        for bad in (SHELL.replace("readers=1", "readers=0"), SHELL.replace("b" * 16, "a" * 16),
                    SHELL.replace("generation=2", "generation=1")):
            with self.assertRaises(ValueError):
                check.check_log(bad, "shell")


if __name__ == "__main__":
    unittest.main()
