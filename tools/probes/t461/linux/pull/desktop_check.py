"""Validate only the combined guest observations, never physical acceptance."""
import argparse
from pathlib import Path
import re
from intake_shape import intake_samples


def require(test, reason):
    if not test:
        raise ValueError(reason)


def application_loans(active, focused=False):
    """Track each whole client log. A release identifies the SDK, not the PID."""
    streams = {}  # (client, release suffix, launch index) -> next frame
    pending = {}
    retries = {}
    accepted = set()
    phase = "start"
    cancelled = 0
    final = False
    for line in active.splitlines():
        if line == "desktop sample=cold-ready":
            phase = "initial"
        elif line.startswith("desktop pressure warm applied "):
            phase = "held"
        elif line == "desktop sample=warm-ready":
            phase = "recovered"
        if line == "desktop sample=final":
            final = True
        if line.startswith("COLOUR pull version=19 "):
            streams["COLOUR", " slot=1", len(streams)] = 1
        if line in ("COLOUR opt_in version=19", "DEMO opt_in version=19"):
            streams[line.split()[0], "", len(streams)] = 1
        row = re.fullmatch(r"(COLOUR|DEMO) (frame|outcome|released) frame=(\d+)( .+)", line)
        if not row:
            continue
        client, event, number, detail = row.groups()
        n = int(number)
        key = client, n
        if event == "frame":
            require(key not in pending, f"overlapping {key}")
            require(re.fullmatch(r" configure=\d+ width=\d+ height=\d+ (colour|marks)=\d+", detail),
                    f"malformed frame {key}")
            owners = [s for s, want in streams.items() if s[0] == client and want == n]
            require(owners, f"no released predecessor {key}")
            pending[key] = (owners, detail, phase, None)
        elif event == "outcome":
            require(key in pending and pending[key][-1] is None, f"unexpected outcome {key}")
            pending[key] = (*pending[key][:3], detail)
        else:
            slot = " slot=1" if detail.startswith(" slot=") else ""
            require(detail == f"{slot} generation={n}", f"release identity {key}")
            require(key in pending, f"unexpected release {key}")
            eligible, offered, when, result = pending.pop(key)
            owners = [s for s in eligible if s[1] == slot]
            require(len(owners) == 1, f"ambiguous or stale release {key}")
            owner = owners[0]
            cancellation = " result=Superseded" if slot else " result=Cancelled"
            require(result in (" result=Accepted", cancellation), f"missing outcome {key}")
            streams[owner] += 1
            retries.pop(owner, None)
            if result == cancellation:
                cancelled += 1
                if not final:
                    retries[owner] = n + 1
            elif when == phase and (n == 1 or not offered.endswith("=0")):
                accepted.add((owner[2], phase, offered.split()[-1]))
    require([(label, slot) for label, slot, _ in streams] ==
            [("COLOUR", " slot=1"), ("COLOUR", ""), ("DEMO", ""), ("COLOUR", " slot=1")],
            "client launch order")
    require(not pending, f"unsettled frames {pending}")
    require(not retries, f"missing retry settlement {retries}")
    print("Client cancellations with release", cancelled)
    for i, kind in enumerate(["colour", "colour", "marks", "colour"]):
        phase = "initial" if i < 3 else "recovered"
        for value in (0, 1):
            require((i, phase, f"{kind}={value}") in accepted, f"client {i} missing {kind}={value}")
    require((2, "recovered", "marks=2") in accepted, "Focus after pressure")
    if focused:
        require((0, "recovered", "colour=2") in accepted, "missing first C colour change")
    return cancelled


def members(section, tick, prefix, extra=False):
    require(section.count(f"desktop sample={tick}\n") == 1, tick)
    block = section.split(f"desktop sample={tick}\n", 1)[-1].split("desktop sample=", 1)[0]
    found = re.findall(r"^desktop member=(\S+) pid=(\d+) exe=(\S+)$", block, re.M)
    clients = {}
    for leaf, name in (("owner/session", "sophia"), ("owner/session", "hagia"),
                       ("shell/p1", "lom"), ("shell/p2", "bemenu-sophia"),
                       ("native/p1", "sophia-colour-c"), ("native/p2", "sophia-colour-rs"),
                       ("native/p3", "sophia-focus-demo")):
        pids = {pid for group, pid, exe in found if group == leaf and exe == prefix + name}
        require(pids, f"{tick} missing {leaf}/{name}")
        clients[name] = pids
    helpers = [(g, pid) for g, pid, exe in found if exe.endswith("/bin/sophia-intake")]
    if extra:
        more = {pid for group, pid, exe in found
                if group == "native/p4" and exe == prefix + "sophia-colour-c"}
        require(more and more.isdisjoint(clients["sophia-colour-c"]), "missing second C")
        clients["extra-c"] = more
    require(len(helpers) == 5 + extra and all(g == "owner/intake" for g, _ in helpers),
            f"{tick} helper placement {helpers}")
    clients["intake"] = {pid for _, pid in helpers}
    return clients


