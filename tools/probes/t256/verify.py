#!/usr/bin/env python3
"""Check the two t256 guest archives and their serial transcripts offline.

Accept only the fixture's single, uncompressed newc archive. Never extract or
execute guest files. The caller supplies trusted receipts for both boots.
"""
import argparse
import hashlib
import mmap
from pathlib import Path
import posixpath
import re
import stat
import sys


PROGRAMS = {
    "roles": {"sophia-metadata-broker", "lock-peer", "output-peer", "false"},
    "shell": {"sophia-intake"},
}
SESSION = {"shell": "owner", "roles": "usr/bin/session"}
CASES = {
    "shell": ["menu_input_while_the_panel_is_drawing"],
    "roles": [
        "direct_lock_replaces_the_revoked_renderer_and_retains_its_sealed_frame",
        "native_broker_proves_identity_disclosure_and_reaping",
        "native_wm_recovers_with_the_session_broker_connected",
        "native_proof_peer_uses_direct_output_and_owner_settlement",
    ],
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def records(data):
    """Yield names, modes and data offsets. Refuse a second archive or ambiguous path."""
    offset = 0
    while True:
        header = data[offset:offset + 110]
        require(re.fullmatch(rb"070701[0-9A-Fa-f]{104}", header), f"bad newc header at {offset}")
        fields = [int(header[i:i + 8], 16) for i in range(6, 110, 8)]
        mode, uid, gid, links = fields[1:5]
        size, length = fields[6], fields[11]
        offset += 110
        require(1 < length <= 4096 and offset + length <= len(data), "bad newc name length")
        raw = data[offset:offset + length]
        require(raw[-1] == 0 and raw.count(0) == 1, "bad newc name")
        name = raw[:-1].decode("ascii")
        start = (offset + length + 3) & ~3
        offset = (start + size + 3) & ~3
        require(offset <= len(data), f"truncated entry {name}")
        if name == "TRAILER!!!":
            require(size == 0 and not any(memoryview(data)[start:]), "data after newc trailer")
            return
        if name != ".":
            name = name.removeprefix("./")
            require(all(part not in ("", ".", "..") for part in name.split("/")), f"bad path {name}")
        require(uid == gid == 0 and (stat.S_ISDIR(mode) or links == 1),
                f"unexpected owner or link count at {name}")
        yield name, mode, start, size


def inspect_image(data, guest, session, clients):
    programs = {"init", SESSION[guest]} | {"usr/bin/" + name for name in PROGRAMS[guest]}
    require(not programs.intersection(clients) and "usr/bin/shell-test" not in clients,
            "client overlaps a fixture program")
    programs.update(clients)
    seen = set()
    directories = set()
    regular = {}
    links = {}
    lists = {}
    copies = set()
    for name, mode, start, size in records(data):
        require(name not in seen, f"duplicate entry {name}")
        seen.add(name)
        require(not re.search("bwrap|bubblewrap", name, re.I), f"unexpected wrapper path {name}")
        if stat.S_ISDIR(mode):
            require(size == 0, f"nonempty directory entry {name}")
            directories.add(name)
            continue
        if stat.S_ISLNK(mode):
            require(size <= 4096, f"oversized symlink {name}")
            target = data[start:start + size].decode("ascii")
            require(not re.search("bwrap|bubblewrap", target, re.I), f"wrapper link {name}")
            # A GCC output may refer to libgcc in a sibling store output.
            resolved = posixpath.normpath(posixpath.join(posixpath.dirname(name), target))
            fixed = {"lib": "usr/lib", "lib64": "usr/lib", "usr/lib64": "lib"}
            if name in fixed:
                require(target == fixed[name], f"bad link {name}")
            else:
                require(re.fullmatch(r"(?:\.\./\.\./[^/]+/lib/)?[^/]+", target)
                        and all(re.fullmatch(r"nix/store/[^/]+/lib/lib[^/]+", path)
                                for path in (name, resolved)), f"bad library link {name}")
            links[name] = resolved
            continue
        require(stat.S_ISREG(mode), f"unexpected file type {name}")
        require(not mode & 0o6022, f"unsafe file mode {name}")
        if name in programs:
            require(mode & 0o001 and data[start:start + 4] == b"\x7fELF", f"invalid program {name}")
        elif name.endswith((".sophia-elf", ".sophia-runtime")):
            require(size <= 65536, f"oversized package list {name}")
            lists[name] = data[start:start + size].decode("ascii").splitlines()
        elif guest == "shell" and (name == "usr/bin/shell-test" or
                                   re.fullmatch(r"nix/store/[^/]+/target/release/[^/]+", name)):
            copies.add(name)
        elif mode & 0o111:
            require(re.fullmatch(r"(?:usr/lib|nix/store/[^/]+/lib)/(?:lib|ld-)[^/]*\.so(?:\.[^/]+)?", name),
                    f"unexpected executable {name}")
        with memoryview(data)[start:start + size] as contents:
            regular[name] = digest(contents)
    require(all(str(Path(path).parent) in directories for path in seen), "missing or linked parent")
    require(programs <= regular.keys(), f"missing programs {sorted(programs - regular.keys())}")
    require(regular[SESSION[guest]] == session, f"{guest} Session differs from supplied build")
    for name, pin in clients.items():
        require(regular[name] == pin, f"client differs at {name}")
    for name in copies:
        require(regular[name] in clients.values(), f"package copy differs at {name}")
    for name, target in links.items():
        require(target in regular or target in directories, f"unresolved or indirect link {name}")
    subjects = set(clients)
    if guest == "roles":
        subjects = {"usr/bin/lock-peer", "usr/bin/output-peer", "usr/bin/sophia-metadata-broker"}
    if "usr/bin/shell-test" in copies:
        subjects.add("usr/bin/shell-test")
    suffix = ".sophia-elf" if guest == "roles" else ".sophia-runtime"
    expected = {name + suffix for name in subjects}
    require(lists.keys() == expected, f"{guest} package lists differ")
    for name, lines in lists.items():
        program = name.removesuffix(suffix)
        require(lines and lines[0] == "program " + regular[program], f"program digest mismatch {name}")
        kinds = []
        for line in lines[1:]:
            kind, expected_hash, path = line.split(" ")
            kinds.append(kind)
            require(path.startswith("/nix/store/"), f"invalid package target {path}")
            path = path[1:]
            require(regular.get(links.get(path, path)) == expected_hash, f"package target mismatch {path}")
        allowed = {"loader", "library"} if guest == "roles" else {"loader", "library", "font"}
        require(kinds.count("loader") == 1 and "library" in kinds and set(kinds) <= allowed,
                f"unexpected package inputs {name}")


def test_blocks(lines, cases):
    """The serial runner finishes each named test before it starts the next."""
    blocks = {}
    current = None
    for line in lines:
        if line.startswith("test "):
            start = re.fullmatch(r"test (\S+) \.\.\. (.*)", line)
            require(current is None and start, f"unexpected test start {line}")
            current = start[1].split("::")[-1]
            require(current not in blocks, f"duplicate test {current}")
            blocks[current] = []
            line = start[2]
        if line == "ok":
            require(current is not None, "extra test success")
            current = None
        elif current is not None:
            blocks[current].append(line)
    require(current is None and list(blocks) == cases, "missing test or changed selection")
    return blocks


def check_log(text, guest):
    lines = text.splitlines()
    cases = CASES[guest]
    require(not re.search(r"FAILED|panicked at|init failed|Kernel panic|SIGSEGV", text),
            f"{guest} failure in transcript")
    boot = [line for line in lines if line.startswith("launcher guest=")]
    require(len(boot) == 1 and re.fullmatch(r"launcher guest=\S+ uid=[1-9]\d* lock=\d+", boot[0]),
            f"{guest} needs one unprivileged boot")
    summaries = [line for line in lines if line.startswith("test result:")]
    require(len(summaries) == 1 and summaries[0].startswith(
        f"test result: ok. {len(cases)} passed; 0 failed; 0 ignored; 0 measured; "),
        f"{guest} incomplete tests")
    complete = "launcher guest complete owner=0 p1=empty p2=empty parent=empty"
    drains = [line for line in lines if line.startswith("pull-intake ")]
    require([line for line in lines if line.startswith("launcher guest complete")] == [complete]
            and len(drains) == 1 and drains[0].endswith(" final=empty"),
            f"{guest} teardown missing")
    begin = lines.index(boot[0])
    end = lines.index(summaries[0])
    require(begin < end < lines.index(drains[0]) < lines.index(complete), f"{guest} invalid order")
    require(sum(line.startswith("test ") for line in lines) == len(cases) + 1, "unexpected test count")
    blocks = test_blocks(lines[begin + 1:end], cases)
    if guest == "shell":
        tests = blocks["menu_input_while_the_panel_is_drawing"]
        pairs = [line for line in tests if line.startswith("paired menu=")]
        require(len(pairs) == 1, "expected one paired draw")
        pair = re.fullmatch(r"paired menu=([0-9a-f]{16}) edited=([0-9a-f]{16}) panel-frames=(\d+) readers=1",
                            pairs[0])
        require(pair and pair[1] != pair[2], "menu edit or reader missing")
        frames = [int(m[1]) for line in tests[:tests.index(pairs[0])]
                  if (m := re.fullmatch(r"native-bar generation=(\d+) bytes=\d+ prepared=1 presented=1", line))]
        require(len(frames) == int(pair[3]) >= 2 and frames == list(range(1, len(frames) + 1)),
                "panel generations differ from the reported count")
    else:
        tests = blocks["native_wm_recovers_with_the_session_broker_connected"]
        require(tests and tests[0] == "WM backend LinuxWmProbe", "missing direct WM")
        events = [line for line in tests if line.startswith(("WM frame ", "WM retiring "))]
        require(events == ["WM frame 1 2 done", "WM frame 1 3 done", "WM retiring 1",
                           "WM frame 2 2 done", "WM retiring 2"], "incomplete WM recovery")


def read_pins(path):
    pins = {}
    for line in path.read_text(encoding="ascii").splitlines():
        checksum, name = line.split("  ", 1)
        require(name not in pins and re.fullmatch("[a-f0-9]{64}", checksum),
                f"invalid receipt entry {name}")
        pins[name] = checksum
    return pins


def verify(directory, client_file):
    clients = {guest: {} for guest in CASES}
    for name, pin in read_pins(client_file).items():
        guest, path = name.split("/", 1)
        require(guest in clients and re.fullmatch(r"usr/bin/[a-zA-Z0-9_+-][a-zA-Z0-9_.+-]*", path),
                f"invalid client path {name}")
        clients[guest][path] = pin
    require(len(clients["roles"]) == 1 and len(clients["shell"]) == 2, "expected a WM and two shell clients")
    expected = {"portable/session"} | {f"{name}/{item}" for name in CASES for item in ("initrd", "compared.log")}
    pins = read_pins(directory / "receipt")
    require(pins.keys() == expected, "incomplete comparison receipt")
    session = pins["portable/session"]
    with (directory / "portable/session").open("rb") as stream:
        with mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as data:
            require(digest(data) == session, "Session build differs from receipt")
    for guest in CASES:
        image = f"{guest}/initrd"
        log = f"{guest}/compared.log"
        with (directory / image).open("rb") as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as data:
            require(digest(data) == pins[image], f"digest mismatch {image}")
            inspect_image(data, guest, session, clients[guest])
        transcript = (directory / log).read_bytes()
        require(digest(transcript) == pins[log], f"digest mismatch {log}")
        check_log(transcript.decode("utf-8"), guest)
    return session


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--clients", required=True, type=Path, help="reviewed SHA-256 list for the three clients")
    args = parser.parse_args()
    try:
        result = verify(args.directory, args.clients)
    except (OSError, ValueError) as error:
        sys.exit(f"Native role evidence refused: {error}")
    print(f"Verified shell and role guest images and transcripts for Session {result}")
