"""Break one rule at a time in a disposable source copy. Each guest must fail.

usage: runtime_pressure_controls.py TREE NAME   (edits TREE, then run --pressed)
Apply the helper-death change first. Without it, the killed case itself fails.
"""
from pathlib import Path
import sys

RT = "crates/sophia-runtime/src/"
IN = "crates/sophia-linux-peer/src/resident_pixels/linux/intake.rs"
PULL = "tools/probes/t461/linux/pull/"
CONTROLS = {
    # name: (assertion that must fail, [(file, old, new)])
    "no-throttle": ("never throttled", [
        (PULL + "runtime_init.c", 'put("memory.high", "0")', 'put("memory.high", "max")')]),
    "refund-before-reap": ("refund before reap", [
        (RT + "window_image/disposal.rs", '.quarantine = Some(quarantine);', '.quarantine = None; drop(quarantine);'),
        # A killed helper is gone in about a millisecond. Let it live, so the
        # early refund stays visible and the check cannot pass by luck.
        (IN, "let _ = child.kill();", "")]),
    "source-resizable": ("left: Ok\\(\\(\\)\\)", [
        (IN, "let seals = libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_SEAL;",
         "let seals = if allocate { libc::F_SEAL_SHRINK | libc::F_SEAL_GROW } else { 0 } | libc::F_SEAL_SEAL;"),
        (PULL + "intake.c", "(seals & fixed) == fixed", "(seals & fixed & F_SEAL_SEAL)")]),
    "deadline-inclusive": ("Ok\\(Waiting\\)", [
        (RT + "private_transfer/pull.rs", "if now < pending.offer.deadline", "if now <= pending.offer.deadline")]),
    "late-copy-accepted": ("pressed wait expired|stalled lane.*Complete", [
        (PULL + "intake.c", "if (now() >= j->deadline) return LATE;", ""),
        (PULL + "intake.c", "r.completed >= j.deadline", "false"),
        (IN, "status == 1 || completed >= pending.deadline", "status == 1")]),
    "no-kill": ("kill waited out the throttle", [
        (IN, "let _ = child.kill();", "")]),
    "alias-refunded": ("pressed wait expired", [
        (RT + "private_transfer/queue.rs", "self.charge.take().unwrap().sent();", ""),
        # The writer's receipt no longer holds the real source charge.
        (RT + "private_transfer/queue.rs", "queue: queue.clone(),", "queue: Arc::new(Self { source: None, charge: None, pending: AtomicUsize::new(1) }),")]),
    "failed-lane-stays-open": ("Incomplete", [
        (RT + "private_transfer.rs", "        if result.is_err() {\n            self.close()\n        }\n", "")]),
    # The owner sleeps in recv until the helper reports its own lateness.
    "owner-blocks": ("Err. value: Deadline", [
        (IN, "libc::MSG_DONTWAIT | libc::MSG_TRUNC", "libc::MSG_TRUNC")]),
    "death-unseen": ("death did not wake", [
        (IN, "libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC", "libc::SOCK_DGRAM | libc::SOCK_CLOEXEC")]),
    "eof-before-report": ("Err\\(Link\\)", [
        (IN, "    let mut packet = [0_u64; 6];\n", "    let mut packet = [0_u64; 6];\n    let mut p = libc::pollfd { fd: socket.as_raw_fd(), events: libc::POLLRDHUP, revents: 0 };\n    if unsafe { libc::poll(&mut p, 1, 0) } == 1 { return Err(io::ErrorKind::UnexpectedEof.into()); }\n")]),
}

if __name__ == "__main__":
    if len(sys.argv) == 1:
        print(*CONTROLS)
        raise SystemExit
    root, (wanted, edits) = Path(sys.argv[1]), CONTROLS[sys.argv[2]]
    for name, old, new in edits:
        path = root / name
        text = path.read_text()
        if text.count(old) != 1:
            raise SystemExit(f"{name}: expected one {old!r}")
        path.write_text(text.replace(old, new))
    print(wanted)
