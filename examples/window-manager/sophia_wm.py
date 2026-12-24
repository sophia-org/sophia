#!/usr/bin/env python3
"""A small window manager for Sophia, using only the Python standard library.

THIS PROGRAM CANNOT SERVE AS THE WINDOW MANAGER OF A REAL SESSION. It omits
launch authentication, which a real session always requires: admission is
mandatory, not optional, and an attach without a verified afid is refused.
docs/factotum-launch-authentication.md describes it, and "Ownership and
negotiation" in docs/sophia-wm-files.md says how it applies to a WM. This
example expects a private test harness to supply an already admitted connection.

The program connects to the Unix socket named by SOPHIA_WM_9P_SOCKET, speaks
9P2000.L (docs/sophia-9p-profile.md) and uses the files described in
docs/sophia-wm-files.md, in the order given by its last section, "Writing a
client from these files". protocol/sophia-wm-files-v1.kdl defines every record.

    negotiate -> profile prepare/activate -> configure -> serve requests

Each output shows its surfaces at the origin of its work area, at their current
size or smaller. It has no settings, so it reads only the identity at the start
of the staged policy file.
"""
import errno
import os
import re
import socket
import struct
import sys
import time
from typing import NamedTuple

REPLY_TIMEOUT = 10.0  # seconds, for everything except waiting for an event
SUBMIT_TIMEOUT = 10.0  # Session waits 12 seconds for each answer
MAX_OBJECT = 1 << 20

# 9P2000.L request types; each reply is its request + 1.
RLERROR, TLOPEN = 7, 12
TVERSION, TATTACH, TWALK, TREAD, TWRITE, TCLUNK = 100, 104, 110, 116, 118, 120
NOTAG, NOFID, NOUID = 0xFFFF, 0xFFFFFFFF, 0xFFFFFFFF
VERSION = b"9P2000.L"
ROOT, EVENTS, SUBMIT, ACK, SCRATCH = range(5)  # our fids

# Record kinds.
LIMITS, SNAPSHOT = 1, 2
NEGOTIATED, SUBMITTED, PREPARE, ACTIVATE, ROLLBACK = 16, 17, 18, 19, 20
CONFIGURATION_OUTCOME, CYCLE, PROJECTION_OUTCOME = 21, 22, 23
NEGOTIATE, PREPARED, ACTIVE, ROLLED_BACK, CONFIGURATION, PROJECTION = 256, 257, 258, 259, 260, 262
COMMITTED, STALE, INVALID, TIMED_OUT, DISCONNECTED = 1, 2, 3, 4, 5

# Capability bits.
MULTI_OUTPUT, CONFIGURE, PROFILE = 1 << 2, 1 << 6, 1 << 9
FOCUSABLE = 1 << 2  # in a surface's capability_bits

HEADER = "<IHHQQQ"
SECTION = "<HHIII"
# Snapshot sections we may be sent: kind -> (row size, most rows). Kinds from
# 0xFF00 need capabilities we never request, so they are refused.
SNAPSHOT_SECTIONS = {1: (56, 16), 2: (80, 1024), 3: (140, 256), 4: (12, 256)}
# Cycle causes possible with our capabilities: SceneChanged and Focus.
CAUSE_SIZE = {0: 0, 2: 8}


class Fail(Exception):
    """A protocol error; the text is the one-word reason we print."""


class Refused(Fail):
    """The server answered Rlerror, so the operation did not happen."""

    def __init__(self, operation, code):
        super().__init__(f"{operation}_{errno.errorcode.get(code, code)}".lower())
        self.code = code


class SessionEnded(Exception):
    """The session ended with none of our candidates unanswered."""


class Output(NamedTuple):
    id: int
    generation: int
    focus_index: int
    focus_generation: int
    x: int
    y: int
    width: int
    height: int
    work_x: int
    work_y: int
    work_width: int
    work_height: int


class Surface(NamedTuple):
    index: int
    generation: int
    state_generation: int
    output: int
    capabilities: int
    kind: int
    requested_state: int
    current_state: int
    transient_index: int
    transient_generation: int
    x: int
    y: int
    width: int
    height: int
    constraints: tuple = ()  # min, max and exact sizes


class Snapshot(NamedTuple):
    transaction: int
    scene: int
    active_output: int
    outputs: dict
    surfaces: list


class Cycle(NamedTuple):
    snapshot_transaction: int
    request_transaction: int
    request: int
    scene: int
    policy: int
    outputs: tuple


# ---- Records ---------------------------------------------------------------


def require(condition, reason):
    if not condition:
        raise Fail(reason)


