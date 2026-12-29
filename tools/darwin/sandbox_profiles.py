"""Exercise strict profiles from the local PureDarwin fork in an isolated guest."""
import hashlib
import os
from pathlib import Path
import subprocess


PROGRAM = 'file-read* process-exec* file-map-executable (extension "procage.exec.program")'

# Each profile version adds its own compiler and guest tests to the earlier ones.
PROFILES = {
    "pidinfo-check": (7, ("pidinfo",), "process-info-pidinfo", "yyy"),
    "sysctl-check": (8, ("pidinfo", "sysctl"), "sysctl-read", "yyy"),
    "mach-check": (9, ("pidinfo", "sysctl", "mach"),
                   'mach-lookup (global-name-prefix "org.pd.test.")', "yyyyyyyyyyy"),
    "ports-check": (10, ("pidinfo", "sysctl", "mach", "ports"),
                    "mach-priv-task-port mach-task-name mach-task-inspect mach-task-read", "yyyy"),
    "modes-check": (11, ("pidinfo", "sysctl", "mach", "ports", "modes"),
                    "process-exec* (file-mode #o2000)", "y"),
    "info-check": (12, ("pidinfo", "sysctl", "mach", "ports", "modes", "info"),
                   "process-info* (require-not (target same-sandbox))", "control"),
    "signal-check": (13, ("pidinfo", "sysctl", "mach", "ports", "modes", "info", "signal"),
                     "signal (target others)", "yyy"),
    "program-check": (14, ("pidinfo", "sysctl", "mach", "ports", "modes", "info", "signal", "program"),
                      PROGRAM, "control"),
}