LIMITS = [
    "group=. memory=max swap=max tasks=5632",
    "group=owner memory=4294967296 swap=0 tasks=2048",
    "group=owner/session memory=3221225472 swap=0 tasks=1536",
    "group=owner/intake memory=1073741824 swap=0 tasks=512",
    "group=native memory=3221225472 swap=0 tasks=1536",
    "group=native/p64 memory=268435456 swap=0 tasks=24",
    "group=shell memory=1073741824 swap=0 tasks=512",
    "group=shell/p32 memory=134217728 swap=0 tasks=24",
    "group=app memory=max swap=max tasks=1536",
]


def ordinary(active):
    """One host application, started by Session, stays alone in the app group."""
    require(re.findall(r"^desktop limits (.+)$", active, re.M) == LIMITS, "group limits")
    require(active.splitlines().count(
        "sophia_session_app schema=1 status=started id=ordinary source=startup") == 1, "ordinary start")
    program = "/usr/bin/busybox"
    seen = {tuple(row for row in re.findall(r"^desktop member=(\S+) pid=(\d+) exe=(\S*)$", block, re.M)
                  if row[0] == "app" or row[2] == program)
            for block in active.split("desktop sample=")[1:]}
    require(len(seen) == 1, f"ordinary application changed {seen}")
    rows = seen.pop()
    require(len(rows) == 1 and rows[0][::2] == ("app", program), f"ordinary placement {rows}")
    print("Ordinary application stayed in app", rows[0][1])


def samples(log):
    rows = {}
    for line in log.splitlines():
        if not line.startswith("desktop tick="):
            continue
        values = dict(word.split("=") for word in line.split()[1:])
        key = values["tick"], values["group"]
        require(key not in rows, f"duplicate sample {key}")
        require(all(values[k] == "0" for k in ["swap", "oom", "oom_kill", "max"]),
                f"hard limit or swap {key}")
        rows[key] = values
    return rows


def pressure(log, phase, target, rows):
    before, rest = log.split(f"desktop pressure {phase} applied {target}\n")
    held, recovered = rest.split(f"desktop pressure {phase} lifted\n")
    boot = phase == "boot"
    tag = "boot-recovered" if boot else phase + "-ready"
    recovery, result = recovered.split(f"desktop sample={tag}\n")
    message = "native launch refused: pixel admission suspended by memory pressure"
    require(held.count("sophia_pixel_admission role=native " + message) == int(not boot),
            f"{phase} admission refusal")
    actions = re.findall(r"sophia_session_app schema=2 status=failed source=action "
                         rf"transaction=(\d+) reason=spawn error={message}", held)
    require(len(actions) == int(not boot), f"{phase} refusal transaction")
    for role in ["native", "shell"]:
        prefix = f"sophia_pixel_pressure role={role} state="
        until = held.split("desktop boot handshake observed" if boot else message)[0]
        require(prefix + "critical" in until or (boot and prefix + "restricted" in until),
                f"{phase} {role} pressure")
        # Bootstrap may observe normal before Session has charged its working set.
        first = re.search(prefix + r"(restricted|critical) ", held)
        require(first and prefix + "normal" not in held[first.start():], f"{phase} premature normal")
        require(prefix + "normal" in recovery, f"{phase} {role} recovery")
    for group in ["session", "intake"]:
        path = f"owner/{group}"
        high = rows[phase + "-held", path]
        require(rows[tag, path]["limit"] == "max", "high left lowered")
        if group == target:
            require(0 < int(high["limit"]) * (.85 if boot else 1) <= int(high["bytes"]),
                    f"{phase} threshold")
            print(phase, path, high["bytes"], "bytes vs", high["limit"], "events", high["high"])
        else:
            require(high["limit"] == "max", "other group altered")
        if boot:
            continue
        healthy = [rows[f"{phase}-{i}", path] for i in range(1, 7)]
        maximum = (3072 if group == "session" else 1024) << 20
        require(all(r["limit"] == "max" and int(r["bytes"]) < maximum * .75
                    for r in healthy), "limit not restored")
        require(all(round(float(b["t"]) - float(a["t"]), 2) >= .25
                    for a, b in zip(healthy, healthy[1:])), "recovery sample cadence")
        require(len({r["high"] for r in healthy[-4:]}) == 1, "pressure continued")
    leaves = {"boot": ["shell/p1", "shell/p2"], "cold": ["native/p1"], "warm": ["native/p4"]}
    for leaf in leaves[phase]:
        require(rows[phase + "-held", leaf]["peak"] == "0", f"{phase} used {leaf}")
    if boot:
        require(held.count("desktop boot handshake observed") == 1, "no handshake")
        require("status=negotiated" not in held, "early negotiation")
        for role in ["bar", "application_launcher"]:
            require(re.search(rf"status=negotiated .*role={role} ", recovery + result),
                    f"{role} automatic start")
    return before, result