def unpack(layout, data):
    require(len(data) == struct.calcsize(layout), "bad_length")
    return struct.unpack(layout, data)


def encode_record(kind, epoch, submission, body):
    return struct.pack(HEADER, 32 + len(body), 1, kind, epoch, submission, 0) + body


def decode_record(data):
    """Return (kind, epoch, submission, sequence, body) of one whole record."""
    total, version, kind, epoch, submission, sequence = unpack(HEADER, data[:32])
    require(total == len(data) <= MAX_OBJECT, "bad_length")
    require(version == 1, "bad_version")
    require(epoch != 0, "bad_epoch")
    return kind, epoch, submission, sequence, data[32:]


def decode_output(row):
    return Output(*unpack("<QQII8i", row))


def decode_surface(row):
    values = unpack("<IIQQHHHHII10i", row)
    return Surface(*values[:14], values[14:])


def decode_snapshot(body):
    transaction, scene, active, count, reserved = unpack("<QQQH6s", body[:32])
    require(transaction and scene and active and not any(reserved), "bad_snapshot")
    at, last, rows = 32, 0, {}
    for _ in range(count):
        kind, zero, number, length, tail = unpack(SECTION, body[at:at + 16])
        require(kind > last and kind in SNAPSHOT_SECTIONS, "bad_section")
        size, most = SNAPSHOT_SECTIONS[kind]
        require(zero == tail == 0 and 0 < number <= most and length == number * size, "bad_section")
        at, last = at + 16, kind
        require(at + length <= len(body), "bad_length")
        rows[kind] = [body[i:i + size] for i in range(at, at + length, size)]
        at += length
    require(at == len(body), "bad_length")
    outputs = [decode_output(row) for row in rows.get(1, [])]
    surfaces = [decode_surface(row) for row in rows.get(2, [])]
    by_id = {output.id: output for output in outputs}
    require(len(by_id) == len(outputs) and 0 not in by_id and active in by_id, "bad_output")
    require(all(o.generation and o.work_width > 0 and o.work_height > 0 for o in outputs), "bad_output")
    require(len({(s.index, s.generation) for s in surfaces}) == len(surfaces), "bad_surface")
    require(all(s.index != 0xFFFFFFFF and s.generation for s in surfaces), "bad_surface")
    return Snapshot(transaction, scene, active, by_id, surfaces)


def decode_cycle(body):
    *identity, cause, count, reserved = unpack("<QQQQQHHI", body[:48])
    require(all(identity) and reserved == 0 and 1 <= count <= 16, "bad_cycle")
    require(cause in CAUSE_SIZE, "bad_cause")
    end = 48 + 8 * count
    outputs = unpack(f"<{count}Q", body[48:end])
    require(0 not in outputs and len(set(outputs)) == count, "bad_cycle")
    require(len(body) == end + CAUSE_SIZE[cause], "bad_length")
    return Cycle(*identity, outputs)


# ---- Layout ----------------------------------------------------------------


def layout(snapshot, output_ids):
    """Return [(output id, focused surface or None, [(surface, x, y, w, h)])]."""
    result = []
    for output_id in output_ids:
        output = snapshot.outputs[output_id]
        mine = [s for s in snapshot.surfaces if (s.output or snapshot.active_output) == output_id]
        placed = []
        for s in mine:
            # Sizes must be nonempty: a surface without one gets the work area.
            width = min(s.width, output.work_width) if s.width > 0 else output.work_width
            height = min(s.height, output.work_height) if s.height > 0 else output.work_height
            placed.append((s, output.work_x, output.work_y, width, height))
        focus = None
        # Focus on a surface that cannot take it would make the projection invalid.
        if output_id == snapshot.active_output and mine and mine[-1].capabilities & FOCUSABLE:
            focus = mine[-1]
        result.append((output_id, focus, placed))
    return result


def encode_output_row(output_id, focus, placed):
    index, generation = (focus.index, focus.generation) if focus else (0, 0)
    return struct.pack("<QIIII", output_id, len(placed), index, generation, 0)


def encode_placement(surface, x, y, width, height):
    return struct.pack(
        "<IIQ10iHH", surface.index, surface.generation, surface.state_generation,
        x, y, width, height, width, height,  # geometry, then the size to request
        0, 0, 0, 0, 1, 0)  # no crop, identity transform, default state


