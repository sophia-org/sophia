#!/usr/bin/env python3
"""Watch Sophia and run one permitted action over its 9P2000.L files.

    sophia_script.py watch [--events N]
    sophia_script.py list
    sophia_script.py run NAME [--owner policy|session]

Output is one JSON record per line. Exit status is 0 when the request settled,
1 when Sophia refused it, and 2 for a local, transport or uncertain failure.
"""

import argparse
import json
import os
import socket
import struct
import sys
import time

TLOPEN, TVERSION, TATTACH, TWALK, TREAD, TWRITE, TCLUNK = 12, 100, 104, 110, 116, 118, 120
RLERROR = 7
NOTAG, NOFID = 0xFFFF, 0xFFFFFFFF
EAGAIN, ESTALE = 11, 116
READ_ONLY, WRITE_ONLY = 0, 1
MESSAGE_BYTES = 64 * 1024
SNAPSHOT_BYTES = 1024 * 1024
EVENT_BYTES = 1024 * 1024
CATALOG_BYTES = 39432
RECORD_BYTES = 512
REPLY_SECONDS = 5
SNAPSHOT_SECONDS = 3
OBSERVE_SECONDS = 1
GAPS_WITHOUT_AN_EVENT = 5
ADMIN_API = b"v1 api admin read=api,info,commands,status write=ctl\n"
INSPECTION_API = b"""sophia_wm_inspection_v1
schema=1
authority=host_read_only
u64=decimal_json_string
snapshot_bytes=1048576
event_records=64
event_bytes=1048576
events=owner_reports_not_physical_completion
gap=ESTALE_resnapshot
"""
SUCCESSES = {"committed", "completed", "unchanged"}
REFUSED = {"rejected", "stale", "denied", "unavailable", "overloaded", "timed-out"}


class Failure(Exception):
    """A local, transport or protocol failure."""


class Refused(Exception):
    """Sophia answered, and the answer was no."""


class Lost(Exception):
    """Some events are gone. Only a new snapshot can resume the watch."""


class ServerError(Failure):
    def __init__(self, errno):
        super().__init__(f"server error {errno}")
        self.errno = errno


def emit(kind, **fields):
    print(json.dumps({"type": kind, **fields}, separators=(",", ":")), flush=True)


def text(value):
    return struct.pack("<H", len(value)) + value


class Client:
    """One 9P2000.L connection with one request outstanding at a time.

    It never reconnects: a lost connection may mean that access was revoked.
    """

    def __init__(self, path):
        self.next_fid = 1
        self.stream = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.stream.settimeout(REPLY_SECONDS)
        self.stream.connect(path)
        reply = self.call(TVERSION, struct.pack("<I", MESSAGE_BYTES) + text(b"9P2000.L"), NOTAG)
        (size, length) = struct.unpack_from("<IH", reply)
        if reply[6:] != b"9P2000.L" or length != 8 or not 1024 <= size <= MESSAGE_BYTES:
            raise Failure("unexpected 9P version reply")
        self.payload = size - 24
        self.call(TATTACH, struct.pack("<II", 0, NOFID) + text(b"") + text(b"") + struct.pack("<I", NOFID))

    def receive(self, count):
        data = b""
        while len(data) < count:
            part = self.stream.recv(count - len(data))
            if not part:
                raise Failure("connection closed")
            data += part
        return data

    def call(self, kind, body, tag=1):
        self.stream.sendall(struct.pack("<IBH", 7 + len(body), kind, tag) + body)
        (size, reply, reply_tag) = struct.unpack("<IBH", self.receive(7))
        if not 7 <= size <= MESSAGE_BYTES or reply_tag != tag:
            raise Failure("malformed 9P reply")
        data = self.receive(size - 7)
        if reply == RLERROR and len(data) == 4:
            raise ServerError(struct.unpack("<I", data)[0])
        if reply != kind + 1:
            raise Failure("unexpected 9P reply")
        return data

    def open(self, name, flags=READ_ONLY):
        fid = self.next_fid
        self.next_fid += 1
        self.call(TWALK, struct.pack("<IIH", 0, fid, 1) + text(name.encode()))
        try:
            self.call(TLOPEN, struct.pack("<II", fid, flags))
        except ServerError:
            self.close(fid)
            raise
        return fid

    def close(self, fid):
        self.call(TCLUNK, struct.pack("<I", fid))

    def read(self, fid, offset, wait=False):
        self.stream.settimeout(None if wait else REPLY_SECONDS)
        try:
            data = self.call(TREAD, struct.pack("<IQI", fid, offset, self.payload))
        finally:
            self.stream.settimeout(REPLY_SECONDS)
        if len(data) < 4 or struct.unpack_from("<I", data)[0] != len(data) - 4:
            raise Failure("malformed 9P read")
        return data[4:]

    def write(self, fid, data):
        reply = self.call(TWRITE, struct.pack("<IQI", fid, 0, len(data)) + data)
        if struct.unpack("<I", reply)[0] != len(data):
            raise Failure("short write")

    def file(self, name, limit):
        fid = self.open(name)
        try:
            data = b""
            while part := self.read(fid, len(data)):
                data += part
                if len(data) > limit:
                    raise Failure(f"{name} exceeds its bound")
            return data
        finally:
            self.close(fid)