def refocus(active, prefix, final):
    # Derive p1's surface while it is the only native app. No positional
    # inference from later Colour records, since p4 prints the same label.
    live, end, _ = active.partition("sophia_window_allocation_publisher schema=1 status=stopped")
    require(end, "missing publisher stop boundary")
    first = live.split("COLOUR opt_in version=19")[0]
    surfaces = set(re.findall(r"sophia_live_session_present schema=4 status=retired "
                              r"transaction=\d+ surface=(\d+) source=\d+x\d+ kind=software", first))
    require(len(surfaces) == 1, "ambiguous first surface")
    surface = surfaces.pop()
    width, height = map(int, re.search(r"sophia_live_native_head schema=2 status=ready "
                                      r"output=1 .*?mode=(\d+)x(\d+) ", first).groups())
    before, after = live.split("desktop refocus first\n")
    require("opening=2" in before and before.count("COLOUR pull version=19 ") == 2, "p4 not ready")
    require(members(after, "refocused", prefix, extra=True) == final, "refocus lost client")
    geometry = (rf"sophia_live_compositor_chrome_frame .*?surface={surface} "
                r"x=(-?\d+) y=(-?\d+) width=(\d+) height=(\d+) focused=(true|false)")

    def visible(section, focused):
        rows = re.findall(geometry, section)
        require(rows and rows[-1][4] == focused, "missing p1 focus geometry")
        x, y, w, h = map(int, rows[-1][:4])
        print("p1", surface, x, y, w, h, focused)
        return max(x, 0) < min(x + w, width) and max(y, 0) < min(y + h, height)

    require(not visible(before.rsplit("COLOUR pull version=19 ", 1)[1], "false"), "p1 already visible")
    changed, _, _ = after.partition("desktop sample=refocused\n")
    require(re.search(rf"sophia_live_session_input_pipeline .*status=focus_applied .*surface={surface} ",
                      changed), "missing p1 focus application")
    command = re.search(r"COLOUR input serial=(\d+) lease=(\d+) colour=2\n", changed)
    require(command and visible(changed[:command.start()], "true"), "no visible p1 input")
    require(re.search(rf"COLOUR focus serial=\d+ lease={command[2]} ", changed[:command.start()]),
            "p1 focus lease")
    update = changed[command.end():]
    receipt = re.search(r"COLOUR frame frame=(\d+) configure=\d+ width=\d+ height=\d+ colour=2\n"
                        r".*?COLOUR outcome frame=\1 result=Accepted\n"
                        r".*?COLOUR released frame=\1 slot=1 generation=\1\n", update, re.S)
    require(receipt, "no fresh C acceptance and return")
    require(re.search(rf"sophia_live_session_present schema=4 status=retired transaction=\d+ "
                      rf"surface={surface} source=\d+x\d+ kind=software ", update[receipt.end():]),
            "p1 missing software presentation")
    print("p1 changed to colour=2 and released before publisher stop", receipt[1])


STOP = "sophia_live_session_lifecycle schema=1 status=stopping_frontend"
EXIT = "sophia_shell_component schema=1 status=process_exited"
QUIET = "sophia_shell_components_shutdown schema=1 status=quiescent"