def encode_projection(transaction, cycle, snapshot):
    """Placements follow in the order of the output rows, bottom to top."""
    plan = layout(snapshot, cycle.outputs)
    sections = [(1, [encode_output_row(*entry) for entry in plan]),
                (2, [encode_placement(*p) for _, _, placed in plan for p in placed])]
    sections = [(kind, rows) for kind, rows in sections if rows]  # empty ones are illegal
    body = struct.pack("<QQQQH6x", transaction, cycle.request, snapshot.scene,
                       snapshot.active_output, len(sections))
    for kind, rows in sections:
        data = b"".join(rows)
        body += struct.pack(SECTION, kind, 0, len(rows), len(data), 0) + data
    return body


# ---- 9P2000.L --------------------------------------------------------------


def string(data):
    return struct.pack("<H", len(data)) + data


class NineP:
    """One request at a time: send it, then read its reply."""

    def __init__(self, sock):
        self.sock = sock
        self.msize = 65536
        reply = self.call("version", TVERSION, struct.pack("<I", self.msize) + string(VERSION), tag=NOTAG)
        msize, = unpack("<I", reply[:4])
        require(reply[4:] == string(VERSION), "bad_9p_version")
        require(512 <= msize <= self.msize, "bad_msize")
        self.msize = msize

    def receive(self, count, deadline):
        data = b""
        while len(data) < count:
            left = None if deadline is None else deadline - time.monotonic()
            if left is not None and left <= 0:
                raise Fail("timeout")
            self.sock.settimeout(left)
            part = self.sock.recv(count - len(data))
            if not part:
                raise Fail("truncated") if data else EOFError
            data += part
            deadline = deadline or time.monotonic() + REPLY_TIMEOUT
        return data

    def call(self, name, kind, body, tag=0, wait=False, idle=False):
        """Make one request.

        wait: the reply may take forever to start, but not to finish.
        idle: no candidate is unanswered, so the session may end here.
        """
        deadline = time.monotonic() + REPLY_TIMEOUT
        try:
            self.sock.settimeout(REPLY_TIMEOUT)
            self.sock.sendall(struct.pack("<IBH", 7 + len(body), kind, tag) + body)
            head = self.receive(7, None if wait else deadline)
            size, reply, reply_tag = struct.unpack("<IBH", head)
            require(7 <= size <= self.msize and reply_tag == tag, "bad_frame")
            data = b""
            if size > 7:
                try:
                    data = self.receive(size - 7, time.monotonic() + REPLY_TIMEOUT)
                except EOFError:
                    raise Fail("truncated") from None
            if reply == RLERROR:
                code, = unpack("<I", data)
                if idle and code == errno.ESTALE:
                    raise SessionEnded
                raise Refused(name, code)
        except (EOFError, BrokenPipeError, ConnectionResetError):
            raise (SessionEnded() if idle else Fail("disconnected")) from None
        except TimeoutError:
            raise Fail("timeout") from None
        require(reply == kind + 1, "bad_reply")
        return data

    def attach(self):
        # The names are claims Session compares with its policy; they grant nothing.
        reply = self.call("attach", TATTACH, struct.pack("<II", ROOT, NOFID)
                          + string(b"wm") + string(b"spatial-policy") + struct.pack("<I", NOUID))
        require(len(reply) == 13, "bad_length")

    def open(self, name, fid, flags):
        reply = self.call(f"walk_{name}", TWALK, struct.pack("<IIH", ROOT, fid, 1) + string(name.encode()))
        count, _ = unpack("<H13s", reply)
        require(count == 1, "bad_walk")
        try:
            reply = self.call(f"open_{name}", TLOPEN, struct.pack("<II", fid, flags))
        except Refused:
            self.clunk(fid)
            raise
        require(len(reply) == 17, "bad_length")

    def read(self, fid, offset, wait=False, idle=False):
        most = self.msize - 11
        reply = self.call("read", TREAD, struct.pack("<IQI", fid, offset, most), wait=wait, idle=idle)
        count, = unpack("<I", reply[:4])
        require(count == len(reply) - 4 <= most, "bad_length")
        return reply[4:]

    def read_file(self, name):
        """Open, read to the end and close one of the object files."""
        self.open(name, SCRATCH, os.O_RDONLY)
        data = b""
        while part := self.read(SCRATCH, len(data)):
            data += part
            require(len(data) <= MAX_OBJECT, "too_long")
        self.clunk(SCRATCH)
        return data

    def write(self, name, fid, offset, data, idle=False):
        reply = self.call(name, TWRITE, struct.pack("<IQI", fid, offset, len(data)) + data, idle=idle)
        count, = unpack("<I", reply)
        require(0 < count <= len(data), "bad_count")
        return count

    def clunk(self, fid):
        require(self.call("clunk", TCLUNK, struct.pack("<I", fid)) == b"", "bad_length")


