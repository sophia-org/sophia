"""Real guard and mount setup under a synthetic UID 0, with two null devices."""
from pathlib import Path
import subprocess
import tempfile
import unittest
from development_seat_namespace import namespace


SOURCE = Path(__file__).resolve().parents[1] / "development_seat"
PROBE = r"""
#include "restrict.h"
#include <stdio.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <unistd.h>

int main(void) {
    if (development_root("/var/lib/sophia-development/runs/test",
                         "/opt/sophia-development/test", "/dev/dri/card1",
                         "/dev/dri/renderD129", "no-store", 1200)) {
        perror("seat root");
        return 2;
    }
    struct stat st;
    struct statvfs mount;
    const char *const paths[] = {"/usr", "/sys", "/etc/passwd", "/etc/group",
        "/run/inside.json", "/run/udev", "/run/systemd", "/run/dbus/system_bus_socket",
        "/opt/sophia-development/test", NULL};
    for (int i = 0; paths[i]; i++) {
        if (statvfs(paths[i], &mount) || !(mount.f_flag & ST_RDONLY)) return 3;
    }
    if (getpid() != 1 || access("/guard", F_OK) == 0 || access("/dev/input", F_OK) == 0 ||
        access("/nix/store", F_OK) == 0 || access("/var", F_OK) == 0 ||
        stat("/dev/dri/card1", &st) || !S_ISCHR(st.st_mode) ||
        stat("/dev/dri/renderD129", &st) || !S_ISCHR(st.st_mode) ||
        stat("/proc/self/ns/pid", &st) || mkdir("home-check", 0700) ||
        mkdir("/run/user/1200/check", 0700) || mkdir("/results/check", 0700)) return 4;
    return 0;
}
"""


class SeatRoot(unittest.TestCase):
    def test_guard_builds_only_the_selected_root_before_the_drop(self):
        with tempfile.TemporaryDirectory() as temporary:
            scratch = Path(temporary)
            (scratch / "probe.c").write_text(PROBE)
            for name, sources in (("probe", [scratch / "probe.c", SOURCE / "seat_root.c"]),
                                  ("guard", [SOURCE / "namespace_guard.c"])):
                subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror",
                                "-I", SOURCE, *sources, "-o", scratch / name], check=True)
            run = "/var/lib/sophia-development/runs/test"
            # Nothing under /run, /sys, /etc or /var comes from the host.
            args = [*namespace(mounts=True),
                    "--rw", "/dev/null", "/dev/dri/card1", "--rw", "/dev/null", "/dev/dri/renderD129",
                    "--ro", scratch / "guard", "/guard", "--ro", scratch / "probe", "/probe"]
            for directory in ("/tmp", "/sys", "/run/udev", "/run/systemd", "/opt/sophia-development/test",
                              run + "/home", run + "/runtime", run + "/artifacts"):
                args += ["--dir", directory]
            for file in ("/etc/ld.so.cache", "/run/dbus/system_bus_socket",
                         run + "/passwd", run + "/group", run + "/inside.json"):
                args += ["--ro", scratch / "probe.c", file]
            args += ["--", "/guard", "--", "/probe"]
            result = subprocess.run(args, stdin=subprocess.DEVNULL, capture_output=True,
                                    env={}, text=True, timeout=15)
            self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
