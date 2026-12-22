"""Client records, locks and revocation, with a stand-in for the launcher."""
import base64
import contextlib
import fcntl
import io
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import operator_enrollment as enrollment


def key(seed):
    blob = struct.pack(">I", 11) + b"ssh-ed25519" + struct.pack(">I", 32) + bytes([seed]) * 32
    return "ssh-ed25519 " + base64.b64encode(blob).decode()


def launcher(trial, custody, verb, *facts):
    """What the verbs leave behind, without their namespace."""
    status = 0
    if verb == "enroll":
        authority, expires = map(int, facts)
        old = os.umask(0o077)
        for n, role in enumerate(enrollment.ROLES):
            (custody / "keys" / role).mkdir(parents=True)
            (custody / "keys" / role / "identity").write_text("secret")
        store = custody / f"receipts/disposable-1-{authority}"
        store.mkdir(parents=True)
        (store / "receipt").write_bytes(b"r" * 32)
        (custody / "client.json").write_text(json.dumps({
            "version": 1, "authority": authority, "expires_unix": expires,
            "keys": [key(authority * 10 + n) for n in range(3)]}))
        os.umask(old)
    elif not next(custody.glob("receipts/*/receipt")).stat().st_size:
        status = 1
    return subprocess.CompletedProcess([], status, b"", b"")


