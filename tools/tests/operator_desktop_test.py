"""The disposable launcher acknowledges only its exact preauthorized display."""
import contextlib
import io
import json
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from disposable_agent import Application, Request, Session, unique
from check_operator_desktop import (DESKTOP_WARNING, FRAME_ACCESS, INPUT_WARNING, LAUNCH_LINES, LAUNCH_NOTICE,
                                    NATIVE_WINDOW, TOGGLE_NOTICE, TRIAL_KEY, TRIAL_WINDOW, desktop_lines,
                                    desktop_passed, frames_drained, launch_passed, review, toggle_lines,
                                    clean_rounds, toggle_passed, two_agents_passed, window_passed)


class AgentRequest(unittest.TestCase):
    def test_desktop_input_frames_and_launch_are_independent(self):
        scroll = dict(op="scroll", at=[501, 191], delta=[0, 120])
        cases = [(dict(op="launch"), "launch"), (scroll, "desktop-input"),
                 (dict(op="frames"), "frames"), (dict(op="capture"), "capture")]
        for action, permission in cases:
            for _, other in cases:
                if other != permission:
                    with self.assertRaises(ValueError):
                        Request(action, {other}, set())
        wheel = Request(scroll, {"desktop-input"}, set())
        self.assertEqual(wheel.intent, struct.pack("<iiii", 501, 191, 0, 120))
        for bad in (dict(scroll, delta=[120, -120]), dict(scroll, delta=[0, 121]),
                    dict(scroll, at=[-1, 0]), dict(scroll, at=[True, 0]), dict(scroll, capture=True),
                    dict(op="desktop-input"), dict(op="input", events=[{"click": [0, 0]}])):
            with self.assertRaises(ValueError):
                Request(bad, {"desktop-input"}, set())
        with self.assertRaises(ValueError):
            Request(dict(op="launch", path="/tmp/other"), {"launch"}, set())
        frame = Request(dict(op="frames"), {"frames"}, set())
        frame.key = "f"
        ppm = b"P6\n1 1\n255\nabc"
        first, second = (struct.pack("<II", s, len(ppm)) + ppm for s in (2, 5))
        frame.data = first + second
        with self.assertRaises(ValueError):
            frame.verified("", ["A", "B"])
        active = "operator_trial status=active profile=operator access=Frames consent=once"
        pair = frame.verified(active, ["A", "B"])["frames"]
        self.assertEqual([entry["serial"] for entry in pair], [2, 5])
        for data in (second, second + first, first + first, first + second[:-1], first + second + b"x"):
            frame.data = data
            with self.assertRaises(ValueError):
                frame.verified(active, ["A", "B"])

    def test_application_choice_is_bounded_by_the_host(self):
        allowed = {"inspect", "click"}
        for rights in ({"click"}, {"inspect"}, allowed | {"invoke"}, allowed | {"paste"}):
            with self.assertRaises(ValueError):
                Application(rights)
        click = b'{"op":"input","events":[{"click":[4,9]}]}'
        for line in (click, b'', b'{"op":"stop"}', b'{"op":"inspect"}', b'{"op":"renew"}',
                     b'{"op":"input","events":[{"type":"a"}]}', b'{"op":"capture"}',
                     click[:-1] + b',"capture":true}', b' ' * 4097 + click):
            app = Application(allowed)
            app.output = io.StringIO()
            app.key, app.data = "test", b'{"sequence":"1"}'
            caller, peer = socket.socketpair()
            with self.subTest(line=line[:60]), caller, peer, patch("sys.stdin", io.TextIOWrapper(io.BytesIO(line))):
                if line == click:
                    choice = app.choose(caller)
                    expected = b"\x02\0" + choice.intent
                    self.assertTrue(choice.application)
                    self.assertIsNone(choice.followup)
                elif line in (b'', b'{"op":"stop"}'):
                    self.assertIsNone(app.choose(caller))
                    expected = b"\0\0"
                else:
                    with self.assertRaises(ValueError):
                        app.choose(caller)
                    expected = b""
                caller.shutdown(socket.SHUT_WR)
                self.assertEqual(peer.recv(258), expected)
                self.assertEqual(json.loads(app.output.getvalue()), dict(
                    op="inspect", stopped=False, desktop="disposable", key="test", snapshot={"sequence": "1"}))

    def test_application_reapproval_pins_roles_policy_and_delivery_order(self):
        allowed = {"inspect", "click", "capture"}
        for cap in (0, 6):
            with self.assertRaises(ValueError):
                Application(allowed, cap)
        app = Application(allowed, 2)
        click = Request(dict(op="input", events=[dict(click=[3, 4])]), allowed, set())
        capture = Request(dict(op="capture"), allowed, set())
        self.assertEqual(app.admission(app, "i")[2:], (1, False, 2))
        self.assertEqual(app.admission(click, "d")[2:], (3, False, 4))
        self.assertEqual(app.admission(app, "i")[2:], (1, True, 5))
        self.assertEqual(app.admission(click, "d")[2:], (3, True, 6))
        for request, key in [(app, "other"), (capture, "d")]:
            with self.assertRaises(ValueError):
                app.admission(request, key)
        self.assertEqual(app.admission(capture, "c")[2:], (7, False, 8))
        policy = dict(session=5, catalog=6, expires=7, inspection=8)
        app.policies["inspect"] = policy
        for field in policy:
            with self.assertRaises(ValueError):
                app.check_policy("inspect", dict(policy, **{field: 9}))
        app.key = "i"
        app.steps = [2, 3]
        first = "operator_trial window_input=pass applied=2 origin=synthetic grant=1 target=0000000000000001\n"
        second = first.replace("grant=1", "grant=2").replace("applied=2", "applied=3")
        self.assertTrue(app.verified(first + second, [])["stopped"])
        for log in (first, second + first, first + first, first + second + second):
            with self.assertRaises(ValueError):
                app.verified(log, [])

    def test_fragmented_inspection_does_not_consume_the_choice_channel(self):
        class Fragmented(io.BytesIO):
            def read(self, count):
                return super().read(min(2, count))

        app = Application({"inspect", "click"})
        wire = Fragmented(b"k" * 32 + b"\x03\0\0\0abcQ")
        app.launched(wire)
        app.receive(wire)
        self.assertEqual((app.data, wire.read(1)), (b"abc", b"Q"))
        with self.assertRaises(ValueError):
            app.receive(Fragmented(b"\x03\0\0\0ab"))

    def test_input_needs_explicit_capture_and_both_permissions(self):
        raw = dict(op="input", events=[dict(click=[1, 2])])
        allowed = {"click", "capture"}
        self.assertIsNone(Request(raw, allowed, set()).followup)
        self.assertEqual(Request(dict(raw, capture=True), allowed, set()).followup.mode, "capture")
        for rights, value in [({"click"}, True), ({"capture"}, True), (allowed, 1),
                              (allowed, False), (allowed, None), (allowed, "true")]:
            with self.assertRaises(ValueError):
                Request(dict(raw, capture=value), rights, set())

    def test_capture_cannot_reuse_the_input_key(self):
        request = Request({"op": "capture"}, {"capture"}, set())
        key = request.launched(io.BytesIO(b"k" * 32))
        owner, peer = socket.socketpair()
        with owner, peer:
            peer.sendall(b"k" * 32)
            peer.shutdown(socket.SHUT_WR)
            with self.assertRaisesRegex(ValueError, "reused input key"):
                review(owner, [], capture=True, bridge=request, role="capture",
                       prior_grant=({}, set()), prior_keys=(key,))

    def test_input_and_capture_reviews_share_only_one_session(self):
        policy = dict(expires=int(time.time()) + 60, catalog=1, inspection=None, session=8,
                      commands=[], desktop="Disposable", consent="AskEveryTime", epoch=0)
        for change in ({}, dict(session=9), dict(receipt=[2] * 16), dict(catalog=2),
                       dict(credential=1), dict(capture="stream"), dict(window_input=TRIAL_WINDOW)):
            request = Request(dict(op="input", events=[dict(click=[1, 2])], capture=True),
                              {"click", "capture"}, set())
            owner, peer = socket.socketpair()
            with self.subTest(change=change), owner, peer, contextlib.redirect_stdout(io.StringIO()):
                # Queue both reviews together so a buffered read can steal the next key.
                for i, client in enumerate((request, request.followup)):
                    key = bytes([42 + i]) * 32
                    peer.sendall(key)
                    for n, stage in enumerate(("enroll", "admit", "active")):
                        frame = dict(policy, key=client.launched(io.BytesIO(key)), stage=stage,
                                     lease=10000 if n else 0, receipt=[3 * i + n] * 16,
                                     credential=1 + 2 * i, attempt=1 + 2 * i + int(n > 0),
                                     principal={"agent": 42 + i}, profile="Operator" if i else "Isolated",
                                     source=dict(principal=42 + i, audience=42 + i, namespace=4 + i))
                        if i:
                            frame.update(capture="once")
                            if not n:
                                frame.update(change)
                        else:
                            frame.update(window_input=TRIAL_WINDOW if n else "ask-every-time")
                        peer.sendall(json.dumps(frame).encode() + b"\n")
                    data = b"image" if i else b"applied"
                    peer.sendall(b"active\nstopped\n" + len(data).to_bytes(4, "little") + data)
                peer.shutdown(socket.SHUT_WR)
                first = review(owner, [], window=True, bridge=request)
                args = dict(capture=True, role="capture", bridge=request.followup,
                            prior_grant=first, prior_keys=(request.key,))
                if change:
                    with self.assertRaises(ValueError):
                        review(owner, [], **args)
                else:
                    review(owner, [], **args)
                    self.assertEqual(request.followup.data, b"image")

    def test_only_the_host_selects_a_substitute_application(self):
        raw = dict(op="input", events=[dict(type="a")])
        with self.assertRaises(ValueError):
            Request(dict(raw, application="/other"), {"type"}, set())
        request = Request(raw, {"type"}, set())
        request.key = "test"
        request.data = b"applied"
        journal = "operator_trial window_input=pass applied=2 origin=synthetic grant=1 target=0000000000000001"
        with self.assertRaises(ValueError):
            request.verified(journal, list("AB"))
        request.application = True
        self.assertFalse(request.verified(journal, [])["editor_verified"])
        for bad in ("", journal.replace("applied=2", "applied=1"), journal.replace("synthetic", "physical")):
            with self.assertRaises(ValueError):
                request.verified(bad, [])

    def test_session_pins_scope_and_limits_requests(self):
        allowed = {"commands", "inspect"}
        for policy in ({"commands"}, {"inspect"}, allowed | {"paste"}, allowed | {"type"}):
            with self.assertRaises(ValueError):
                Session(policy, {"move"})
        session = Session(allowed, {"move"})
        self.assertEqual(session.mode, "browse")
        session.key = "test"
        session.output = io.StringIO()
        catalog = b'["move"]'
        replies = (len(catalog).to_bytes(4, "little") + catalog) * 8
        command = b'{"op":"commands"}\n'
        for data in (b'{"op":"invoke","command":"move"}', b'{"op":"stop"}',
                     b'{"op":"inspect","op":"commands"}', b' ' * 4097, command * 9):
            caller, peer = socket.socketpair()
            with caller, peer, patch("sys.stdin", io.TextIOWrapper(io.BytesIO(data))):
                with self.assertRaises(ValueError):
                    session.interact(caller, io.BytesIO(replies))
                caller.close()
                self.assertEqual(peer.recv(16), bytes([1]) * (8 if data.startswith(command) else 0))

    def test_session_returns_intermediate_results_and_stops_once(self):
        session = Session({"commands", "inspect", "invoke"}, {"prev", "next"})
        self.assertEqual(session.mode, "control")
        session.key = "test"
        session.output = io.StringIO()
        data = b'{"op":"commands"}\n{"op":"invoke","command":"prev"}\n{"op":"inspect"}\n{"op":"stop"}\n'
        replies = b"".join(len(r).to_bytes(4, "little") + r for r in (b'["next","prev"]', b"switched", b'{}'))
        caller, peer = socket.socketpair()
        with caller, peer, patch("sys.stdin", io.TextIOWrapper(io.BytesIO(data))):
            session.interact(caller, io.BytesIO(replies))
            peer.settimeout(1)
            self.assertEqual(peer.recv(8), bytes([1, 4, 2, 0]))
        answers = list(map(json.loads, session.output.getvalue().splitlines()))
        self.assertTrue(all(not r["stopped"] and r["key"] == "test" for r in answers))
        self.assertTrue(answers[1]["committed"] and answers[1]["focus_changed"])
        self.assertEqual(session.verified("", list("ABA"))["requests"], 3)
        with self.assertRaises(ValueError):
            session.verified("operator_trial status=failed", list("ABA"))

    def test_session_can_inspect_after_a_known_refusal_without_replaying(self):
        data = b'{"op":"invoke","command":"move"}\n{"op":"inspect"}\n{"op":"stop"}\n'
        known = (b"rejected", b"stale", b"denied", b"unavailable", b"overloaded", b"timed-out")
        for outcome in (*known, b"indeterminate", b"completed", b"unchanged", b"unexpected"):
            session = Session({"commands", "inspect", "invoke"}, {"move"})
            session.key = "test"
            session.output = io.StringIO()
            replies = io.BytesIO(b"".join(len(r).to_bytes(4, "little") + r for r in (outcome, b'{}')))
            caller, peer = socket.socketpair()
            with self.subTest(outcome=outcome), caller, peer, patch("sys.stdin", io.TextIOWrapper(io.BytesIO(data))):
                if outcome in known:
                    session.interact(caller, replies)
                    result, snapshot = map(json.loads, session.output.getvalue().splitlines())
                    self.assertEqual(result["outcome"], outcome.decode())
                    self.assertIs(result["committed"], False)
                    self.assertNotIn("focus_changed", result)
                    self.assertEqual(snapshot["op"], "inspect")
                else:
                    with self.assertRaises(ValueError):
                        session.interact(caller, replies)
                caller.close()
                self.assertEqual(peer.recv(8), bytes([3, 2, 0] if outcome in known else [3]))

    def test_wait_needs_an_inspection_in_this_grant_and_never_invokes(self):
        session = Session({"commands", "inspect"}, {"move"}, 2)
        session.key = "test"
        session.output = io.StringIO()
        wait = b'{"op":"wait"}\n'
        data = b'{"op":"inspect"}\n' + wait * 3 + b'{"op":"renew"}\n' + wait
        records = [b'{}', b'{"status":"timeout"}', b'{"status":"gap","snapshot":{"sequence":"9"}}',
                   b'{"status":"changed","snapshot":{"sequence":"10"}}']
        replies = io.BytesIO(b"".join(len(r).to_bytes(4, "little") + r for r in records))
        caller, peer = socket.socketpair()
        with caller, peer, patch("sys.stdin", io.TextIOWrapper(io.BytesIO(data))):
            session.interact(caller, replies)
            session.grant = 2
            with self.assertRaises(ValueError):
                session.interact(caller, replies)
            caller.close()
            self.assertEqual(peer.recv(16), bytes([2, 12, 12, 12, 11]))
        rows = [json.loads(line) for line in session.output.getvalue().splitlines()]
        self.assertEqual([r["status"] for r in rows if r["op"] == "wait"], ["timeout", "gap", "changed"])
        self.assertNotIn("snapshot", rows[1])
        self.assertEqual(rows[3]["snapshot"]["sequence"], "10")
        self.assertEqual(session.count, 4)
        with self.assertRaises(ValueError):
            Request({"op": "wait"}, {"inspect"}, set())

    def test_renewal_requires_another_grant_and_a_new_channel(self):
        allowed = {"commands", "inspect"}
        for cap in (0, 6):
            with self.assertRaises(ValueError):
                Session(allowed, {"move"}, cap)
        session = Session(allowed, {"move"}, 2)
        session.key = "test"
        session.output = io.StringIO()
        request = b'{"op":"inspect"}\n'
        renew = b'{"op":"renew"}\n'
        reply = b'\x02\0\0\0{}'
        with patch("sys.stdin", io.TextIOWrapper(io.BytesIO(request * 8 + renew + request))):
            for grant, ops in ((1, [2] * 8 + [11]), (2, [2, 0])):
                session.grant = grant
                caller, peer = socket.socketpair()
                with caller, peer:
                    session.interact(caller, io.BytesIO(reply * 8))
                    self.assertEqual(peer.recv(16), bytes(ops))
                    self.assertEqual(session.renewing, grant == 1)
        answers = list(map(json.loads, session.output.getvalue().splitlines()))
        self.assertEqual(answers[8], dict(op="renew", grant=2, desktop="disposable", key="test", stopped=False))
        marker = "operator_trial renewal=retired\n"
        self.assertEqual(session.verified(marker, list("AB"))["requests"], 9)
        for log in ("", marker * 2):
            with self.assertRaises(ValueError):
                session.verified(log, list("AB"))
        for data in (renew, request + renew, request + b'{"op":"renew","grant":3}'):
            caller, peer = socket.socketpair()
            with caller, peer, patch("sys.stdin", io.TextIOWrapper(io.BytesIO(data))):
                with self.assertRaises(ValueError):
                    session.interact(caller, io.BytesIO(reply))

    def test_request_cannot_expand_policy(self):
        for raw, policy in [
            (dict(op="invoke", command="move"), {"commands"}),
            (dict(op="invoke", command="other"), {"invoke"}),
            (dict(op="inspect"), {"capture"}),
            (dict(op="paste", text="abc"), {"copy"}),
            (dict(op="paste", text="é" * 2049), {"paste"}),
            (dict(op="copy"), {"paste"}),
            (dict(op="capture", allow=True), {"capture"}),
            (dict(op="input", events=[dict(type="a"), dict(click=[1, 2])]), {"type"}),
            (dict(op="input", events=[dict(click=[True, 0])]), {"click"}),
            (dict(op="input", events=[dict(type="123456789")]), {"type"}),
        ]:
            with self.assertRaises(ValueError):
                Request(raw, policy, {"move"})
        with self.assertRaises(ValueError):
            json.loads('{"op":"commands","op":"invoke"}', object_pairs_hook=unique)

    def test_grants_and_result_bounds(self):
        request = Request(dict(op="input", events=[dict(type="x 7"), dict(drag=[[0, 1], [-2, 4]])]),
                          {"type", "drag"}, set())
        self.assertEqual(request.count, 9)
        self.assertEqual(request.actions, [])
        for data in (b"", b"\\x05\\0\\0\\0abcd", (4097).to_bytes(4, "little") + bytes(4097)):
            with self.assertRaises(ValueError):
                request.receive(io.BytesIO(data))


