"""Exercise strict profiles from the local PureDarwin fork in an isolated guest."""
from pathlib import Path
import subprocess


class ProfileCheck:
    def __init__(self, mode, tree, kernel=None):
        self.sysctl = mode == "sysctl-check"
        self.src = Path(tree).resolve(strict=True) / "src"
        self.kernel = Path(kernel).resolve(strict=True) if kernel else None
        self.tests = ["pidinfo"]
        if self.sysctl:
            self.tests.append("sysctl")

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
        if self.sysctl:
            subprocess.run([*compiler, *warnings, tests / "ioctl_command.c", "-o", "ioctl-command"], check=True)
            files.append("ioctl-command")
        return [(name, name) for name in files]

    def command(self):
        commands = [f"/{test}-policy" for test in self.tests]
        if self.sysctl:
            commands.append("/ioctl-command")
        if self.kernel:
            commands.extend(f"/{test}-guest /test-sandbox" for test in self.tests)
        else:
            # A v6 child must run before the pinned kernel refuses the newer profile.
            guest = "/" + self.tests[-1] + "-guest"
            operation = "sysctl-read" if self.sysctl else "process-info-pidinfo"
            base = "/test-sandbox -p '(version 1)(allow default)"
            commands.append(f"{base}' {guest} child yyy")
            commands.append(f"{{ {base}(deny {operation})' {guest} child nnn; test $? = 71; }}")
        return " && ".join(commands).encode("ascii")

    def check(self, log):
        lines = log.splitlines()
        expected = [test.upper() + " policy checks passed" for test in self.tests]
        if self.sysctl:
            expected.append("Hexadecimal ioctl command checks passed")
        if self.kernel:
            expected.extend(test.upper() + " guest checks passed" for test in self.tests)
        for marker in expected:
            if marker.encode("ascii") not in lines:
                raise RuntimeError(f"missing {marker!r}: {log[-1200:]!r}")
        if self.kernel:
            print("PASS  The guest enforced " + " and ".join(self.tests) + " rules")
        else:
            if b"the kernel refused the compiled profile" not in log:
                raise RuntimeError(f"missing kernel refusal: {log[-1200:]!r}")
            print(f"PASS  The pinned kernel accepted version 6 and refused version {8 if self.sysctl else 7}")
