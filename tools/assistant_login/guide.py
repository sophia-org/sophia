#!/usr/bin/python3 -IS
"""Follow the private status file of one attended Assistant login. Read-only.

This never activates a login, sends input or changes a file. Start it as the
login account once the Session has written its own status file, for example

    python3 -IS tools/assistant_login/guide.py --heads 2 /run/user/1000/sophia-assistant-PID.status

Add --finished to check the same file after logout without prompts or waiting.
Exit 0 means the recorded stages match. It does not show that anybody saw a
prompt, pressed Pause or watched focus move. The login account can edit the file.
"""
import argparse
import os
from pathlib import Path
import re
import stat
import time

SIZE = 8192
LOGIN = 330  # Session itself stops after five minutes.
# Outcomes which end the check. Report no other text from the file.
FAILURES = """HoldTooShort HoldTooLong HoldStale HoldExpired AuthorityUnavailable SeatChanged SessionStopping
RequestRejected InspectionUnavailable WindowUnavailable BeginRefused Refused Expired Cancelled InputInterrupted DisplayUnavailable
ClientCommandUnconfirmed ClientInspectionFailed ClientFocusUnconfirmed ClientExited Unavailable Limit""".split()
HOLD = "Hold plain F9. Release at the cue or after two seconds, whichever comes first."


class Stopped(Exception):
    pass


def steps(heads, *, hold_for_pause=False):
    """Each stage, what to do next and how long the next deadline allows. None keeps the deadline."""
    def review(tip):
        return [("Requested", None, 5), ("WaitingForOwner", None, None), ("ProofStarted", None, None),
                ("ReviewQueued", None, None), (f"ReviewPresented heads={heads}", tip, 35)]
    if hold_for_pause:
        ending = [
            ("Granted", None, 10),
            ("CommandReceived", "After one leftward focus move, press Pause once while the indicator "
                                "is still on every screen. Otherwise log out.", None),
            ("Withdrawn", None, 2),
            ("GrantEnded", "Grant stopped. Make no further request. Log out with Ctrl+Alt+Delete.", LOGIN),
        ]
    else:
        ending = [
            ("Granted", None, None), ("CommandReceived", None, None),
            ("GrantEnded", "Only if the indicator was on every screen and focus moved left exactly once, "
                           "press Pause once now. Otherwise log out.", 16),
            ("Withdrawn", "Withdrawal recorded. Make no further request. Log out with Ctrl+Alt+Delete.", LOGIN),
        ]
    return [
        ("Ready", "Wait for two columns with focus on the right. " + HOLD, LOGIN),
        *review("Only if every screen shows the expected key and scope, hold F12 for two seconds and release."),
        ("Enrolled", "Focus must still be on the right. Watch every screen for the indicator. " + HOLD, LOGIN),
        *review(None),
        ("Approved", None, None), ("IndicatorQueued", None, None),
        (f"IndicatorPresented heads={heads}", None, None),
        *ending,
        ("End", None, None),
    ]


def follow(read, heads, say=print, finished=False, clock=time.monotonic, sleep=time.sleep, *, hold_for_pause=False):
    """Accept only the exact sequence. Stop at the first other stage."""
    expected = steps(heads, hold_for_pause=hold_for_pause)
    known = {name.encode(): name for name in [step[0] for step in expected] + FAILURES}
    known.update({f"{kind} heads={n}".encode(): f"{kind} heads={n}"
                  for kind in ("ReviewPresented", "IndicatorPresented") for n in range(1, 10)})
    end = due = clock() + LOGIN
    index = size = 0
    last, tip, buffer = "startup", None, b""
    while True:
        chunk = read(SIZE + 1)
        if not finished and index < len(expected) and clock() >= due:
            raise Stopped(f"time limit after {last}")
        size += len(chunk)
        if size > SIZE:
            raise Stopped("status file is too long")
        if chunk:
            if not finished and size == len(chunk) and chunk.endswith((b"\nEnd\n", b"\nLimit\n")):
                raise Stopped("this login has already ended. Use --finished to check its record")
            *lines, buffer = (buffer + chunk).split(b"\n")
            for line in lines:
                if index == len(expected) or line != expected[index][0].encode():
                    raise Stopped(f"{known.get(line, 'unrecognized status')} after {last}")
                last, text, limit = expected[index]
                index += 1
                if limit is not None:
                    due = min(end, clock() + limit)
                # A client exit can reach the writer just after GrantEnded.
                tip = text and (clock() + (last == "GrantEnded"), text)
            continue
        if buffer and (finished or index == len(expected)):
            raise Stopped(f"incomplete record after {last}")
        if index == len(expected):
            return
        if finished:
            raise Stopped(f"record ends after {last}")
        # Prompt only once the reader has caught up with the desktop.
        if tip and not buffer and clock() >= tip[0]:
            say(tip[1])
            tip = None
        sleep(0.1)


def open_status(path):
    if not re.fullmatch(r"sophia-assistant-[0-9]+\.status", path.name):
        raise Stopped("expected a sophia-assistant-PID.status file")
    file = os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC), "rb", buffering=0)
    info = os.fstat(file.fileno())
    if (not stat.S_ISREG(info.st_mode) or stat.S_IMODE(info.st_mode) != 0o600 or info.st_nlink != 1
            or info.st_uid != os.geteuid()):
        file.close()
        raise Stopped("the status file is not private to this account")
    return file


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("status", type=Path)
    parser.add_argument("--heads", type=int, choices=range(1, 10), required=True, help="displays which must show each prompt")
    parser.add_argument("--finished", action="store_true", help="check a completed record without waiting")
    parser.add_argument("--hold-for-pause", action="store_true",
                        help="require withdrawal during the grant on the matching takeover kit")
    args = parser.parse_args()
    try:
        with open_status(args.status) as file:
            follow(file.read, args.heads, lambda text: print(text, flush=True), args.finished,
                   hold_for_pause=args.hold_for_pause)
    except (Stopped, OSError) as error:
        reason = error if isinstance(error, Stopped) else error.strerror
        advice = "" if args.finished else " Do not retry. Log out with Ctrl+Alt+Delete."
        raise SystemExit(f"STOP: {reason}.{advice}") from None
    print("Recorded stages match, including one withdrawal. Record what was seen on each screen separately.")


if __name__ == "__main__":
    main()
