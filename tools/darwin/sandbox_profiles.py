"""Exercise strict profiles from the local PureDarwin fork in an isolated guest."""
import hashlib
import os
from pathlib import Path
import subprocess


PROGRAM = 'file-read* process-exec* file-map-executable (extension "procage.exec.program")'
NATIVE_PROGRAM = 'file-read* process-exec* file-map-executable (program-file)'


def reference_profile(profile, *, program_file, decimal_ioctl):
    """Change only the two complete rules whose spelling differs in the guest."""
    rules = profile.splitlines(keepends=True)

    def replace_rule(old, new):
        line = (old + "\n").encode("ascii")
        if rules.count(line) != 1:
            raise ValueError(f"expected exactly one reference rule {old}")
        rules[rules.index(line)] = (new + "\n").encode("ascii")

    if program_file:
        replace_rule(f"(allow {PROGRAM})", f"(allow {NATIVE_PROGRAM})")
    if decimal_ioctl:
        replace_rule("(deny file-ioctl (ioctl-command #x80017472))",
                     f"(deny file-ioctl (ioctl-command {0x80017472}))")
    return b"".join(rules)


def native_program(lib):
    # Historical version 14 trees used an extension class instead.
    header = (lib / "sandbox_profile.h").read_text()
    return "#define SB_FILTER_PROGRAM " in header and "#define SB_PROGRAM_CLASS " not in header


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


HERE = Path(__file__).resolve().parent
PROBE = HERE.parent / "probes/procage"


def channel_profile(*, program_file, decimal_ioctl):
    """Build the released Procage policy independently of the fork under test."""
    cargo = subprocess.check_output(["rustup", "which", "cargo"], cwd=PROBE, text=True).strip()
    env = dict(os.environ, PATH=f"{Path(cargo).parent}:{os.environ['PATH']}", CARGO_SLOTS="1")
    with open("probe.sb", "xb") as profile:
        subprocess.run(["cargo-slot", "sophia-procage", "cargo", "run", "--locked", "--offline",
                        "--example", "profile"], cwd=PROBE, env=env, stdout=profile, check=True)
    path = Path("probe.sb")
    if program_file or decimal_ioctl:
        path.write_bytes(reference_profile(path.read_bytes(), program_file=program_file,
                                           decimal_ioctl=decimal_ioctl))
    digest = hashlib.sha256(Path("probe.sb").read_bytes()).hexdigest()
    print(f"Procage channel profile SHA256 {digest}", flush=True)
    return env


class RustCheck:
    def __init__(self, tree, fork, kernel=None):
        self.lib = Path(tree).resolve(strict=True) / "src/Libraries/libsandbox"
        self.fork = Path(fork).resolve(strict=True)
        self.kernel = Path(kernel).resolve(strict=True) if kernel else None

    def extra_drives(self):
        return []

    def files(self):
        native = native_program(self.lib)
        env = channel_profile(program_file=native, decimal_ioctl=native)
        cc = ["clang", "-arch", "arm64", "-mmacosx-version-min=15.0", "-O2", "-I", self.lib]
        subprocess.run([*cc, "-c", self.lib / "sbpl.c", "-o", "sbpl.o"], check=True)
        fixture = HERE.parents[1] / "crates/sophia-runtime/tests/support/launch_channel_probe.c"
        subprocess.run([*cc, "-std=c11", "-Wall", "-Wextra", "-Werror",
                        "-DSOPHIA_PROBE_NO_PROCFS", "-DSOPHIA_PROBE_SINGLE_PROCESS",
                        fixture, HERE / "single_program.c", "-o", "channel-probe"], check=True)
        subprocess.run(["cargo-slot", "sophia-procage", "bash", HERE / "build-rust-channels",
                        self.fork, HERE / "rust_channels.rs"], env=env, check=True)
        return [(name, name) for name in ("probe.sb", "channel-probe", "rust-launch")]

    def command(self):
        return b"/rust-launch development" if self.kernel else b"/rust-launch pinned"

    def check(self, log):
        lines = log.splitlines()
        if not self.kernel:
            if b"RUST program grant refused" not in lines:
                raise RuntimeError("missing refusal on the pinned kernel")
            print("PASS  Rust launcher refused the unsupported grant on the pinned kernel")
            return
        if b"RUST private streams passed twice" not in lines:
            raise RuntimeError("missing private stream results")
        checks = [line for line in lines if line.startswith(b"Sandbox: rust-launch(")
                  and line.endswith(b" deny file-read-data /private/var/empty")]
        if len(set(checks)) != 2:
            raise RuntimeError("expected two distinct enforced child profiles")
        print("PASS  Two Rust launches verified the grant, process restrictions and both streams")


class ProfileCheck:
    def __init__(self, mode, tree, kernel=None):
        self.version, self.tests, self.operation, self.control = PROFILES[mode]
        self.src = Path(tree).resolve(strict=True) / "src"
        self.native = native_program(self.src / "Libraries/libsandbox")
        self.program = NATIVE_PROGRAM if self.native else PROGRAM
        if "program" in self.tests:
            self.operation = self.program
        # The hexadecimal parser is a standalone patch in the review series.
        self.hex_ioctl = "sysctl" in self.tests and (self.src / "Tests/sandbox/ioctl_command.c").is_file()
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
        if self.hex_ioctl:
            subprocess.run([*compiler, *warnings, tests / "ioctl_command.c", "-o", "ioctl-command"], check=True)
            files.append("ioctl-command")
        if self.kernel and "signal" in self.tests:
            channel_profile(program_file=self.native, decimal_ioctl=not self.hex_ioctl)
            subprocess.run([*compiler, *warnings, PROBE / "compare_sbpl.c", "-o", "compare"], check=True)
            files.extend(["compare", "probe.sb"])
        return [(name, name) for name in files]

    def command(self):
        commands = [f"/{test}-policy" for test in self.tests]
        if self.hex_ioctl:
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
                denied = f'{base}(allow {self.program})(deny process-exec* (literal "/program-guest"))'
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
                commands.append(f"{{ /test-sandbox -G -p '(version 1)(allow default)(allow {self.program})' "
                                f"{guest} child {self.control}; test $? = 71; }}")
        return " && ".join(commands).encode("ascii")

    def check(self, log):
        lines = log.splitlines()
        expected = [test.upper() + " policy checks passed" for test in self.tests]
        if self.hex_ioctl:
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
