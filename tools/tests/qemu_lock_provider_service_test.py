"""The stand-in's service pass against real peers (qemu_lock_provider_service_control.c):
each way a peer ends the connection is recorded as itself, and the verifier
recognizes exactly the closures as teardowns, never an invalid reply.

The real stand-in, built as the guest image builds it, takes its launch channel
only from SOPHIA_LAUNCH_AUTH_FD: a missing or malformed channel fails before it
connects, and a valid one carries the relay even with stdin closed."""
from pathlib import Path
import os
import socket
import struct
import subprocess
import sys
import tempfile
import unittest

from qemu_lock_provider_verifier_test import evidence, render

TOOLS = Path(__file__).resolve().parents[1]
ROOT = TOOLS.parent
SDK = ROOT / "vendor/c-desktop-sdk/source/src"
VERIFIER = TOOLS / "verify_qemu_session_lock_provider.py"
EXPECTED = {
    "orderly_eof": ("-3", "-3", None, "closed"),
    "closed_with_request_queued": ("-2", "-2", "32", "io"),
    "closed_with_request_unread": ("-2", "-2", "104", "io"),
    "malformed_reply": ("-1", "-1", None, None),
    "eof_mid_reply": ("-1", "-1", None, None),
}


class ServiceControlTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.directory = tempfile.TemporaryDirectory()
        binary = Path(cls.directory.name) / "control"
        sources = sorted(str(p) for p in (SDK / "lock_files").glob("*.c")) + \
            sorted(str(p) for p in (SDK / "nine_p").glob("*.c")) + \
            sorted(str(p) for p in (SDK / "image_channel").glob("*.c")) + \
            sorted(str(p) for p in (SDK / "image_producer").glob("*.c"))
        subprocess.run(["cc", "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", f"-I{SDK}", f"-I{TOOLS}",
                        str(TOOLS / "tests/qemu_lock_provider_service_control.c"), *sources,
                        "-o", str(binary)], check=True, timeout=300)
        result = subprocess.run([str(binary)], capture_output=True, text=True, check=True, timeout=60)
        cls.lines = {}
        for line in result.stdout.splitlines():
            fields = dict(word.split("=", 1) for word in line.split() if "=" in word)
            cls.lines[fields["mode"]] = (line, fields)

    @classmethod
    def tearDownClass(cls):
        cls.directory.cleanup()

    def verify(self, text):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "evidence.log"
            path.write_text(text)
            return subprocess.run([sys.executable, "-B", str(VERIFIER), str(path), "flood"],
                                  capture_output=True, text=True, check=False, timeout=60)

    def test_each_peer_ending_is_recorded_as_itself(self):
        self.assertEqual(set(self.lines), set(EXPECTED))
        for name, (rc, wire, errno, _) in EXPECTED.items():
            with self.subTest(control=name):
                _, fields = self.lines[name]
                self.assertEqual((fields["step"], fields["client"], fields["remote"], fields["refusal"]),
                                 ("service", "4", "0", "0"))
                self.assertEqual((fields["service_rc"], fields["wire"]), (rc, wire))
                if errno is not None:
                    self.assertEqual(fields["errno"], errno)

    def test_the_verifier_recognizes_only_the_closures(self):
        for name, (_, _, _, kind) in EXPECTED.items():
            with self.subTest(control=name):
                line, _ = self.lines[name]
                teardown = line.split(f"mode={name} ", 1)[1]
                result = self.verify(render(evidence("flood", teardown)))
                if kind is None:
                    self.assertEqual(result.returncode, 1, result.stdout)
                    self.assertIn("provider failed or reported malformed state", result.stderr)
                else:
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertIn(f"teardown_{kind}=1 ", result.stdout)


def nine_p_message(stream):
    """One 9P message read from stream: (type, tag, body)."""
    header = b""
    while len(header) < 4:
        chunk = stream.recv(4 - len(header))
        if not chunk:
            raise EOFError("9P peer closed")
        header += chunk
    size = struct.unpack("<I", header)[0]
    rest = b""
    while len(rest) < size - 4:
        chunk = stream.recv(size - 4 - len(rest))
        if not chunk:
            raise EOFError("9P peer closed")
        rest += chunk
    return rest[0], struct.unpack("<H", rest[1:3])[0], rest[3:]


