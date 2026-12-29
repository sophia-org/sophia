"""Exercise strict profiles from the local PureDarwin fork in an isolated guest."""
from pathlib import Path
import subprocess


# Each profile version adds its own compiler and guest tests to the earlier ones.
PROFILES = {
    "pidinfo-check": (7, ("pidinfo",), "process-info-pidinfo", "yyy"),
    "sysctl-check": (8, ("pidinfo", "sysctl"), "sysctl-read", "yyy"),
    "mach-check": (9, ("pidinfo", "sysctl", "mach"),
                   'mach-lookup (global-name-prefix "org.pd.test.")', "yyyyyyyyyyy"),
    "ports-check": (10, ("pidinfo", "sysctl", "mach", "ports"),
                    "mach-priv-task-port mach-task-name mach-task-inspect mach-task-read", "yyyy"),
}


class ProfileCheck:
    def __init__(self, mode, tree, kernel=None):
        self.version, self.tests, self.operation, self.control = PROFILES[mode]
        self.src = Path(tree).resolve(strict=True) / "src"
        self.kernel = Path(kernel).resolve(strict=True) if kernel else None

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
            subprocess.run([*cc, *warnings, tests / (test + "_guest.c"), "-o", guest], check=True)
            files.extend([policy, guest])
        if "sysctl" in self.tests:
            subprocess.run([*compiler, *warnings, tests / "ioctl_command.c", "-o", "ioctl-command"], check=True)
            files.append("ioctl-command")
        return [(name, name) for name in files]

    def command(self):
        commands = [f"/{test}-policy" for test in self.tests]
        if "sysctl" in self.tests:
            commands.append("/ioctl-command")
        if self.kernel:
            commands.extend(f"/{test}-guest /test-sandbox" for test in self.tests)
        else:
            # A v6 child must run before the pinned kernel refuses the newer profile.
            guest = "/" + self.tests[-1] + "-guest"
            base = "/test-sandbox -p '(version 1)(allow default)"
            commands.append(f"{base}' {guest} child {self.control}")
            commands.append(f"{{ {base}(deny {self.operation})' {guest} child {self.control}; test $? = 71; }}")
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
            print("PASS  Guest sandbox checks passed for " + ", ".join(self.tests))
        else:
            if b"the kernel refused the compiled profile" not in log:
                raise RuntimeError(f"missing kernel refusal: {log[-1200:]!r}")
            print(f"PASS  The pinned kernel accepted version 6 and refused version {self.version}")