def shutdown(log):
    active, stop = log.split(STOP)
    rows = stop.splitlines()
    for line in rows:
        if re.search("failure|failed|disconnected|Error:|teardown orphan=", line):
            print("shutdown observation", line)
    require(log.splitlines().count(STOP) == 1, "stop boundary")
    require("process_exited" not in active, "premature shell exit")
    exits = [line for line in rows if "status=process_exited" in line and "sophia_shell_component " in line]
    expected = [f"{EXIT} slot={slot} connection_epoch={slot+1} exit=success" for slot in (0, 1)]
    require(sorted(exits) == expected, f"shell exits {exits!r}")
    require(rows.count(QUIET) == 1 and rows.index(exits[-1]) < rows.index(QUIET)
            and "desktop exit=0" in rows and rows.index(QUIET) < rows.index("desktop exit=0"),
            "shell exit order")
    require("teardown orphan=" not in log and rows.count("desktop subreaper children=none") == 1
            and "desktop drained" in rows and rows.index("desktop drained") < rows.index("desktop subreaper children=none"),
            "Session orphan or missing subreaper proof")
    return active, stop


def verify(folder, mode):
    verify_log(folder, mode, (folder/"console").read_text(errors="replace"))


def verify_log(folder, mode, log):
    require(not re.search("Kernel panic|init failed|panicked|BUG:|Oops:|out of memory", log, re.I),
            "guest fault")
    active, stop = shutdown(log)
    ordinary(active)
    rows = samples(log)
    target = "session" if mode == "focus" else mode.removeprefix("boot-")
    before, running = pressure(active, "warm", target, rows)
    startup, _ = pressure(before, "cold", target, rows)
    if mode.startswith("boot-"):
        pressure(startup, "boot", target, rows)
    require(active.count("native launch refused:") == 4, "additional refusal")
    require("status=desktop_ready" in startup and "sophia_live_wm_startup" in startup, "startup")
    helpers = [p for p in (folder/"closure").read_text().splitlines() if p.endswith("-sophia-intake")]
    require(len(helpers) == 1, "ambiguous intake")
    paths = set(re.findall(r"desktop member=\S+ pid=\d+ exe=(\S+/bin/sophia-intake)", active))
    require(paths == {helpers[0] + "/bin/sophia-intake"}, "wrong helper")
    intake_samples(active, helpers[0] + "/bin/sophia-intake", mode == "focus")
    ident = re.search(r"^release_id=(niltempus-[0-9a-f]{20})$", (folder/"manifest").read_text(), re.M)
    prefix = f"/opt/sophia-niltempus-desktop/releases/{ident[1]}/target/release/"
    first = members(active, "warm-before", prefix)
    for tick in ["warm-held", "warm-ready"]:
        require(members(active, tick, prefix) == first, f"replacement at {tick}")
    final = members(active, "final", prefix, extra=True)
    require(all(pids <= final[k] for k, pids in first.items()), "original client lost")
    application_loans(active, mode == "focus")
    if mode == "focus":
        refocus(active, prefix, final)
    for epoch, role in [(1, "bar"), (2, "application_launcher")]:
        require(re.search(rf"status=negotiated .*role={role} connection_epoch={epoch} .*revision=19 gpu_mode=denied", before), role)
        accepted = f"sophia_panel_trial schema=1 status=accepted connection_epoch={epoch} "
        require(before.count(accepted) >= 2 and accepted in running, f"{role} progress")
        for part in [before, running]:
            completed = set(re.findall(r"sophia_shell_native_completion schema=1 output=1 native_owner=1 native_frame=(\d+) ", part))
            candidates = {g for g, n in re.findall(
                rf"sophia_shell_native_binding schema=1 connection_epoch={epoch} .*?candidate_generation=(\d+) native_owner=1 native_frame=(\d+) ", part)
                if n in completed}
            require(len(candidates) >= 2, f"{role} changed presentation")
    for i, part in enumerate([before, running], 1):
        require(f"status=open_presented output=1 opening={i}" in part, "menu presentation")
    require("desktop exit=0\ndesktop drained" in stop and "status=clean app_groups=0" in stop,
            "session teardown")
    print("Combined frames and Session drain verified", mode)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("log", type=Path)
    parser.add_argument("mode", choices=["focus", "session", "intake", "boot-session", "boot-intake"])
    args = parser.parse_args()
    try:
        verify(args.log, args.mode)
    except (ValueError, KeyError, TypeError) as exc:
        raise SystemExit(f"unverified: {exc}")
