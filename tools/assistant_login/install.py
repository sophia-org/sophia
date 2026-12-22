"""Install only from a verified kit, with the normal login and global PAM policy untouched."""
import hashlib
import json
import os
from pathlib import Path
import pwd
import secrets
import subprocess
import time

BASE = Path("/opt/sophia-assistant-trial")
SERVICE = Path("/etc/sv/sophia-assistant-trial")
LINK = Path("/var/service") / SERVICE.name
KEYBOARDS = Path("/dev/input/by-id")


def write(path, data, mode=0o600):
    with path.open("xb") as stream:
        stream.write(data)
        stream.flush()
        os.fchmod(stream.fileno(), mode)
        os.fsync(stream.fileno())


def install(kit, keyboard):
    os.umask(0o077)
    spec = json.loads(kit.read("spec"))
    pw = pwd.getpwnam(spec["user"])
    wm = Path(spec["wm"])
    if (os.getuid() or os.geteuid() or not pw.pw_uid or not pw.pw_gid
            or (spec["uid"], spec["gid"]) != (pw.pw_uid, pw.pw_gid)
            or wm.resolve(strict=True) != wm
            or any(p.stat().st_uid or p.stat().st_mode & 0o022 for p in (wm, *wm.parents))
            or hashlib.sha256(wm.read_bytes()).hexdigest() != spec["wm_digest"]):
        raise SystemExit("Account or WM changed, or installer is not root")
    if (keyboard.parent != KEYBOARDS or not keyboard.name.endswith("-event-kbd")
            or not keyboard.is_symlink() or not keyboard.is_char_device()):
        raise SystemExit("Select one existing keyboard by its exact by-id path")
    for directory in (BASE.parent, SERVICE.parent, LINK.parent.resolve(strict=True)):
        if directory.stat().st_uid or directory.stat().st_mode & 0o022:
            raise SystemExit("Unprotected installation directory")
    for path in (BASE, SERVICE, LINK, Path("/var/service/agetty-tty8")):
        if os.path.lexists(path):
            raise SystemExit(f"Refusing to replace {path}")
    BASE.mkdir()
    state = BASE / "state"
    state.mkdir()
    for directory in ("assistant", "policies", "receipts"):
        (state / directory).mkdir()
    for name in ("manager", "sophia-assistant-login", "sophia-assistant-signer"):
        write(BASE / name, kit.read(name), 0o700)
    for name in ("sophia", "sophia-assistant-action", "sophia-factotum", "sophia-factotum-pam"):
        write(BASE / name, kit.read(name), 0o755)
    write(BASE / "desktop.kdl", kit.read("desktop.kdl"), 0o644)
    write(state / "account", (pw.pw_name + "\n").encode())
    (state / "keyboard").symlink_to(keyboard)
    public = subprocess.check_output([BASE / "sophia-assistant-signer", "--provision"],
                                     env={}, cwd=state / "assistant", stdin=subprocess.DEVNULL,
                                     text=True, timeout=10).strip()
    if not public.startswith("ssh-ed25519 ") or "\n" in public:
        raise SystemExit("Provisioning failed")
    common = dict(version=1, owner=pw.pw_uid, authority=secrets.randbelow(2**64 - 1) + 1,
                  agent=1, principal=1, audience=2)
    selection = dict(common, key=public, expires_unix=int(time.time()) + 86400,
                     namespace=2, commands=[spec["command"]], consent="AskEveryTime", inspection=False)
    program = BASE / "sophia-assistant-action"
    env = dict(HOME=pw.pw_dir, PATH="/usr/bin:/bin", LANG="C.UTF-8",
               XDG_RUNTIME_DIR=f"/run/user/{pw.pw_uid}", SOPHIA_RUN_REAL_ATOMIC_SCANOUT_SMOKE="1")
    args = ["--assistant-scroll-lock", "--session-mode=normal", "--display=:89", "--native-scanout",
            "--input-seat=seat0", "--session-app=clock=/usr/bin/xclock", "--session-app=eyes=/usr/bin/xeyes",
            "--session-start=clock", "--session-start=eyes", f"--desktop-profile={BASE}/desktop.kdl",
            "--wm-interface=sophia_wm_v1", "--wm-transport=9p2000.L", f"--wm-process={wm}",
            f"--factotum-agent={BASE}/sophia-factotum", f"--factotum-pam-helper={BASE}/sophia-factotum-pam",
            "--max-runtime-ms=300000"]
    profile = dict(common, user=pw.pw_name, uid=pw.pw_uid, gid=pw.pw_gid, args=args,
                   session=str(BASE / "sophia"), program=str(program), environment=list(env.items()),
                   sha256=list(hashlib.sha256(program.read_bytes()).digest()), button_lease_ms=10000)
    write(state / "selection", json.dumps(selection).encode())
    write(state / "profile", json.dumps(profile).encode())
    BASE.chmod(0o755)
    SERVICE.mkdir()
    write(SERVICE / "down", b"")
    write(SERVICE / "run", b"""#!/bin/sh
exec /usr/bin/chpst -P /usr/bin/agetty --noissue --skip-login \\
    --login-program /opt/sophia-assistant-trial/manager tty8 38400 linux
""", 0o700)
    LINK.symlink_to(SERVICE)
    print("Installed the stopped tty8 trial. No change to tty7.")