class Enrollment(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name) / "clients"
        stand_in = patch.object(enrollment, "_run", launcher)
        stand_in.start()
        self.addCleanup(stand_in.stop)

    def enroll(self, name):
        return enrollment.enroll(self.root, name, "trial", 30)

    def test_clients_never_share_numbers_even_after_revocation(self):
        codex, claude = self.enroll("codex"), self.enroll("claude")
        self.assertEqual([r["principal"] for r in codex.roles.values()], [101, 102, 103])
        self.assertEqual([r["namespace"] for r in claude.roles.values()], [5, 4, 6])
        with self.assertRaises(ValueError):
            self.enroll("codex")
        self.assertEqual(enrollment.revoke(self.root, "codex", "trial"), [])
        self.assertEqual(len(list((self.root / ".revoked").glob("codex-*"))), 1)
        self.assertFalse(list((self.root / ".revoked").rglob("identity")))
        with self.assertRaises(ValueError), enrollment.client(self.root, "codex"):
            pass
        with enrollment.client(self.root, "claude") as c:
            self.assertEqual(c.roles, claude.roles)
        self.assertEqual(self.enroll("codex").authority, 3)

    def test_failed_enrollment_leaves_nothing_and_spends_its_number(self):
        failed = subprocess.CompletedProcess([], 1, b"", b"refused")
        with patch.object(enrollment, "_run", return_value=failed), self.assertRaisesRegex(ValueError, "refused"):
            self.enroll("codex")
        self.assertEqual([p.name for p in self.root.iterdir()], [".counter"])
        self.assertEqual(self.enroll("codex").authority, 2)

    def test_a_client_in_use_cannot_be_launched_or_revoked(self):
        self.enroll("codex")
        self.enroll("claude")
        with enrollment.client(self.root, "codex") as c:
            with self.assertRaisesRegex(ValueError, "in use"), enrollment.client(self.root, "codex"):
                pass
            with self.assertRaisesRegex(ValueError, "in use"):
                enrollment.revoke(self.root, "codex", "trial")
            with enrollment.client(self.root, "claude"):
                pass
            receipt = c.receipt
        # The launcher can outlive the program that held the client.
        with enrollment._locked(receipt, ""), self.assertRaisesRegex(ValueError, "in use"):
            enrollment.revoke(self.root, "codex", "trial")
        self.assertTrue((self.root / "codex/keys/driver/identity").is_file())

    def test_a_disabled_store_can_still_be_revoked(self):
        self.enroll("codex").receipt.write_bytes(b"")
        self.assertEqual(enrollment.revoke(self.root, "codex", "trial"), ["its store could not record this"])
        self.assertFalse((self.root / "codex").exists())
        self.assertFalse(list(self.root.rglob("identity")))

    def test_a_damaged_client_is_listed_and_can_be_revoked(self):
        for name, damage in (("a", lambda p: (p / "client.json").write_text("[]")),
                             ("b", lambda p: (p / "client.json").unlink()),
                             ("c", lambda p: shutil.rmtree(p / "receipts"))):
            damage(self.enroll(name).path)
            self.enroll("codex")
            with contextlib.redirect_stdout(io.StringIO()) as out:
                enrollment.show(self.root)
            self.assertIn(f"{name}: damaged", out.getvalue())
            self.assertIn("codex: ready", out.getvalue())
            with patch.object(enrollment, "_run", return_value=subprocess.CompletedProcess([], 1)):
                self.assertTrue(enrollment.revoke(self.root, name, "trial"))
                enrollment.revoke(self.root, "codex", "trial")
        self.assertFalse(list(self.root.rglob("identity")))

    def test_an_interrupted_revocation_can_be_repeated(self):
        for step in ("unlink", "rename"):
            path = self.enroll("codex").path
            target = Path if step == "unlink" else enrollment.os
            with patch.object(target, step, side_effect=OSError("stopped")), self.assertRaises(OSError):
                enrollment.revoke(self.root, "codex", "trial")
            self.assertTrue(path.is_dir())
            self.assertEqual(enrollment.revoke(self.root, "codex", "trial"), [])
        self.assertFalse(list(self.root.rglob("identity")))

    def test_a_launcher_that_takes_the_receipt_late_keeps_its_keys(self):
        receipt = self.enroll("codex").receipt
        held = []

        def late(*_):
            held.append(open(receipt, "rb+"))
            fcntl.flock(held[0], fcntl.LOCK_EX)
            return subprocess.CompletedProcess([], 1)

        with patch.object(enrollment, "_run", late), self.assertRaisesRegex(ValueError, "in use"):
            enrollment.revoke(self.root, "codex", "trial")
        held[0].close()
        self.assertTrue((self.root / "codex/keys/driver/identity").is_file())

    def test_a_lost_or_older_counter_never_repeats_a_number(self):
        self.enroll("codex")
        self.enroll("claude")
        enrollment.revoke(self.root, "claude", "trial")
        counter = self.root / ".counter"
        for old in (None, "", "1", "x"):
            counter.unlink(missing_ok=True)
            if old is not None:
                counter.write_text(old)
                counter.chmod(0o600)
            with self.subTest(old=old), self.assertRaises(ValueError):
                self.enroll("next")
        counter.write_text("2")
        self.assertEqual(self.enroll("next").authority, 3)

    def test_links_are_refused_and_never_followed(self):
        self.enroll("codex")
        other = self.enroll("claude").path
        path = self.root / "codex"
        record, moved = path / "client.json", self.root.parent / "moved"
        for link in (os.link, os.symlink):
            os.rename(record, moved)
            link(moved, record)
            with self.assertRaises((OSError, ValueError)), enrollment.client(self.root, "codex"):
                pass
            record.unlink()
            os.rename(moved, record)
        os.symlink(path, self.root / "alias")
        with self.assertRaises(ValueError):
            enrollment.revoke(self.root, "alias", "trial")
        # A link in place of the keys must not cost the other client its own.
        os.rename(path / "keys", moved)
        os.symlink(other / "keys", path / "keys")
        with self.assertRaises(ValueError):
            enrollment.revoke(self.root, "codex", "trial")
        self.assertEqual(len(list((other / "keys").rglob("identity"))), 3)
        (path / "keys").unlink()
        os.rename(moved, path / "keys")
        os.link(path / "keys/driver/identity", moved)
        self.assertEqual(enrollment.revoke(self.root, "codex", "trial"),
                         ["another hard link to its driver key exists"])

    def test_records_and_names_must_be_private_and_exact(self):
        path = self.enroll("codex").path / "client.json"
        good = path.read_text()
        for bad in (good.replace('"version": 1', '"version": 2'), good.replace("}", ', "extra": 1}'),
                    good.replace('"version": 1', '"version": true'),
                    good.replace("ssh-ed25519", "ssh-rsa", 1), good.replace('"authority": 1', '"authority": 0'),
                    "[]", "1", "", "{" * 2000, good.replace('"keys": ["', '"keys": [1, "'), good + " " * 4096,
                    good.replace(key(11), key(10)), good.replace("AAAAC3", "AAAAC2")):
            path.write_text(bad)
            with self.assertRaises(ValueError), enrollment.client(self.root, "codex"):
                pass
        path.write_text(good)
        path.chmod(0o644)
        with self.assertRaises(ValueError), enrollment.client(self.root, "codex"):
            pass
        path.chmod(0o600)
        with patch.object(time, "time", return_value=time.time() + 31 * 86400), \
                self.assertRaisesRegex(ValueError, "expired"), enrollment.client(self.root, "codex"):
            pass
        for name in ("", "../codex", ".new-1", "Codex", "a" * 33):
            with self.assertRaises(ValueError):
                self.enroll(name)
        self.root.chmod(0o755)
        with self.assertRaises(ValueError), enrollment.client(self.root, "codex"):
            pass

    def test_the_stored_state_must_match_the_enrolled_client(self):
        c = self.enroll("codex")

        def state(**changes):
            roles = {role: {"principal": facts["principal"], "namespace": facts["namespace"], "key": facts["key"],
                            "credential": None} for role, facts in c.roles.items()}
            roles["driver"]["credential"] = 3
            data = {"version": 1, "authority": 1, "expires_unix": c.expires_unix, "next_attempt": 7, "roles": roles}
            data.update(changes)
            return data

        def read(data):
            ours, theirs = socket.socketpair()
            with ours, theirs:
                body = json.dumps(data).encode()
                theirs.sendall(struct.pack("<I", len(body)) + body + b"next")
                theirs.shutdown(socket.SHUT_WR)
                result = c.read_state(ours)
                self.assertEqual(ours.recv(8), b"next")
                return result

        self.assertEqual(read(state()), {"next_attempt": 7,
                                         "credentials": {"inspect": None, "driver": 3, "capture": None}})
        swapped = state()["roles"]
        swapped["driver"]["key"] = swapped["capture"]["key"]
        for changes in ({"next_attempt": 3}, {"next_attempt": True}, {"authority": 2}, {"expires_unix": 1},
                        {"version": True}, {"authority": True}, {"next_attempt": 2**64},
                        {"roles": swapped}, {"roles": {}}, {"roles": 1}, {"roles": {"driver": 1}},
                        {"extra": 1}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                read(state(**changes))


if __name__ == "__main__":
    unittest.main()