# ---- The window manager ----------------------------------------------------


class WindowManager:
    def __init__(self, sock):
        self.files = NineP(sock)
        self.epoch = 0
        self.submission = 0  # our last submission ID
        self.transaction = 0  # our last domain transaction ID
        self.offset = 0  # bytes of the event journal read so far
        self.partial = b""  # the start of an incomplete event
        self.handled = self.acknowledged = 0  # event sequence numbers

    # Events

    def acknowledge(self, idle=False):
        if self.handled > self.acknowledged:
            record = struct.pack("<QQ", self.epoch, self.handled)
            require(self.files.write("ack", ACK, 0, record, idle) == 16, "bad_count")
            self.acknowledged = self.handled

    def next_event(self, idle=False):
        """Acknowledge the previous event, then wait for one: (kind, body)."""
        self.acknowledge(idle)
        while True:
            if len(self.partial) >= 32:
                total, = struct.unpack_from("<I", self.partial)
                require(32 <= total <= MAX_OBJECT, "bad_length")
                if len(self.partial) >= total:
                    break
            fresh = not self.partial
            part = self.files.read(EVENTS, self.offset, wait=fresh, idle=idle and fresh)
            require(part, "bad_event_read")  # a read at the end must block instead
            self.offset += len(part)
            self.partial += part
        record, self.partial = self.partial[:total], self.partial[total:]
        kind, epoch, submission, sequence, body = decode_record(record)
        require(epoch == self.epoch, "bad_epoch")
        require(submission == 0 and sequence > self.handled, "bad_sequence")
        self.handled = sequence
        return kind, body

    def expect(self, kind, idle=False):
        got, body = self.next_event(idle)
        if got == ROLLBACK and kind in (PREPARE, ACTIVATE, CONFIGURATION_OUTCOME):
            self.complete_profile(ROLLED_BACK, body)
            raise Fail("profile_rollback")
        require(got == kind, "unexpected_event")
        return body

    # Candidates

    def submit(self, kind, body):
        """Submit one candidate and wait until Session has custody of it.

        Only EAGAIN is retried, because it transferred nothing. If a reply is
        lost, the candidate's fate is unknown and we stop.
        """
        self.acknowledge()  # releases the previous candidate
        self.submission += 1
        record = encode_record(kind, self.epoch, self.submission, body)
        require(len(record) <= MAX_OBJECT, "too_long")
        deadline = time.monotonic() + SUBMIT_TIMEOUT
        files, sent = self.files, 0
        files.open("transaction", SCRATCH, os.O_RDWR)
        while sent < len(record):
            sent += files.write("transaction", SCRATCH, sent, record[sent:sent + files.msize - 23])
        control = struct.pack("<QQII", self.epoch, self.submission, len(record), 0)
        while True:
            try:
                require(files.write("submit", SUBMIT, 0, control) == 24, "submit_unknown")
                break
            except Refused as refusal:
                if refusal.code != errno.EAGAIN or time.monotonic() > deadline:
                    raise
                time.sleep(0.05)
        files.clunk(SCRATCH)
        accepted, accepted_kind, reserved = unpack("<QH6s", self.expect(SUBMITTED))
        require((accepted, accepted_kind) == (self.submission, kind) and not any(reserved), "bad_submitted")

    def next_transaction(self):
        self.transaction += 1
        return self.transaction

    # Start-up

    def start(self):
        files = self.files
        files.attach()
        api = files.read_file("api")
        require(api == b"sophia-wm-files version=1 output_transport=9p2000.L\n", "bad_api")
        kind, self.epoch, submission, sequence, body = decode_record(files.read_file("limits"))
        require(kind == LIMITS and submission == sequence == 0, "bad_limits")
        ceiling, *bounds, profile_required, reserved = unpack("<QIIHHIIHH", body)
        require(bounds == [MAX_OBJECT, MAX_OBJECT, 64, 32, 12000, 4000], "bad_limits")
        require(profile_required in (0, 1) and reserved == 0, "bad_limits")
        files.open("events", EVENTS, os.O_RDONLY)
        files.open("submit", SUBMIT, os.O_WRONLY)
        files.open("ack", ACK, os.O_WRONLY)

        required = CONFIGURE | (PROFILE if profile_required else 0)
        require(ceiling & required == required, "missing_capability")
        self.submit(NEGOTIATE, struct.pack("<QQ", required, MULTI_OUTPUT))
        selected, = unpack("<Q", self.expect(NEGOTIATED))
        require(selected & required == required and not selected & ~(required | MULTI_OUTPUT), "bad_selection")

        profile_generation = 1  # only reported, when there is no profile
        if profile_required:
            profile = self.expect(PREPARE, idle=True)
            self.check_policy_file(profile)
            self.complete_profile(PREPARED, profile)
            activated = self.expect(ACTIVATE)
            require(activated[8:] == profile[8:], "profile_mismatch")
            self.complete_profile(ACTIVE, activated)
            profile_generation, = struct.unpack_from("<Q", profile, 8)

        # Our own generation number, unrelated to the profile's.
        # No sections (so no actions), no decoration styles, zero widths and colours.
        transaction = self.next_transaction()
        body = struct.pack("<QQHHIIIIIQ", transaction, 1, *[0] * 8)
        self.submit(CONFIGURATION, body)
        got, generation, outcome, reserved = unpack("<QQH6s", self.expect(CONFIGURATION_OUTCOME))
        require((got, generation) == (transaction, 1) and not any(reserved), "bad_outcome")
        require(outcome == COMMITTED, "configuration_rejected")
        print(f"sophia_wm_example status=active generation={profile_generation}", file=sys.stderr, flush=True)

    @staticmethod
    def check_policy_file(command):
        """Compare the staged file's identity with a ProfilePrepare command.

        A real session always names the file. A test harness might not.
        """
        path = os.environ.get("SOPHIA_WM_POLICY_CANDIDATE")
        if not path:
            return
        with open(path, "rb") as file:
            found = re.match(rb'\s*schema 1\s+profile-generation (\d+)\s+profile-digest "([0-9a-fA-F]{64})"',
                             file.read(4096))
        require(found, "bad_policy_file")
        _, generation, digest = unpack("<QQ32s", command)
        require((int(found[1]), bytes.fromhex(found[2].decode())) == (generation, digest), "profile_mismatch")

    def complete_profile(self, kind, command):
        """Accept a profile step by echoing its transaction, generation, digest."""
        transaction, generation, digest = unpack("<QQ32s", command)
        require(transaction and generation and any(digest), "bad_profile")
        self.submit(kind, command + struct.pack("<H6x", 1))

    # Requests

    def serve(self):
        """Answer requests until the session ends."""
        while True:
            cycle = decode_cycle(self.expect(CYCLE, idle=True))
            snapshot = self.read_snapshot(cycle)
            transaction = self.next_transaction()
            self.submit(PROJECTION, encode_projection(transaction, cycle, snapshot))
            self.settle(cycle, transaction)

    def read_snapshot(self, cycle):
        """The snapshot this request names; it is kept until the request settles."""
        kind, epoch, submission, sequence, body = decode_record(self.files.read_file("snapshot"))
        require(kind == SNAPSHOT and epoch == self.epoch and submission == sequence == 0, "bad_snapshot")
        snapshot = decode_snapshot(body)
        require((snapshot.transaction, snapshot.scene) == (cycle.snapshot_transaction, cycle.scene), "wrong_snapshot")
        require(all(output in snapshot.outputs for output in cycle.outputs), "bad_cycle")
        return snapshot

    def settle(self, cycle, transaction):
        """Read, acknowledge and report the projection's outcome."""
        got, request, scene, outcome, operation, reserved = unpack("<QQQHHI", self.expect(PROJECTION_OUTCOME))
        require((got, request) == (transaction, cycle.request) and scene, "bad_outcome")
        require(COMMITTED <= outcome <= DISCONNECTED and operation == reserved == 0, "bad_outcome")
        # After a stale or timed-out projection the session sends another Cycle.
        # The other two failures are final for the connection.
        final = outcome in (INVALID, DISCONNECTED)
        try:
            self.acknowledge(idle=True)
            print(f"sophia_wm_example status=settled request={request} outcome={outcome}",
                  file=sys.stderr, flush=True)
        except SessionEnded:
            if not final:
                raise
        require(not final, "projection_invalid" if outcome == INVALID else "projection_disconnected")


def main():
    try:
        path = os.environ.get("SOPHIA_WM_9P_SOCKET")
        require(path, "no_endpoint")
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
            sock.settimeout(REPLY_TIMEOUT)
            sock.connect(path)
            wm = WindowManager(sock)
            wm.start()
            wm.serve()
    except SessionEnded:
        return 0
    except Fail as failure:
        reason = str(failure)
    except OSError:
        reason = "io_error"
    print(f"sophia_wm_example status=failed reason={reason}", file=sys.stderr, flush=True)
    return 1


if __name__ == "__main__":
    sys.exit(main())