class OwnerDisplay(unittest.TestCase):
    def test_writer_removal_and_refusal_belong_to_different_sessions(self):
        stop = "operator_trial stop=pass\n"
        removed = "operator_trial writer=pending\noperator_trial writer=closed\noperator_trial writer=removed\n"
        refused = "operator_trial writer=refused admission=denied reenroll=denied replacement=denied rename=denied\n"
        checkpoint = "operator_trial checkpoint=committed round=0\n"
        focus = "".join(f"operator_window {letter}\n" for letter in "ABA")
        good = (stop + removed + stop + focus + "operator_window B\noperator_window A\n" + checkpoint
                + refused + stop + focus + "operator_trial checkpoint=committed round=1\n")
        self.assertTrue(two_agents_passed(good))
        for bad in (good.replace(checkpoint + refused, refused + checkpoint),
                    good.replace(removed, ""), good.replace(stop, stop * 2, 1),
                    good.replace("writer=removed", ""), good.replace("writer=pending", ""), good.replace("writer=closed", "writer=open"),
                    good.replace(checkpoint, "operator_window B\n" + checkpoint),
                    good.replace("operator_window A\n" + checkpoint, checkpoint + "operator_window A\n"),
                    good.replace("rename=denied", "rename=allowed"), good + stop):
            self.assertFalse(two_agents_passed(bad))

    def test_two_agents_requires_two_distinct_local_commands_and_restart(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        base = [sys.executable, launcher, "--installed", "/", "--wm", sys.executable,
                "--layout", "test", "--two-agents"]
        for args in (["prev", "next"], ["--restart", "prev"], ["--restart", "prev", "prev"],
                     ["--restart", "--ssh-relay", sys.executable, "prev", "next"]):
            result = subprocess.run(base + args, capture_output=True, timeout=5)
            self.assertEqual(result.returncode, 2)
            self.assertIn(b"--two-agents needs", result.stderr)

    def test_expiry_requires_a_locked_drag_with_no_other_stop(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        base = [sys.executable, launcher, "--installed", "/", "--wm", sys.executable,
                "--layout", "test", "--expire", "--desktop-peer", sys.executable]
        ssh = ["--ssh-relay", sys.executable]
        drag = ["--stop-during", "drag"]
        for args in (drag, ssh, ssh + drag + ["--disconnect"], ssh + drag + ["--display-loss", "rebind"]):
            result = subprocess.run(base + args, capture_output=True, timeout=5)
            self.assertEqual(result.returncode, 2)
            self.assertIn(b"--expire requires", result.stderr)

    def test_cleanup_must_be_complete_and_belong_to_its_round(self):
        health = ("sophia_live_session_health schema=1 status=clean protocol_errors=0 pending_wm=0"
                  " pending_actions=0 pending_input=0 wm_degraded=false\n")
        cleanup = ("sophia_live_session_cleanup schema=1 status=clean app_groups=0 frontend_workers=0"
                   " namespace=revoked xauthority=removed\n")
        first = "operator_trial checkpoint=committed round=0\n"
        second = "operator_trial checkpoint=committed round=1\n"
        good = health + cleanup + first + health + cleanup + second
        self.assertTrue(clean_rounds(good, 2))
        absent = "operator_xtest status=absent\n"
        checked = good.replace(health, absent + health)
        self.assertTrue(clean_rounds(checked, 2, x11_window=True))
        self.assertFalse(clean_rounds(checked, 2))
        for bad in (good, absent * 2 + good, checked.replace(absent, "", 1),
                    checked.replace("absent", "present", 1), checked + absent):
            self.assertFalse(clean_rounds(bad, 2, x11_window=True))
        for bad in (good.replace(cleanup, "noise " + cleanup, 1),
                    good.replace(first, second), good.replace("removed", "removed?", 1),
                    health + first + health + cleanup * 2 + second):
            self.assertFalse(clean_rounds(bad, 2))

    def test_incomplete_installation_never_falls_back_to_building(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        with tempfile.TemporaryDirectory() as root:
            result = subprocess.run(
                [sys.executable, launcher, "--installed", root, "--wm", sys.executable,
                 "--layout", "test", "focus"], cwd=root, env={"PATH": root},
                capture_output=True, text=True, timeout=5,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stderr.strip(),
                             f"missing executable: {Path(root).resolve()}/sophia-operator-trial")

    def test_window_peer_refuses_every_other_scope(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        base = [sys.executable, "-B", launcher, "--installed", "/", "--wm", sys.executable,
                "--layout", "test"]
        peer = ["--window-peer", sys.executable]
        for extra in (peer + ["focus"], peer + ["--ssh-relay", sys.executable],
                      peer + ["--workload", sys.executable], peer + ["--disconnect"],
                      peer + ["--command-peer", sys.executable],
                      peer + ["--observe-peer", sys.executable], [],
                      peer + ["--stop-during", "button"], peer + ["--stop-during"], ["--edit", "focus"],
                      peer + ["--edit", "--stop-during", "key"],
                      peer + ["--display-loss", "rebind"],
                      ["--desktop-peer", sys.executable, "--stop-during", "drag", "--display-loss", "suspend"],
                      ["--stop-during", "key", "focus"], ["--stop-during", "drag"]):
            with self.subTest(extra=extra):
                result = subprocess.run(base + extra, capture_output=True, text=True, timeout=5)
                self.assertEqual(result.returncode, 2, result.stderr)

    def test_indicator_loss_accepts_window_stops_including_native_and_restart(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        empty = self.enterContext(tempfile.TemporaryDirectory())
        base = [sys.executable, "-B", launcher, "--installed", empty, "--wm", sys.executable,
                "--layout", "test", "--window-peer", sys.executable]
        for extra in (["--display-loss", "rebind", "--stop-during", "key"],
                      ["--display-loss", "suspend", "--stop-during", "drag", "--restart",
                       "--native-peer", sys.executable]):
            with self.subTest(extra=extra):
                result = subprocess.run(base + extra, capture_output=True, text=True, timeout=5)
                self.assertEqual((result.returncode, result.stderr.strip()),
                                 (1, f"missing executable: {Path(empty).resolve()}/sophia-operator-trial"))

    def test_frame_peer_refuses_every_other_scope(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        empty = self.enterContext(tempfile.TemporaryDirectory())
        base = [sys.executable, "-B", launcher, "--installed", empty, "--wm", sys.executable,
                "--layout", "test"]
        for peer, other in (("--frame-peer", "--desktop-peer"), ("--desktop-peer", "--frame-peer"),
                            ("--input-peer", "--frame-peer"), ("--capture-peer", "--frame-peer")):
            for extra in (["focus"], ["--ssh-relay", sys.executable, "--restart"], ["--workload", sys.executable],
                          ["--disconnect"], ["--command-peer", sys.executable],
                          ["--observe-peer", sys.executable], ["--window-peer", sys.executable],
                          ["--native-peer", sys.executable], ["--stop-during", "key"],
                          ["--stop-during", "drag", "focus"],
                          ["--ssh-relay", sys.executable, "--stop-during", "drag", "--disconnect"],
                          ["--stop-during", "drag", "--native-peer", sys.executable],
                          [other, sys.executable]):
                with self.subTest(peer=peer, extra=extra):
                    result = subprocess.run(base + [peer, sys.executable] + extra,
                                            capture_output=True, text=True, timeout=5)
                    self.assertEqual(result.returncode, 2, result.stderr)
            # Only the desktop peer accepts SSH or a stop during a drag. An accepted
            # command line gets as far as the installation check in the empty root.
            for extra in (["--stop-during", "drag"], ["--stop-during", "drag", "--restart"],
                          ["--ssh-relay", sys.executable, "--stop-during", "drag"],
                          ["--ssh-relay", sys.executable]):
                with self.subTest(peer=peer, extra=extra):
                    result = subprocess.run(base + [peer, sys.executable] + extra,
                                            capture_output=True, text=True, timeout=5)
                    if peer == "--desktop-peer":
                        self.assertEqual((result.returncode, result.stderr.strip()),
                                         (1, f"missing executable: {Path(empty).resolve()}/sophia-operator-trial"))
                    else:
                        self.assertEqual(result.returncode, 2, result.stderr)

    def test_application_capture_requires_one_surface_and_cleanup(self):
        def scene(*counts):
            layouts = [f"sophia_live_wm schema=1 status=layout_committed transaction=7 surfaces={n} outcome=Committed"
                       for n in counts]
            return "\n".join([*layouts, "operator_trial checkpoint=committed round=0"])
        self.assertTrue(frames_drained(scene(0, 1, 1, 0), 1, False, single=True))
        self.assertFalse(frames_drained(scene(0, 1, 0), 1, False))
        for counts in ((), (0,), (1,), (0, 1), (0, 2, 0), (1, 2, 1, 0)):
            self.assertFalse(frames_drained(scene(*counts), 1, False, single=True))

    def test_desktop_input_needs_each_exact_line_once_per_round(self):
        log = lambda lines, rounds=1: ("\n".join(["operator_window A"] + lines) + "\n") * rounds
        layout = "sophia_live_wm schema=1 status=layout_committed transaction=7 surfaces={} outcome=Committed"
        checkpoint = "operator_trial checkpoint=committed"
        self.assertEqual(desktop_lines("drag"), [
            "operator_trial desktop_peer=exited",
            "operator_trial desktop_input=pass applied=4 origin=synthetic grant=1 interrupted=drag takeover=supplied-motion",
            "operator_desktop_witness status=pass target=B interrupted=drag"])
        expired = log(desktop_lines("expiry"))
        self.assertIn("interrupted=drag lease=expired", expired)
        self.assertTrue(desktop_passed(expired, 1, "expiry"))
        self.assertFalse(desktop_passed(expired, 1, "drag"))
        self.assertFalse(desktop_passed(log(desktop_lines("drag")), 1, "expiry"))
        replaced = log(desktop_lines("drag", display_loss="rebind"))
        self.assertTrue(desktop_passed(replaced, 1, "drag", display_loss="rebind"))
        self.assertFalse(desktop_passed(replaced, 1, "drag", display_loss="suspend"))
        self.assertFalse(desktop_passed(replaced, 1, "drag"))
        self.assertEqual(desktop_lines()[1:], [
            "operator_trial desktop_input=pass applied=6 origin=synthetic grant=1",
            "operator_desktop_witness status=pass target=B"])
        for stop, other in ((None, "drag"), ("drag", None)):
            good, wrong = desktop_lines(stop), desktop_lines(other)
            session = log([layout.format(0), layout.format(2), *good, layout.format(0), checkpoint])
            with self.subTest(stop=stop):
                self.assertTrue(desktop_passed(log(good), 1, stop))
                self.assertTrue(desktop_passed(log(good, 2), 2, stop))
                self.assertFalse(desktop_passed(log(good, 2), 1, stop))
                self.assertFalse(desktop_passed(log(good), 2, stop))
                self.assertFalse(desktop_passed(log(good), 1, other))
                self.assertTrue(frames_drained(session * 2, 2, True, stop))
                self.assertFalse(frames_drained(session * 2, 2, True, other))
                self.assertFalse(frames_drained(session * 2, 1, True, stop))
                # The windows must be gone before the checkpoint, in every round.
                self.assertFalse(frames_drained(
                    log([layout.format(0), layout.format(2), *good, checkpoint]), 1, True, stop))
                # Two verdicts in one round do not cover a round with none.
                self.assertFalse(frames_drained(session.replace(good[1], "", 1) + session, 2, True, stop))
            for i, line in enumerate(good):
                with self.subTest(stop=stop, line=line):
                    for lines in (good[:i] + good[i + 1:], good + [line],
                                  good[:i] + [" " + line] + good[i + 1:],
                                  good[:i] + [line + " extra=1"] + good[i + 1:],
                                  good[:i] + [wrong[i]] + good[i + 1:] if i else good + [line + "x"]):
                        self.assertFalse(desktop_passed(log(lines), 1, stop))
            for extra in ("operator_desktop_witness status=fail", "operator_desktop_witness status=fail reason=x",
                          "operator_trial desktop_input=fail", "operator_trial desktop_peer=failed",
                          "operator_trial desktop_input=pass applied=5 origin=synthetic grant=1 interrupted=drag",
                          "operator_trial desktop_input=pass applied=4 origin=synthetic grant=1 interrupted=key",
                          "operator_trial desktop_input=pass applied=6 origin=physical grant=1", wrong[1], wrong[2]):
                with self.subTest(stop=stop, extra=extra):
                    self.assertFalse(desktop_passed(log(good + [extra]), 1, stop))

    def test_window_edit_requires_both_the_application_effect_and_all_deliveries(self):
        witness = "operator_edit_witness status=pass target=B source=keys length=3 clicks=1 drags=1"
        host = "operator_trial window_input=pass applied=11 origin=synthetic grant=1 target=0000000000000001"
        peer = "operator_trial window_peer=exited\n"
        good = witness + "\n" + host + "\n" + peer
        self.assertTrue(window_passed(good, 1, None, True))
        self.assertFalse(window_passed(good, 1, None))
        for bad in (host, witness, good * 2, good.replace(peer, ""), good + peer,
                    good.replace(peer, "noise " + peer), good.replace("applied=11", "applied=5"),
                    good.replace("clicks=1", "clicks=0"), good.replace("length=3", "length=2"),
                    good.replace("drags=1", "drags=0"), good + "operator_window_driver status=pass"):
            self.assertFalse(window_passed(bad, 1, None, True))

    def test_each_window_mode_needs_its_own_witness_and_host_lines(self):
        witness = {None: "operator_window_driver status=pass",
                   "key": "operator_window_driver status=pass revoked=key",
                   "drag": "operator_window_driver status=pass revoked=drag"}
        host = {None: "operator_trial window_input=pass applied=5",
                "key": "operator_trial window_input=pass applied=1 revoked=key takeover=supplied-pause",
                "drag": "operator_trial window_input=pass applied=3 revoked=drag takeover=supplied-pause"}
        def log(w, h, rounds=1):
            line = host[h] + " origin=synthetic grant=1 target=0000000000000001"
            return "\n".join(["operator_window A", witness[w], "operator_trial window_peer=exited",
                              "noise", line] * rounds) + "\n"
        for mode in witness:
            for w in witness:
                for h in host:
                    with self.subTest(mode=mode, witness=w, host=h):
                        self.assertEqual(window_passed(log(w, h), 1, mode), mode == w == h)
            self.assertTrue(window_passed(log(mode, mode, 2), 2, mode))
            self.assertFalse(window_passed(log(mode, mode, 2), 1, mode))
            self.assertFalse(window_passed(log(mode, mode), 2, mode))
            good = log(mode, mode)
            if mode:
                self.assertFalse(window_passed(good.replace(" takeover=supplied-pause", ""), 1, mode))
                for loss in ("rebind", "suspend"):
                    changed = good.replace("takeover=supplied-pause", f"display=supplied-{loss}")
                    self.assertTrue(window_passed(changed, 1, mode, display_loss=loss))
                    self.assertTrue(window_passed(changed * 2, 2, mode, display_loss=loss))
                    self.assertFalse(window_passed(changed + good, 2, mode, display_loss=loss))
                    self.assertFalse(window_passed(changed, 1, mode))
                    self.assertFalse(window_passed(good, 1, mode, display_loss=loss))
            for extra in ("operator_window_driver status=fail reason=extra_event\n",
                          witness[None] + "\n", host["key"] + "\n",
                          "operator_trial window_input=fail\n"):
                with self.subTest(mode=mode, extra=extra):
                    self.assertFalse(window_passed(good + extra, 1, mode))
            self.assertFalse(window_passed(good.replace(witness[mode], " " + witness[mode]), 1, mode))
        for changed in ("grant=1", "origin=synthetic", "target=0000000000000001", "applied=5"):
            self.assertFalse(window_passed(log(None, None).replace(changed, changed + "0"), 1, None))
        for forged in ("applied=2 revoked=key", "applied=1 revoked=keys", "applied=3 revoked=key",
                       "applied=1 revoked=drag", "applied=1"):
            with self.subTest(forged=forged):
                text = log("key", "key").replace("applied=1 revoked=key", forged)
                self.assertFalse(window_passed(text, 1, "key"))
        self.assertFalse(window_passed(log("drag", "drag").replace("applied=3", "applied=5"), 1, "drag"))

    def test_renewal_pins_the_original_session_and_all_receipts(self):
        for change in (dict(session=9), dict(receipt=[3] * 16), dict(attempt=2),
                       dict(commands=["other"]), dict(key="other"), dict(inspection=3)):
            with self.subTest(change=change):
                self.exchange(change, restart=True, renew=True)

    def exchange(self, changes=None, restart=False, relay=False, disconnect=False, renew=False,
                 window=False, native=False, at=None, frames=False, desktop=False, launch=False,
                 toggle=None, clipboard=None):
        target = NATIVE_WINDOW if native else TRIAL_WINDOW
        actions = [] if window or frames or desktop or launch else ["focus"]
        bad = None if not changes else (1 if restart else 2) if at is None else at
        owner, peer = socket.socketpair()
        with owner, peer, contextlib.redirect_stdout(io.StringIO()) as display:
            expires = int(time.time()) + 60
            previous = None
            if restart:
                previous = (dict(expires=expires, catalog=1, inspection=None if not actions else 2,
                                 session=8 if renew else 7),
                            {bytes([n]) * 16 for n in (3, 4, 5)})
            for i, stage in enumerate(("enroll", "admit", "active")):
                if restart and not i:
                    continue
                frame = dict(stage=stage, lease=10000 if i else 0, receipt=[i] * 16,
                             key=TRIAL_KEY, commands=["focus"], expires=expires,
                             catalog=1, inspection=2, epoch=0, credential=1,
                             principal={"agent": 42}, source={"principal": 42, "namespace": 3, "audience": 42},
                             desktop="Disposable", profile="Isolated", consent="AskEveryTime",
                             session=8, attempt=3 if restart else (2 if i else 1))
                if relay:
                    host = bytes.fromhex("cdbbff9d4ee265d3b47c1d036a5308ef474febfc850fcb1cb57bef5b8f8ea246")
                    frame["source"] = {"ssh_host_sha256": list(host)}
                if window:
                    frame.update(commands=[], inspection=None,
                                 source={"principal": 42, "namespace": target["driver_namespace"], "audience": 42},
                                 window_input=dict(target) if i else "ask-every-time")
                if toggle:
                    frame.update(window_semantics=frame.pop("window_input"), toggle=toggle)
                if clipboard:
                    field = "copy_from_window" if clipboard == "copy" else "paste_to_window"
                    frame[field] = frame.pop("window_input")
                if frames or desktop:
                    frame.update(commands=[], inspection=None, profile="Operator",
                                 source={"principal": 42, "namespace": 4, "audience": 42},
                                 desktop_access=dict(input=desktop, frames=frames))
                if launch:
                    frame.update(commands=[], inspection=None, profile="Operator",
                                 source={"principal": 42, "namespace": 5, "audience": 42},
                                 launch_application="launchproof")
                if i == bad:
                    frame.update(changes)
                peer.sendall(json.dumps(frame).encode() + b"\n")
            peer.sendall(b"active\nstopped\n")
            if changes:
                bridge = None
                if renew:
                    bridge = Session({"commands", "inspect"}, {"focus"}, 2)
                    bridge.key, bridge.grant = TRIAL_KEY, 2
                with self.assertRaises(ValueError):
                    review(owner, actions, previous, relay=relay, window=window, native=native, bridge=bridge,
                           frames=frames, desktop=desktop, launch=launch, toggle=toggle, clipboard=clipboard)
                self.assertNotIn("CONTROL ACTIVE", display.getvalue())
            else:
                review(owner, actions, previous, relay=relay, disconnect=disconnect, window=window, native=native,
                       frames=frames, desktop=desktop, launch=launch, toggle=toggle, clipboard=clipboard)
                output = display.getvalue()
                for right, notice in TOGGLE_NOTICE.items():
                    self.assertEqual(output.count(notice), (1 if restart else 2) * (right == toggle))
                self.assertEqual(toggle == "activate", "WARNING window toggle" in output)
                self.assertEqual(launch, output.count(LAUNCH_NOTICE) == (1 if restart else 2))
                self.assertEqual(launch, "no input, frames, clipboard or commands" in output)
                self.assertEqual(desktop and frames, output.count(DESKTOP_WARNING) == (1 if restart else 2))
                self.assertEqual(desktop and not frames, output.count(INPUT_WARNING) == (1 if restart else 2))
                self.assertEqual(desktop, "account's authority" in output)
                self.assertEqual(frames and not desktop, "the peer can read and save ordinary desktop frames"
                                 " | no input or command grant" in output)
                self.assertEqual(window and not toggle and not clipboard,
                                 "keys, buttons and drag to this window only" in output)
                scopes = (4, 3) if native else (2, 4)
                self.assertEqual(window, "Window 0000000000000001 | application session 1"
                                 f" | namespace {scopes[0]} | seat 1\nDriver 2 | namespace {scopes[1]}\n" in output)
                self.assertLess(output.index("CONTROL ARMED"), output.index("CONTROL ACTIVE"))
                self.assertLess(output.index("CONTROL ACTIVE"), output.index("CONTROL STOPPED"))
            owner.shutdown(socket.SHUT_WR)
            with peer.makefile("rb") as replies:
                expected = b"".join(reply + bytes([i]) * 16 for i, reply in enumerate((b"E", b"A", b"V"))
                                    if (i or not restart) and (bad is None or i < bad))
                self.assertEqual(replies.read(), expected)

    def test_window_input_scope_is_exact_at_every_stage(self):
        for restart in (False, True):
            self.exchange(restart=restart, window=True)
        forged = [dict(TRIAL_WINDOW, **change) for change in (
            dict(target="0000000000000002"), dict(namespace=3), dict(namespace=4),
            dict(driver=1), dict(driver_namespace=3), dict(seat=2), dict(application_session=2),
            dict(application_session=True), dict(seat=1.0), dict(capture=True), dict(clipboard=True))]
        forged.append({k: v for k, v in TRIAL_WINDOW.items() if k != "driver"})
        forged += ["ask-every-time", None, True, [TRIAL_WINDOW]]
        for value in forged:
            for restart, at in ((False, 1), (False, 2), (True, 1), (True, 2)):
                with self.subTest(window_input=value, restart=restart, at=at):
                    self.exchange(dict(window_input=value), restart, window=True, at=at)
        for change in (dict(window_input=dict(TRIAL_WINDOW)), dict(window_input=None),
                       dict(inspection=2), dict(inspection=0), dict(commands=["focus"]),
                       dict(source={"principal": 42, "namespace": 3, "audience": 42})):
            with self.subTest(change=change):
                self.exchange(change, window=True, at=0)
        for change in (dict(inspection=2), dict(inspection=0), dict(inspection=False),
                       dict(commands=["focus"]), dict(catalog=2),
                       dict(source={"principal": 42, "namespace": 3, "audience": 42}),
                       dict(source={"principal": 42, "namespace": 2, "audience": 42}),
                       dict(source={"ssh_host_sha256": [3] * 32})):
            with self.subTest(change=change):
                self.exchange(change, window=True)

    def test_native_window_requires_its_own_driver_and_application(self):
        with self.assertRaises(ValueError):
            review(None, [], native=True)
        for restart in (False, True):
            self.exchange(restart=restart, window=True, native=True)
            for at in (1, 2):
                for change in (dict(window_input=TRIAL_WINDOW),
                               dict(window_input=dict(NATIVE_WINDOW, namespace=2)),
                               dict(source={"principal": 42, "namespace": 4, "audience": 42})):
                    self.exchange(change, restart, window=True, native=True, at=at)
                self.exchange(dict(window_input=NATIVE_WINDOW), restart, window=True, at=at)
        for right in ("read", "activate"):
            for at in (0, 1, 2):
                self.exchange(dict(window_semantics="ask-every-time" if not at else NATIVE_WINDOW,
                                   toggle=right), window=True, native=True, at=at)

    def test_frame_access_scope_is_exact_at_every_stage(self):
        for restart in (False, True):
            self.exchange(restart=restart, frames=True)
        access = [dict(input=True, frames=True), dict(input=True, frames=False),
                  dict(input=False, frames=False), dict(input=0, frames=1), dict(frames=True),
                  dict(FRAME_ACCESS, capture=True), None, True, "ask-every-time", [FRAME_ACCESS]]
        changes = [dict(desktop_access=value) for value in access] + [
            dict(profile="Isolated"), dict(desktop="Personal"), dict(inspection=2),
            dict(commands=["focus"]), dict(consent="AlwaysAllowWhileUnlocked"),
            dict(source={"principal": 42, "namespace": 3, "audience": 42}),
            dict(source={"ssh_host_sha256": [3] * 32}), dict(window_input="ask-every-time"),
            dict(window_input=dict(TRIAL_WINDOW)), dict(window_semantics=dict(TRIAL_WINDOW)),
            dict(toggle="read"), dict(capture=True)]
        for change in changes:
            for restart, at in ((False, 0), (False, 1), (False, 2), (True, 1), (True, 2)):
                with self.subTest(change=change, restart=restart, at=at):
                    self.exchange(change, restart, frames=True, at=at)
        # No other trial accepts the field, and this one accepts nothing else.
        for at in (0, 1, 2):
            for value in (FRAME_ACCESS, dict(input=True, frames=True)):
                with self.subTest(desktop_access=value, at=at):
                    self.exchange(dict(desktop_access=value), at=at)
                    self.exchange(dict(desktop_access=value), window=True, at=at)
        for wrong in (dict(window=True), dict(relay=True), dict(disconnect=True)):
            with self.assertRaisesRegex(ValueError, "desktop access takes no"):
                review(None, [], frames=True, **wrong)
        with self.assertRaisesRegex(ValueError, "desktop access takes no"):
            review(None, ["focus"], frames=True)

    def test_desktop_access_scope_is_exact_at_every_stage(self):
        for restart in (False, True):
            self.exchange(restart=restart, frames=True, desktop=True)
            self.exchange(restart=restart, desktop=True)
            for at in range(int(restart), 3):
                self.exchange(dict(desktop_access=dict(input=True, frames=True)), restart,
                              desktop=True, at=at)
        both = dict(input=True, frames=True)
        access = [FRAME_ACCESS, dict(input=True, frames=False), dict(input=False, frames=False),
                  dict(input=1, frames=1), dict(input=True), dict(frames=True),
                  dict(both, clipboard=True), dict(both, commands=True), None, True,
                  "ask-every-time", [both]]
        changes = [dict(desktop_access=value) for value in access] + [
            dict(profile="Isolated"), dict(desktop="Personal"), dict(inspection=2),
            dict(commands=["focus"]), dict(consent="AlwaysAllowWhileUnlocked"),
            dict(source={"principal": 42, "namespace": 3, "audience": 42}),
            dict(source={"ssh_host_sha256": [3] * 32}), dict(window_input="ask-every-time"),
            dict(window_input=dict(TRIAL_WINDOW)), dict(window_semantics=dict(TRIAL_WINDOW)),
            dict(toggle="activate"), dict(clipboard=True), dict(capture=True),
            dict(receipt=[9] * 15), dict(receipt=[3] * 16), dict(lease=20000)]
        for change in changes:
            for restart, at in ((False, 0), (False, 1), (False, 2), (True, 1), (True, 2)):
                if change == dict(receipt=[3] * 16) and not restart:
                    continue  # Fresh in a first run. Only a restart has seen it.
                with self.subTest(change=change, restart=restart, at=at):
                    self.exchange(change, restart, frames=True, desktop=True, at=at)
        for wrong in (dict(launch=True), dict(window=True), dict(frames=True, window=True),
                      dict(frames=True, relay=True), dict(frames=True, disconnect=True)):
            with self.subTest(wrong=wrong), self.assertRaises(ValueError):
                review(None, [], desktop=True, **wrong)
        with self.assertRaises(ValueError):
            review(None, ["focus"], frames=True, desktop=True)

    def test_clipboard_requires_one_direction_and_the_approved_window(self):
        for direction, other in (("copy", "paste_to_window"), ("paste", "copy_from_window")):
            options = dict(window=True, native=True, clipboard=direction)
            self.exchange(**options)
            for at in (0, 1, 2):
                scope = NATIVE_WINDOW if at else "ask-every-time"
                for change in ({other: scope}, {"window_input": scope}, {"toggle": "read"}):
                    self.exchange(change, at=at, **options)
            with self.assertRaises(ValueError):
                review(None, [], toggle="activate", **options)

    def test_toggle_scope_is_exact_at_every_stage(self):
        for bad in (dict(toggle="read"), dict(toggle="read", window=True),
                    dict(toggle="write", window=True, native=True),
                    dict(toggle=True, window=True, native=True)):
            with self.assertRaisesRegex(ValueError, "toggle grant"):
                review(None, [], **bad)
        other = {"read": "activate", "activate": "read"}
        for right in other:
            for restart in (False, True):
                self.exchange(restart=restart, window=True, native=True, toggle=right)
                for at in (1, 2) if restart else (0, 1, 2):
                    scope = NATIVE_WINDOW if at else "ask-every-time"
                    for change in (dict(toggle=other[right]), dict(toggle=None), dict(toggle=True),
                                   dict(toggle=[right]), dict(window_input=scope),
                                   dict(window_semantics=None), dict(window_semantics=TRIAL_WINDOW),
                                   dict(window_semantics=dict(NATIVE_WINDOW, target="0000000000000002")),
                                   dict(window_semantics=dict(NATIVE_WINDOW, capture=True)),
                                   dict(window_semantics="ask-every-time" if at else NATIVE_WINDOW),
                                   dict(desktop_access=FRAME_ACCESS), dict(launch_application="launchproof"),
                                   dict(commands=["focus"]), dict(inspection=2), dict(profile="Operator"),
                                   dict(source={"principal": 42, "namespace": 4, "audience": 42})):
                        with self.subTest(right=right, restart=restart, at=at, change=change):
                            self.exchange(change, restart, window=True, native=True, toggle=right, at=at)
        # A right added to a window input or action grant is refused.
        for at in (0, 1, 2):
            self.exchange(dict(toggle="read"), window=True, native=True, at=at)
            self.exchange(dict(toggle="read"), at=at)

    def test_toggle_needs_each_exact_line_once_per_round(self):
        def log(right, rounds=1):
            return ("\n".join(["operator_window A", "noise"] + toggle_lines(right))
                    + "\noperator_trial checkpoint=committed round=0\n") * rounds
        self.assertEqual(toggle_lines("read"), [
            "operator_toggle_witness status=pass target=B right=read",
            "operator_trial toggle_peer=exited right=read",
            "operator_trial toggle=pass grant=1 target=0000000000000001 right=read"])
        for right, wrong in (("read", "activate"), ("activate", "read")):
            good = log(right)
            self.assertTrue(toggle_passed(good, 1, right))
            self.assertTrue(toggle_passed(log(right, 2), 2, right))
            misplaced = good.replace("operator_window A", toggle_lines(right)[0])
            self.assertFalse(toggle_passed(misplaced + good.replace(toggle_lines(right)[0], ""), 2, right))
            self.assertFalse(toggle_passed(log(right, 2), 1, right))
            self.assertFalse(toggle_passed(good, 2, right))
            self.assertFalse(toggle_passed(good, 1, wrong))
            for line in toggle_lines(right):
                with self.subTest(right=right, line=line):
                    self.assertFalse(toggle_passed(good.replace(line + "\n", ""), 1, right))
                    self.assertFalse(toggle_passed(good + line + "\n", 1, right))
                    self.assertFalse(toggle_passed(good.replace(line, " " + line), 1, right))
                    self.assertFalse(toggle_passed(good.replace(line, line + " extra=1"), 1, right))
            for extra in (toggle_lines(wrong) + [
                    "operator_toggle_witness status=fail reason=unchanged",
                    "operator_trial toggle=fail", "operator_trial toggle_peer=failed",
                    "operator_window_driver status=pass", "operator_trial window_peer=exited",
                    "operator_trial window_input=pass applied=5 origin=synthetic grant=1"
                    " target=0000000000000001",
                    "operator_desktop_witness status=pass target=B", "operator_trial desktop_peer=exited",
                    "operator_trial desktop_input=pass applied=6 origin=synthetic grant=1",
                    "operator_trial frame_peer=exited"] + LAUNCH_LINES):
                with self.subTest(right=right, extra=extra):
                    self.assertFalse(toggle_passed(good + extra + "\n", 1, right))
            for changed in ("grant=1", "target=0000000000000001", "target=B"):
                self.assertFalse(toggle_passed(good.replace(changed, changed + "0"), 1, right))

    def test_semantic_peer_refuses_every_other_scope(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        empty = self.enterContext(tempfile.TemporaryDirectory())
        common = [sys.executable, "-B", launcher, "--installed", empty, "--wm", sys.executable,
                  "--layout", "test"]
        peer, native = ["--semantic-peer", sys.executable], ["--native-peer", sys.executable]
        base = common + peer + native + ["--toggle", "read"]
        for refused in (common + peer + native, common + peer + ["--toggle", "read"],
                        common + native + ["--toggle", "read"], common + ["--toggle", "read", "focus"],
                        common + peer + native + ["--toggle", "write"],
                        common + ["--window-peer", sys.executable] + native + ["--toggle", "activate"]):
            with self.subTest(refused=refused[len(common):]):
                result = subprocess.run(refused, capture_output=True, text=True, timeout=5)
                self.assertEqual(result.returncode, 2, result.stderr)
        for extra in (["focus"], ["--ssh-relay", sys.executable], ["--workload", sys.executable],
                      ["--disconnect"], ["--command-peer", sys.executable],
                      ["--observe-peer", sys.executable], ["--window-peer", sys.executable],
                      ["--frame-peer", sys.executable], ["--desktop-peer", sys.executable],
                      ["--launch-peer", sys.executable], ["--stop-during", "key"],
                      ["--stop-during", "drag"]):
            with self.subTest(extra=extra):
                result = subprocess.run(base + extra, capture_output=True, text=True, timeout=5)
                self.assertEqual(result.returncode, 2, result.stderr)
        for extra in ([], ["--restart"], ["--toggle", "activate"]):
            with self.subTest(extra=extra):
                result = subprocess.run(base + extra, capture_output=True, text=True, timeout=5)
                self.assertEqual((result.returncode, result.stderr.strip()),
                                 (1, f"missing executable: {Path(empty).resolve()}/sophia-operator-trial"))

    def test_launch_peer_refuses_every_other_scope(self):
        launcher = Path(__file__).resolve().parents[1] / "check_operator_desktop.py"
        empty = self.enterContext(tempfile.TemporaryDirectory())
        base = [sys.executable, "-B", launcher, "--installed", empty, "--wm", sys.executable,
                "--layout", "test", "--launch-peer", sys.executable]
        for extra in (["focus"], ["--ssh-relay", sys.executable], ["--workload", sys.executable],
                      ["--disconnect"], ["--command-peer", sys.executable],
                      ["--observe-peer", sys.executable], ["--window-peer", sys.executable],
                      ["--frame-peer", sys.executable], ["--desktop-peer", sys.executable],
                      ["--native-peer", sys.executable], ["--stop-during", "key"],
                      ["--stop-during", "drag"], ["--launch-peer", sys.executable, "focus"]):
            with self.subTest(extra=extra):
                result = subprocess.run(base + extra, capture_output=True, text=True, timeout=5)
                self.assertEqual(result.returncode, 2, result.stderr)
        for extra in ([], ["--restart"]):
            with self.subTest(extra=extra):
                result = subprocess.run(base + extra, capture_output=True, text=True, timeout=5)
                self.assertEqual((result.returncode, result.stderr.strip()),
                                 (1, f"missing executable: {Path(empty).resolve()}/sophia-operator-trial"))

    def test_launch_needs_each_exact_line_once_per_round(self):
        layout = "sophia_live_wm schema=1 status=layout_committed transaction=7 surfaces={} outcome=Committed"
        focus = ["operator_window A", "operator_window B", "operator_window C"]
        def session(lines, surfaces=(0, 1, 2, 3, 0)):
            return "\n".join([layout.format(n) for n in surfaces[:-1]] + focus + lines
                             + [layout.format(surfaces[-1]), "operator_trial checkpoint=committed"]) + "\n"
        good = session(LAUNCH_LINES)
        self.assertEqual(LAUNCH_LINES, [
            "operator_trial launch_peer=exited",
            "operator_trial launch=started grant=1 application=launchproof",
            "operator_launch_witness status=pass target=C"])
        self.assertTrue(launch_passed(good, 1))
        self.assertTrue(launch_passed(good * 2, 2))
        self.assertFalse(launch_passed(good * 2, 1))
        self.assertFalse(launch_passed(good, 2))
        self.assertTrue(frames_drained(good * 2, 2, False, launch=True))
        self.assertFalse(frames_drained(good * 2, 1, False, launch=True))
        # The launched window must appear, and every window must be gone, in every round.
        self.assertFalse(frames_drained(session(LAUNCH_LINES, (0, 1, 2, 0)), 1, False, launch=True))
        self.assertFalse(frames_drained(session(LAUNCH_LINES, (0, 1, 2, 3, 3)), 1, False, launch=True))
        # Two verdicts in one round do not cover a round with none.
        self.assertFalse(frames_drained(session(LAUNCH_LINES + LAUNCH_LINES[1:2]) + session(
            LAUNCH_LINES[:1] + LAUNCH_LINES[2:]), 2, False, launch=True))
        for i, line in enumerate(LAUNCH_LINES):
            with self.subTest(line=line):
                for lines in (LAUNCH_LINES[:i] + LAUNCH_LINES[i + 1:], LAUNCH_LINES + [line],
                              LAUNCH_LINES[:i] + [" " + line] + LAUNCH_LINES[i + 1:],
                              LAUNCH_LINES[:i] + [line + " extra=1"] + LAUNCH_LINES[i + 1:],
                              LAUNCH_LINES + [line + "x"]):
                    self.assertFalse(launch_passed(session(lines), 1))
        for extra in ("operator_launch_witness status=fail reason=arguments",
                      "operator_trial launch=started grant=2 application=launchproof",
                      "operator_trial launch=started grant=1 application=terminal",
                      "operator_trial launch=refused", "operator_trial launch_peer=failed",
                      "operator_desktop_witness status=pass target=B",
                      "operator_trial desktop_input=pass applied=6 origin=synthetic grant=1",
                      "operator_trial desktop_peer=exited", "operator_trial frame_peer=exited"):
            with self.subTest(extra=extra):
                self.assertFalse(launch_passed(session(LAUNCH_LINES + [extra]), 1))

    def test_launch_scope_is_exact_at_every_stage(self):
        for restart in (False, True):
            self.exchange(restart=restart, launch=True)
        changes = [dict(launch_application=value) for value in (
            "terminal", "launchproof ", "registered:launchproof", ["launchproof"], None, True, 1,
            {"application": "launchproof"}, {"application": "launchproof", "arguments": []})] + [
            dict(launch_arguments=[]), dict(launch_arguments=["x"]), dict(arguments=["x"]),
            dict(desktop_access=dict(FRAME_ACCESS)), dict(desktop_access=dict(input=True, frames=True)),
            dict(desktop_access=dict(input=False, frames=False)),
            dict(window_input="ask-every-time"), dict(window_input=dict(TRIAL_WINDOW)),
            dict(window_semantics=dict(TRIAL_WINDOW)), dict(clipboard=True), dict(capture=True),
            dict(profile="Isolated"), dict(desktop="Personal"), dict(inspection=2), dict(inspection=0),
            dict(commands=["focus"]), dict(commands=["launchproof"]),
            dict(consent="AlwaysAllowWhileUnlocked"),
            dict(source={"principal": 42, "namespace": 4, "audience": 42}),
            dict(source={"principal": 42, "namespace": 3, "audience": 42}),
            dict(source={"ssh_host_sha256": [3] * 32}),
            dict(receipt=[9] * 15), dict(receipt=[3] * 16), dict(lease=20000)]
        for change in changes:
            for restart, at in ((False, 0), (False, 1), (False, 2), (True, 1), (True, 2)):
                if change == dict(receipt=[3] * 16) and not restart:
                    continue  # Fresh in a first run. Only a restart has seen it.
                with self.subTest(change=change, restart=restart, at=at):
                    self.exchange(change, restart, launch=True, at=at)
        # The field must be present at every stage, and no other trial accepts it.
        for at in (0, 1, 2):
            with self.subTest(at=at):
                self.exchange(dict(source={"principal": 42, "namespace": 5, "audience": 42},
                                   launch_application="launchproof"), at=at)
                self.exchange(dict(launch_application="launchproof"), at=at)
                self.exchange(dict(launch_application="launchproof"), window=True, at=at)
                self.exchange(dict(launch_application="launchproof"), frames=True, at=at)
                self.exchange(dict(launch_application="launchproof"), frames=True, desktop=True, at=at)
        for wrong in (dict(window=True), dict(frames=True), dict(frames=True, desktop=True),
                      dict(relay=True), dict(disconnect=True)):
            with self.subTest(wrong=wrong), self.assertRaises(ValueError):
                review(None, [], launch=True, **wrong)
        with self.assertRaisesRegex(ValueError, "a launch takes no"):
            review(None, ["focus"], launch=True)

    def test_window_input_is_refused_outside_the_window_trial(self):
        for value in ("ask-every-time", dict(TRIAL_WINDOW), None):
            for at in (0, 1, 2):
                with self.subTest(window_input=value, at=at):
                    self.exchange(dict(window_input=value), at=at)
        with self.assertRaisesRegex(ValueError, "no actions or relay"):
            review(None, ["focus"], window=True)
        with self.assertRaisesRegex(ValueError, "no actions or relay"):
            review(None, [], relay=True, window=True)

    def test_relay_requires_the_pinned_host(self):
        with self.assertRaisesRegex(ValueError, "no stop confirmation"):
            self.exchange(relay=True, disconnect=True)
        for restart in (False, True):
            self.exchange(restart=restart, relay=True)
            self.exchange(dict(source={"ssh_host_sha256": [3] * 32}), restart, relay=True)
            self.exchange(dict(source={"principal": 42, "namespace": 3, "audience": 42}), restart, relay=True)

    def test_restart_requires_fresh_admission_for_unchanged_policy(self):
        self.exchange(restart=True)
        for change in (dict(attempt=2), dict(stage="enroll"), dict(receipt=[3] * 16),
                       dict(catalog=2), dict(inspection=3), dict(expires=int(time.time()) + 120)):
            with self.subTest(change=change):
                self.exchange(change, restart=True)

    def test_owner_verifies_each_frame_before_replying(self):
        self.exchange()
        for change in (dict(key="other"), dict(commands=["focus", "extra"]),
                       dict(inspection=3), dict(catalog=4), dict(stage="admit"),
                       dict(expires=1), dict(lease=20000), dict(receipt=16),
                       dict(receipt=[1] * 16), dict(principal={"device": 42}),
                       dict(source={"ssh_host_sha256": [3] * 32}), dict(session=9),
                       dict(source={"principal": 42, "namespace": 2, "audience": 42}),
                       dict(source={"principal": 42, "namespace": 3, "audience": 3}),
                       dict(source={"principal": 43, "namespace": 3, "audience": 42}),
                       dict(profile="Operator"), dict(desktop="Personal"),
                       dict(consent="AlwaysAllowWhileUnlocked"), dict(capture=True),
                       dict(epoch=1), dict(credential=True), dict(attempt=1)):
            with self.subTest(change=change):
                self.exchange(change)