def record(data):
    value = json.loads(data)
    if value.get("schema") != 1:
        raise Failure("unsupported inspection schema")
    return value


def fresh_snapshot(inspection):
    """Open a new snapshot. It can be briefly unavailable after a loss."""
    deadline = time.monotonic() + SNAPSHOT_SECONDS
    while True:
        try:
            return record(inspection.file("snapshot", SNAPSHOT_BYTES))
        except ServerError as error:
            if error.errno not in (EAGAIN, ESTALE) or time.monotonic() >= deadline:
                raise
        time.sleep(0.01)


def follow(inspection, snapshot):
    """Yield the events after a snapshot. ESTALE or Lost means some are gone."""
    events = inspection.open("events")
    try:
        offset = int(snapshot["event_offset"])
        sequence = int(snapshot["sequence"])
        pending = b""
        while True:
            data = inspection.read(events, offset, wait=True)
            if not data:
                raise Failure("event stream ended")
            offset += len(data)
            *lines, pending = (pending + data).split(b"\n")
            if len(pending) > EVENT_BYTES:
                raise Failure("event record exceeds its bound")
            for line in lines:
                event = record(line)
                if event["generation"] != snapshot["generation"]:
                    raise Failure("the inspected session was replaced")
                if event["loss_generation"] != snapshot["loss_generation"]:
                    raise Lost
                sequence += 1
                if int(event["sequence"]) != sequence:
                    raise Failure("event sequence is not contiguous")
                yield event
    finally:
        try:
            inspection.close(events)
        except (Failure, OSError):
            pass


def watch(inspection, limit):
    seen = gaps = 0
    generation = None
    while True:
        snapshot = fresh_snapshot(inspection)
        if generation not in (None, snapshot["generation"]):
            raise Failure("the inspected session was replaced")
        generation = snapshot["generation"]
        sequence = snapshot["sequence"]
        emit("snapshot", **snapshot)
        if limit == 0:
            return
        try:
            for event in follow(inspection, snapshot):
                sequence = event["sequence"]
                emit("event", **event)
                gaps = 0
                seen += 1
                if seen == limit:
                    return
        except (Lost, ServerError) as error:
            if isinstance(error, ServerError) and error.errno != ESTALE:
                raise
            gaps += 1
            if gaps > GAPS_WITHOUT_AN_EVENT:
                raise Failure("events keep getting lost") from error
        # Lost events cannot be recovered. Say so, then start from a new snapshot.
        emit("gap", last_sequence=sequence)


def fields(line, kind, count):
    """Split one `v1 KIND ...` record into its space-separated fields."""
    prefix = f"v1 {kind} ".encode()
    if len(line) > RECORD_BYTES or not line.startswith(prefix) or not line.endswith(b"\n"):
        raise Failure(f"malformed {kind} record")
    parts = line[len(prefix) : -1].decode().split(" ", count - 1)
    if len(parts) != count:
        raise Failure(f"malformed {kind} record")
    return parts


def counted(value):
    (length, separator, name) = value.partition(":")
    if not separator or length != str(len(name.encode())):
        raise Failure("malformed counted text")
    return name


def discover(control):
    """Read this connection's identity, deadline and permitted commands."""
    if control.file("api", RECORD_BYTES) != ADMIN_API:
        raise Failure("not a version 1 admin export")
    info = fields(control.file("info", RECORD_BYTES), "info", 6)
    lines = control.file("commands", CATALOG_BYTES).splitlines(keepends=True)
    (generation, count) = fields(lines[0] if lines else b"", "catalog", 2)
    commands = []
    for line in lines[1:]:
        (owner, name) = fields(line, "command", 2)
        commands.append((owner, counted(name)))
    if count != str(len(commands)):
        raise Failure("incomplete catalog")
    return info[2], int(info[3]) + int(info[4]), generation, commands


def settles(command, outcome):
    """Each owner reports its own kind of success."""
    (owner, name) = command
    if owner == "policy":
        return outcome == "committed"
    return outcome == "completed" or (name == "reload-profile" and outcome == "unchanged")