class ProfileCheck:
    def __init__(self, mode, tree, kernel=None):
        self.version, self.tests, self.operation, self.control = PROFILES[mode]
        self.src = Path(tree).resolve(strict=True) / "src"
        self.kernel = Path(kernel).resolve(strict=True) if kernel else None

    def extra_drives(self):
        if not self.kernel or "modes" not in self.tests:
            return []
        # A second, disposable ext4 disk lets the guest exercise nosuid separately.
        prefix = subprocess.check_output(["brew", "--prefix", "e2fsprogs"], text=True).strip()
        subprocess.run([Path(prefix) / "sbin/mke2fs", "-q", "-t", "ext4", "-b", "4096",
                        "-F", "modes.ext4", "32M"], check=True)
        return ["-drive", "file=modes.ext4,format=raw,if=none,snapshot=on,id=modes",
                "-device", "virtio-blk-pci,drive=modes"]

    def files(self):
        lib = self.src / "Libraries/libsandbox"
        tests = self.src / "Tests/sandbox"
        cc = ["clang", "-arch", "arm64", "-mmacosx-version-min=15.0", "-O2"]
        subprocess.run([*cc, "-I", lib, "-c", lib / "sbpl.c", "-o", "sbpl.o"], check=True)
        compiler = [*cc, "-I", lib, "-I", self.src / "Kernel/Extensions/Core/Sandbox", "sbpl.o"]
        subprocess.run([*compiler, self.src / "Userspace/CLI/System/sandbox-exec/sandbox-exec.c",
                        "-o", "test-sandbox"], check=True)
        files = ["test-sandbox"]
        warnings = ["-Wall", "-Wextra", "-Werror"]
        for test in self.tests:
            policy, guest = test + "-policy", test + "-guest"
            subprocess.run([*compiler, *warnings, tests / (test + "_policy.c"), "-o", policy], check=True)
            subprocess.run([*cc, "-I", lib, *warnings, tests / (test + "_guest.c"), "-o", guest], check=True)
            files.extend([policy, guest])
        if "sysctl" in self.tests:
            subprocess.run([*compiler, *warnings, tests / "ioctl_command.c", "-o", "ioctl-command"], check=True)
            files.append("ioctl-command")
        if self.kernel and "signal" in self.tests:
            probe = Path(__file__).resolve().parents[1] / "probes/procage"
            cargo = subprocess.check_output(["rustup", "which", "cargo"], cwd=probe, text=True).strip()
            env = dict(os.environ, PATH=f"{Path(cargo).parent}:{os.environ['PATH']}", CARGO_SLOTS="1")
            with open("probe.sb", "xb") as profile:
                subprocess.run(["cargo-slot", "sophia-procage", "cargo", "run", "--locked", "--offline",
                                "--example", "profile"], cwd=probe, env=env, stdout=profile, check=True)
            digest = hashlib.sha256(Path("probe.sb").read_bytes()).hexdigest()
            print(f"Procage channel profile SHA256 {digest}", flush=True)
            subprocess.run([*compiler, *warnings, probe / "compare_sbpl.c", "-o", "compare"], check=True)
            files.extend(["compare", "probe.sb"])
        return [(name, name) for name in files]

    def command(self):
        commands = [f"/{test}-policy" for test in self.tests]
        if "sysctl" in self.tests:
            commands.append("/ioctl-command")
        if self.kernel:
            commands.extend(f"/{test}-guest /test-sandbox" for test in self.tests if test != "program")
            if "signal" in self.tests:
                # The ordinary compiler may refuse the profile. Require strict success
                # and a kernel denial for an executable without a grant.
                commands.extend([
                    "{ /compare /probe.sb; test $? -le 1; }",
                    "{ /test-sandbox -f /probe.sb -- /signal-guest child yyy; test $? = 126; }",
                ])
            if "program" in self.tests:
                base = "(version 1)(allow default)"
                denied = f'{base}(allow {PROGRAM})(deny process-exec* (literal "/program-guest"))'
                commands.extend([
                    f"{{ /test-sandbox -G -p '{base}' /program-guest child control; test $? = 71; }}",
                    f"{{ /test-sandbox -G -p '{denied}' /program-guest child control; test $? = 126; }}",
                    "/program-guest /test-sandbox",
                ])
            if "modes" in self.tests:
                # Device order varies. Only the boot disk has a second partition.
                commands.extend([
                    "if test -e /dev/disk0s2; then d=disk1; elif test -e /dev/disk1s2; "
                    "then d=disk0; else false; fi",
                    "mount -t ext4 -o nosuid /dev/$d /private/tmp",
                    "/modes-guest /test-sandbox",
                ])
        else:
            # A v6 child must run before the pinned kernel refuses the newer profile.
            guest = "/" + self.tests[-1] + "-guest"
            base = "/test-sandbox -p '(version 1)(allow default)"
            commands.append(f"{base}' {guest} child {self.control}")
            action = "allow" if "program" in self.tests else "deny"
            commands.append(f"{{ {base}({action} {self.operation})' {guest} child {self.control}; test $? = 71; }}")
            if "program" in self.tests:
                commands.append(f"{{ /test-sandbox -G -p '(version 1)(allow default)(allow {PROGRAM})' "
                                f"{guest} child {self.control}; test $? = 71; }}")
        return " && ".join(commands).encode("ascii")

    def check(self, log):
        lines = log.splitlines()
        expected = [test.upper() + " policy checks passed" for test in self.tests]
        if "sysctl" in self.tests:
            expected.append("Hexadecimal ioctl command checks passed")
        if self.kernel:
            expected.extend(test.upper() + " guest checks passed" for test in self.tests)
        for marker in expected:
            if marker.encode("ascii") not in lines:
                raise RuntimeError(f"missing {marker!r}: {log[-1200:]!r}")
        if self.kernel:
            if "signal" in self.tests:
                if not any(line.startswith(b"policy strict: compiled ") for line in lines):
                    raise RuntimeError("strict compiler refused the Procage profile")
                if not any(line.startswith(b"Sandbox: test-sandbox(") and
                           line.endswith(b" deny process-exec /signal-guest") for line in lines):
                    raise RuntimeError("missing denial of ungranted executable")
                print("PASS  Strict Procage profile installed and denied ungranted execution")
            if "program" in self.tests:
                if not any(line.startswith(b"Sandbox: test-sandbox(") and
                           line.endswith(b" deny process-exec /program-guest") for line in lines):
                    raise RuntimeError("missing explicit denial of the granted program")
                print("PASS  Program grants stayed separate and retired across inherited processes")
            if "modes" in self.tests:
                for marker in (b"MODES guest nosuid=0", b"MODES guest nosuid=1"):
                    if lines.count(marker) != 1:
                        raise RuntimeError(f"expected one mount check for {marker!r}")
                if lines.count(b"MODES guest checks passed") != 2:
                    raise RuntimeError("incomplete exec mode checks")
                print("PASS  Exec mode checks passed on the root and nosuid filesystems")
            print("PASS  Guest sandbox checks passed for " + ", ".join(self.tests))
        else:
            if b"the kernel refused the compiled profile" not in log:
                raise RuntimeError(f"missing kernel refusal: {log[-1200:]!r}")
            if "program" in self.tests and b"the kernel did not acknowledge the program grant" not in log:
                raise RuntimeError("missing refusal of the unsupported program grant call")
            print(f"PASS  The pinned kernel accepted version 6 and refused version {self.version}")
