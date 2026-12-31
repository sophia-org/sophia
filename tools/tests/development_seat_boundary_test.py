"""CPU controls for the development-seat confinement boundary. No PAM or GPU.

The test entry executes the same scope/filter functions as sandbox-exec, under
the current unprivileged UID. It cannot qualify the root credential transition.
That transition needs a separate privileged fixture before launcher activation.
"""
import os
import json
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import unittest
from development_seat_namespace import namespace


ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "tools/development_seat"
PROBE = r"""
import ctypes, errno, os, socket, sys, threading
libc = ctypes.CDLL(None, use_errno=True)

def refused(call):
    try:
        value = call()
    except OSError as e:
        assert e.errno == errno.EPERM, e
    else:
        if isinstance(value, socket.socket): value.close()
        raise AssertionError('prohibited operation succeeded')

for family in (socket.AF_INET, socket.AF_INET6, socket.AF_PACKET):
    refused(lambda: socket.socket(family, socket.SOCK_DGRAM))
refused(lambda: socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, 0))
refused(lambda: socket.socketpair(socket.AF_INET, socket.SOCK_STREAM))
uevent = socket.socket(socket.AF_NETLINK, socket.SOCK_DGRAM, 15)
uevent.close()
a, b = socket.socketpair()
a.sendall(b'private'); assert b.recv(7) == b'private'
a.close(); b.close()

# Parent-created abstract endpoint is outside the scope; an endpoint created
# by this domain is reachable. No connection to the desktop or system bus.
outside = socket.socket(socket.AF_UNIX)
refused(lambda: outside.connect('\0' + sys.argv[1]))
outside.close()
inside = socket.socket(socket.AF_UNIX)
inside.bind('\0sophia-boundary-inside-' + str(os.getpid()))
inside.listen(1)
client = socket.socket(socket.AF_UNIX)
client.connect(inside.getsockname())
server, _ = inside.accept()
client.sendall(b'ok'); assert server.recv(2) == b'ok'
client.close(); server.close(); inside.close()

# Signal 0 checks authority without delivering a signal to the parent.
refused(lambda: os.kill(int(sys.argv[2]), 0))
os.kill(os.getpid(), 0)
thread = threading.Thread(target=lambda: None)
thread.start(); thread.join()
print('boundary sockets, signals and thread creation pass')
"""


class DevelopmentBoundary(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temporary = tempfile.TemporaryDirectory(prefix="development-seat-boundary-")
        cls.addClassCleanup(cls.temporary.cleanup)
        cls.directory = Path(cls.temporary.name)
        entry = ROOT / "tools/tests/development_seat_entry.c"
        cls.entry = cls.directory / "scope-exec"
        cls.drop = cls.directory / "sandbox-exec"
        for output, main in [(cls.entry, entry), (cls.drop, SOURCE / "sandbox_exec.c")]:
            subprocess.run(["cc", "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror",
                            "-I", str(SOURCE), str(main), str(SOURCE / "restrict.c"),
                            str(SOURCE / "drop.c"), str(SOURCE / "seat_root.c"), "-o", str(output)], check=True,
                           capture_output=True, timeout=30)

    def run_boundary(self, code, *args):
        return subprocess.run([str(self.entry), sys.executable, "-I", "-B", "-c", code, *args],
                              stdin=subprocess.DEVNULL, capture_output=True, text=True,
                              timeout=20, env={"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"})

    def test_real_kernel_scopes_refuse_external_ipc_and_keep_internal_ipc(self):
        with socket.socket(socket.AF_UNIX) as listener:
            name = "sophia-boundary-outside-" + str(os.getpid())
            listener.bind("\0" + name)
            listener.listen(1)
            result = self.run_boundary(PROBE, name, str(os.getpid()))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("sockets, signals and thread creation pass", result.stdout)

    def test_native_filter_blocks_syscall_bypasses(self):
        # Linux x86_64 numbers. Other architectures must supply their own
        # syscall-number control; the production filter uses SYS_* constants.
        if os.uname().machine != "x86_64":
            self.skipTest("x86_64 syscall-number control")
        code = r'''
import ctypes, errno
libc=ctypes.CDLL(None, use_errno=True)
for nr in (425, 426, 427, 308, 0x40000027):
    ctypes.set_errno(0)
    assert libc.syscall(nr, -1, 0, 0, 0, 0, 0) == -1, nr
    assert ctypes.get_errno() == errno.EPERM, (nr, ctypes.get_errno())
ctypes.set_errno(0)
assert libc.syscall(435, 0, 0) == -1
assert ctypes.get_errno() == errno.ENOSYS
'''
        result = self.run_boundary(code)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_root_helper_refuses_unprivileged_exec_and_invalid_identity(self):
        for args in ([str(os.getuid()), str(os.getgid()), "--", "/usr/bin/true"],
                     ["0", "1000", "--", "/usr/bin/true"],
                     ["-1", "1000", "--", "/usr/bin/true"],
                     ["1000", "1000", "--", "relative"]):
            with self.subTest(args=args):
                result = subprocess.run([str(self.drop), *args], stdin=subprocess.DEVNULL,
                                        capture_output=True, timeout=5)
                self.assertEqual(result.returncode, 2)

    def test_exec_environment_matches_the_auditor_contract(self):
        sys.path.insert(0, str(SOURCE))
        from sandbox import environment
        expected = environment({"uid": os.getuid(), "user": "sophia-dev", "seat": "seat-dev"},
                               {"session": "fixture"})
        argv = [*namespace(cwd=expected["HOME"]), "--dir", expected["HOME"]]
        argv += ["--", sys.executable, "-I", "-B", "-c",
                 "import json,os; print(json.dumps(dict(os.environ)))"]
        result = subprocess.run(argv, env=expected, stdin=subprocess.DEVNULL, capture_output=True,
                                text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout), expected, "Session environment must match the auditor")


if __name__ == "__main__":
    unittest.main()
