"""Optional test of the local PureDarwin fork's strict PIDINFO profiles."""
from pathlib import Path
import subprocess


class PidInfo:
    def __init__(self, tree, kernel=None):
        self.src = Path(tree).resolve(strict=True) / "src"
        self.kernel = Path(kernel).resolve(strict=True) if kernel else None

    def files(self):
        lib = self.src / "Libraries/libsandbox"
        tests = self.src / "Tests/sandbox"
        cc = ["clang", "-arch", "arm64", "-mmacosx-version-min=15.0", "-O2"]
        compiler = [*cc, "-I", lib, lib / "sbpl.c"]
        subprocess.run([*compiler, "-I", self.src / "Kernel/Extensions/Core/Sandbox",
                        tests / "pidinfo_policy.c", "-o", "test-policy"], check=True)
        subprocess.run([*compiler, self.src / "Userspace/CLI/System/sandbox-exec/sandbox-exec.c",
                        "-o", "test-sandbox"], check=True)
        subprocess.run([*cc, "-Wall", "-Wextra", "-Werror", tests / "pidinfo_guest.c",
                        "-o", "pidinfo-guest"], check=True)
        return [(name, name) for name in ("test-policy", "test-sandbox", "pidinfo-guest")]

    def command(self):
        if self.kernel:
            return b"/test-policy && /pidinfo-guest /test-sandbox"
        # Check a v6 launch first, then require sandbox-exec's setup failure on v7.
        return (b"/test-policy && /test-sandbox -p '(version 1)(allow default)' /pidinfo-guest child yyy"
                b" && { /test-sandbox -p '(version 1)(allow default)(deny process-info-pidinfo)'"
                b" /pidinfo-guest child nnn; test $? = 71; }")

    def check(self, log):
        if b"PIDINFO policy checks passed" not in log.splitlines():
            raise RuntimeError(f"PIDINFO policy check failed: {log[-1200:]!r}")
        if self.kernel:
            if b"PIDINFO guest checks passed" not in log.splitlines():
                raise RuntimeError(f"PIDINFO guest check failed: {log[-1200:]!r}")
            print("PASS  The guest enforced PIDINFO rules for self, inherited and outside processes")
        else:
            if b"the kernel refused the compiled profile" not in log:
                raise RuntimeError(f"missing kernel refusal: {log[-1200:]!r}")
            print("PASS  The pinned kernel accepted version 6 and refused version 7")