def invoke(control, ctl, connection, request, generation, command, milliseconds):
    """Submit one request and wait for its outcome. Never submit it again."""
    (owner, name) = command
    line = f"v1 invoke {connection} {request} {generation} {owner} {len(name.encode())}:{name}\n"
    identity = [connection, str(request), generation]
    try:
        control.write(ctl, line.encode())
    except ServerError as error:
        raise Refused(f"request not accepted: {error}") from error
    deadline = time.monotonic() + milliseconds / 1000
    while time.monotonic() < deadline:
        status = control.file("status", RECORD_BYTES)
        if status.startswith(b"v1 outcome "):
            (*found, outcome, detail) = fields(status, "outcome", 5)
            if found != identity:
                raise Failure("outcome belongs to another request")
            if outcome in SUCCESSES and not settles(command, outcome):
                raise Failure(f"{owner} cannot settle a command as {outcome}")
            if outcome not in SUCCESSES | REFUSED | {"indeterminate"}:
                raise Failure("unknown outcome")
            return outcome, counted(detail)
        if fields(status, "pending", 3) != identity:
            raise Failure("status belongs to another request")
        time.sleep(0.005)
    raise Failure("no outcome before the deadline")


def observe(inspection, before):
    """Report what differs now. Nothing here proves that the action caused it."""
    deadline = time.monotonic() + OBSERVE_SECONDS
    while True:
        after = fresh_snapshot(inspection)
        newer = after["sequence"] != before["sequence"]
        if newer or time.monotonic() >= deadline:
            break
        time.sleep(0.01)
    (old, new) = (before["snapshot"], after["snapshot"])
    emit(
        "observation",
        newer=newer,
        before_sequence=before["sequence"],
        after_sequence=after["sequence"],
        changed=sorted(key for key in new if new[key] != old.get(key)),
    )


def run(inspection, control, name, owner):
    before = fresh_snapshot(inspection)
    (connection, milliseconds, generation, commands) = discover(control)
    matches = [c for c in commands if c[1] == name and owner in (None, c[0])]
    if not matches:
        raise Refused("command is not offered")
    if len(matches) > 1:
        raise Failure("both owners offer this name; choose one with --owner")
    ctl = control.open("ctl", WRITE_ONLY)
    # From here the request may have run, so any failure leaves it uncertain.
    try:
        (outcome, detail) = invoke(control, ctl, connection, 1, generation, matches[0], milliseconds)
    except (Failure, OSError, ValueError, struct.error) as error:
        emit("uncertain", command=name, reason=str(error))
        return 2
    emit("outcome", command=name, outcome=outcome, detail=detail)
    if outcome in REFUSED:
        return 1
    if outcome not in SUCCESSES:
        return 2
    try:
        observe(inspection, before)
    except (Failure, OSError, ValueError, KeyError, struct.error) as error:
        # The outcome above stands. Only the look afterwards failed.
        emit("observation_unavailable", reason=str(error))
    return 0


def connect_inspection():
    inspection = connect("SOPHIA_WM_INSPECT_SOCKET", "inspection")
    if inspection.file("api", RECORD_BYTES) != INSPECTION_API:
        raise Failure("not a version 1 inspection export")
    return inspection


def connect(variable, permission):
    path = os.environ.get(variable)
    if not path:
        raise Failure(f"{variable} is not set; the session must grant {permission}")
    return Client(path)


def main():
    parser = argparse.ArgumentParser(description="Script Sophia over its 9P files.")
    commands = parser.add_subparsers(dest="action", required=True)
    watching = commands.add_parser("watch", help="print a snapshot, then events")
    watching.add_argument("--events", type=int, metavar="N", help="stop after N events")
    commands.add_parser("list", help="print the permitted commands")
    running = commands.add_parser("run", help="run one permitted command once")
    running.add_argument("name")
    running.add_argument("--owner", choices=("policy", "session"))
    options = parser.parse_args()
    try:
        if options.action == "list":
            for owner, name in discover(connect("SOPHIA_CONTROL_SOCKET", "control"))[3]:
                emit("command", owner=owner, name=name)
            return 0
        inspection = connect_inspection()
        if options.action == "watch":
            watch(inspection, options.events)
            return 0
        control = connect("SOPHIA_CONTROL_SOCKET", "control")
        return run(inspection, control, options.name, options.owner)
    except Refused as error:
        emit("refused", reason=str(error))
        return 1
    except (Failure, OSError, ValueError, KeyError, struct.error) as error:
        emit("failed", reason=str(error))
        return 2
    except KeyboardInterrupt:
        return 130


if __name__ == "__main__":
    sys.exit(main())
