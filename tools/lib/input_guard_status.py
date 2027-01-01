"""Relay the emergency guard's status to the installed session wrapper.

The login opens the socket pair before dropping privilege. The guard keeps
the only writer. No device descriptor or key event crosses this channel.
"""

import os
from pathlib import Path
import re
import socket
import struct
import sys

READY = re.compile(
    rb"sophia_session_input_guard schema=2 status=ready source=udev seat=seat0 "
    rb"devices=([1-9][0-9]{0,9}) keyboards=([1-9][0-9]{0,9}) open_usec=[0-9]{1,20}\n"
)
ARMED = b"sophia_session_input_guard schema=1 status=armed\n"
TRIGGERED = b"sophia_session_input_guard schema=1 status=triggered\n"


def login_channel(sock):
    if (sock.family != socket.AF_UNIX or sock.type != socket.SOCK_STREAM
            or sock.getsockname() or sock.getpeername()):
        raise ValueError("expected a private login socket pair")
    credentials = sock.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize("iII"))
    pid, uid, gid = struct.unpack("iII", credentials)
    if pid <= 0 or uid != 0 or gid != 0:
        raise ValueError("expected the login manager as the original peer")


def relay(stream, armed, triggered, log):
    ready = stream.readline(256)
    match = READY.fullmatch(ready)
    if not match or int(match[2]) > int(match[1]):
        raise ValueError("guard did not open a keyboard on seat0")
    log.write(ready)
    if stream.readline(256) != ARMED:
        raise ValueError("guard did not arm")
    log.write(ARMED)
    log.flush()
    # A stale marker is a failure. Only the wrapper prepares these paths.
    with armed.open("xb") as marker:
        marker.write(b"armed\n")
    # EOF with no trigger is a failure even when the guard exited cleanly.
    if stream.readline(256) != TRIGGERED:
        raise ValueError("lost the independent input guard")
    with triggered.open("xb") as marker:
        marker.write(b"triggered\n")
    log.write(TRIGGERED)
    log.flush()


def main():
    os.umask(0o077)
    with socket.socket(fileno=9) as sock:
        login_channel(sock)
        with sock.makefile("rb") as stream:
            relay(stream, Path(sys.argv[1]), Path(sys.argv[2]), sys.stdout.buffer)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        sys.exit(f"Input guard status failed: {error}")