class LaunchChannelTest(unittest.TestCase):
    """The stand-in's launch channel (SOPHIA_LAUNCH_AUTH_FD), on the real binary."""

    @classmethod
    def setUpClass(cls):
        cls.directory = tempfile.TemporaryDirectory()
        cls.binary = Path(cls.directory.name) / "sophia-qemu-lock-provider"
        sources = [str(p) for module in ("lock_files", "nine_p", "image_channel", "image_producer",
                                         "launch_auth")
                   for p in sorted((SDK / module).glob("*.c"))]
        # The guest image's command (tools/build_qemu_session_initramfs.sh).
        subprocess.run(["cc", "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", f"-I{SDK}",
                        str(TOOLS / "qemu_lock_provider_standin.c"), *sources, "-o", str(cls.binary)],
                       check=True, timeout=300)

    @classmethod
    def tearDownClass(cls):
        cls.directory.cleanup()

    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        root = Path(self.scratch.name)
        (root / "mode").write_text("baseline\n")
        self.listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.addCleanup(self.listener.close)
        self.listener.bind(str(root / "lock.sock"))
        self.listener.listen(4)
        self.environment = {"SOPHIA_LOCK_9P_SOCKET": str(root / "lock.sock"),
                            "SOPHIA_LOCK_CONFIG": str(root / "mode")}

    def start(self, channel=None, pass_fds=(), close_stdin=False):
        environment = dict(self.environment)
        if channel is not None:
            environment["SOPHIA_LAUNCH_AUTH_FD"] = channel
        process = subprocess.Popen([str(self.binary)], env=environment, pass_fds=pass_fds,
                                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                   stderr=subprocess.PIPE, text=True,
                                   preexec_fn=(lambda: os.close(0)) if close_stdin else None)
        self.addCleanup(self.end, process)
        return process

    @staticmethod
    def end(process):
        if process.poll() is None:
            process.kill()
        process.wait(timeout=30)
        process.stderr.close()

    def assert_refused_before_connect(self, channel, pass_fds=()):
        process = self.start(channel, pass_fds)
        _, stderr = process.communicate(timeout=30)
        self.assertEqual(process.returncode, 1, stderr)
        self.assertIn("sophia_qemu_lock_provider schema=1 mode=baseline state=failed step=auth channel ",
                      stderr)
        self.listener.setblocking(False)
        with self.assertRaises(BlockingIOError, msg="it connected before validating its channel"):
            self.listener.accept()

    def test_a_missing_channel_is_refused_before_connecting(self):
        self.assert_refused_before_connect(None)

    def test_a_malformed_channel_is_refused_before_connecting(self):
        for value in ("", "abc", "3x", "-1", "0", "2", "99999999999", "63"):
            with self.subTest(channel=value):
                self.assert_refused_before_connect(value)
        # A leading space or sign on an open, passed socket: only the fixture's
        # digits-only rule refuses these (Rust's parse::<i32>() would take "+N").
        held, spare = socket.socketpair()
        self.addCleanup(held.close)
        self.addCleanup(spare.close)
        for value in (f" {held.fileno()}", f"+{held.fileno()}"):
            with self.subTest(channel=value):
                self.assert_refused_before_connect(value, pass_fds=(held.fileno(),))

    def test_a_descriptor_that_is_not_a_socket_is_refused_before_connecting(self):
        read_end, write_end = os.pipe()
        self.addCleanup(os.close, read_end)
        self.addCleanup(os.close, write_end)
        self.assert_refused_before_connect(str(read_end), pass_fds=(read_end,))

    def test_a_valid_channel_carries_the_relay_with_stdin_closed(self):
        ours, theirs = socket.socketpair()
        self.addCleanup(ours.close)
        self.addCleanup(theirs.close)
        process = self.start(str(theirs.fileno()), pass_fds=(theirs.fileno(),), close_stdin=True)
        theirs.close()
        self.listener.settimeout(30)
        role, _ = self.listener.accept()
        self.addCleanup(role.close)
        role.settimeout(30)
        kind, tag, body = nine_p_message(role)
        self.assertEqual(kind, 100, "the role wire opens with Tversion")
        msize = struct.unpack("<I", body[:4])[0]
        role.sendall(struct.pack("<IBHIH", 21, 101, tag, msize, 8) + b"9P2000.L")
        ours.settimeout(30)
        kind, _, body = nine_p_message(ours)
        self.assertEqual(kind, 100, "the relay opens with Tversion on the passed channel")
        self.assertEqual(body[6:], b"9P2000.L")
        self.assertIsNone(process.poll(), process.stderr.read() if process.poll() is not None else "")


if __name__ == "__main__":
    unittest.main()
