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
GREETD = Path("/opt/sophia-assistant-login")
DESKTOP = Path("/opt/sophia-assistant-desktop")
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
    greetd = spec.get("greetd") is True
    desktop = "entry" in spec
    base = DESKTOP if desktop else GREETD if greetd else BASE
    pw = pwd.getpwnam(spec["user"])
    wm = Path(spec["wm"])
    if (os.getuid() or os.geteuid() or not pw.pw_uid or not pw.pw_gid
            or (spec["uid"], spec["gid"]) != (pw.pw_uid, pw.pw_gid)
            or wm.resolve(strict=True) != wm
            or any(p.stat().st_uid or p.stat().st_mode & 0o022 for p in (wm, *wm.parents))
            or hashlib.sha256(wm.read_bytes()).hexdigest() != spec["wm_digest"]):
        raise SystemExit("Account or WM changed, or installer is not root")
    if spec.get("focus") and (not desktop or "agent" in spec or len(spec["commands"]) != 1
                              or spec.get("inspection") is not True):
        raise SystemExit("Invalid focus agent scope")
    if "demo" in spec and (not desktop or "agent" in spec or spec.get("focus") or spec["commands"]
                           or spec.get("inspection") or spec["standing"]):
        raise SystemExit("Invalid demo scope")
    if spec.get("attended") and not (spec.get("focus") and spec.get("standing")):
        raise SystemExit("Invalid attended check")
    if "hold_for_pause" in spec and (spec["hold_for_pause"] is not True or spec.get("attended") is not True):
        raise SystemExit("Takeover needs an attended check")
    if desktop:
        if not greetd or not Path(spec["entry"]).is_absolute():
            raise SystemExit("Incomplete desktop registration")
        if "agent" in spec:
            agent = Path(spec["agent"])
            if (agent.resolve(strict=True) != agent or not os.access(agent, os.X_OK)
                    or agent.stat().st_mode & 0o6000
                    or any(p.stat().st_uid or p.stat().st_mode & 0o022 for p in (agent, *agent.parents))
                    or hashlib.sha256(agent.read_bytes()).hexdigest() != spec["agent_digest"]):
                raise SystemExit("Agent registration changed")
    if greetd:
        if keyboard is not None:
            raise SystemExit("The greetd profile uses the authenticated seat")
    elif (keyboard is None or keyboard.parent != KEYBOARDS or not keyboard.name.endswith("-event-kbd")
            or not keyboard.is_symlink() or not keyboard.is_char_device()):
        raise SystemExit("Select one existing keyboard by its exact by-id path")
    parents = [base.parent]
    paths = [base]
    if not greetd:
        parents.extend([SERVICE.parent, LINK.parent.resolve(strict=True)])
        paths.extend([SERVICE, LINK, Path("/var/service/agetty-tty8")])
    for directory in parents:
        if directory.stat().st_uid or directory.stat().st_mode & 0o022:
            raise SystemExit("Unprotected installation directory")
    for path in paths:
        if os.path.lexists(path):
            raise SystemExit(f"Refusing to replace {path}")
    base.mkdir()
    state = base / "state"
    state.mkdir()
    if desktop:
        # Keep both identities even if provisioning later fails.
        for name, path in (("installation", base), ("state", state)):
            info = path.stat()
            print(f"--{name} {info.st_dev}:{info.st_ino}", flush=True)
    for directory in ("assistant", "policies", "receipts"):
        (state / directory).mkdir()
    for name in ("manager", "sophia-assistant-login", "sophia-assistant-signer"):
        write(base / name, kit.read(name), 0o700)
    for name in ("sophia", "sophia-assistant-action", "sophia-factotum", "sophia-factotum-pam"):
        write(base / name, kit.read(name), 0o755)
    write(base / "desktop.kdl", kit.read("desktop.kdl"), 0o644)
    write(state / "account", (pw.pw_name + "\n").encode())
    if not greetd:
        (state / "keyboard").symlink_to(keyboard)
    public = subprocess.check_output([base / "sophia-assistant-signer", "--provision"],
                                     env={}, cwd=state / "assistant", stdin=subprocess.DEVNULL,
                                     text=True, timeout=10).strip()
    if not public.startswith("ssh-ed25519 ") or "\n" in public:
        raise SystemExit("Provisioning failed")
    common = dict(version=1, owner=pw.pw_uid, authority=secrets.randbelow(2**64 - 1) + 1,
                  agent=1, principal=1, audience=2)
    selection = dict(common, key=public, expires_unix=int(time.time()) + 86400,
                     namespace=2, commands=spec["commands"], inspection=spec.get("inspection", False),
                     consent="AlwaysAllowWhileUnlocked" if desktop and spec["standing"] else "AskEveryTime")
    if "demo" in spec:
        selection["demo"] = spec["demo"]
    program = Path(spec["agent"]) if desktop and "agent" in spec else base / "sophia-assistant-action"
    if spec.get("focus") or "demo" in spec:
        program = base / ("sophia-assistant-demo" if "demo" in spec else
                          "sophia-assistant-takeover" if spec.get("hold_for_pause") else "sophia-assistant-focus")
        write(program, kit.read(program.name), 0o755)
    env = dict(HOME=pw.pw_dir, PATH="/usr/bin:/bin", LANG="C.UTF-8",
               XDG_RUNTIME_DIR=f"/run/user/{pw.pw_uid}", SOPHIA_RUN_REAL_ATOMIC_SCANOUT_SMOKE="1")
    request_key = "--assistant-f9" if spec.get("attended") else "--assistant-scroll-lock"
    args = [request_key, "--session-mode=normal", "--native-scanout",
            "--input-seat=seat0", f"--desktop-profile={base}/desktop.kdl",
            "--wm-interface=sophia_wm_v1", "--wm-transport=9p2000.L", f"--wm-process={wm}",
            f"--factotum-agent={base}/sophia-factotum", f"--factotum-pam-helper={base}/sophia-factotum-pam"]
    if desktop:
        write(base / "core.kdl", kit.read("core.kdl"), 0o644)
        if spec.get("attended"):
            args.insert(1, "--assistant-status")
            args.append("--max-runtime-ms=300000")
        args.extend(["--display=:77", f"--config={base}/core.kdl",
                     "--experimental-native-frame-transaction", "--experimental-native-frame-terminal-only",
                     "--experimental-native-frame-lean"])
    else:
        args.extend(["--display=:89", "--session-app=clock=/usr/bin/xclock", "--session-app=eyes=/usr/bin/xeyes",
                     "--session-start=clock", "--session-start=eyes", "--max-runtime-ms=300000"])
    profile = dict(common, user=pw.pw_name, uid=pw.pw_uid, gid=pw.pw_gid, args=args,
                   session=str(base / "sophia"), program=str(program), environment=list(env.items()),
                   sha256=list(hashlib.sha256(program.read_bytes()).digest()), button_lease_ms=10000)
    write(state / "selection", json.dumps(selection).encode())
    write(state / "profile", json.dumps(profile).encode())
    if greetd:
        write(base / "greetd", kit.read("greetd"), 0o700)
        if desktop:
            base.chmod(0o755)
            print("Staged the normal desktop integration. No service or login menu changed.")
            return
        sessions = base / "sessions"
        sessions.mkdir()
        write(sessions / "sophia-assistant.desktop", f"""[Desktop Entry]
Name=Sophia Assistant (protected trial)
Comment=One reviewed window manager command
Exec={base}/manager
Type=Application
DesktopNames=Sophia
""".encode(), 0o644)
        sessions.chmod(0o755)
        write(base / "config.toml", f"""[terminal]
vt = 7

[default_session]
command = "/usr/bin/tuigreet --time --remember --sessions /usr/share/wayland-sessions:{sessions} --xsessions /usr/share/xsessions"
user = "_greeter"
""".encode())
        base.chmod(0o755)
        print("Staged the protected greetd trial. The running service and login menu are unchanged.")
        return
    base.chmod(0o755)
    SERVICE.mkdir()
    write(SERVICE / "down", b"")
    write(SERVICE / "run", b"""#!/bin/sh
exec /usr/bin/chpst -P /usr/bin/agetty --noissue --skip-login \\
    --login-program /opt/sophia-assistant-trial/manager tty8 38400 linux
""", 0o700)
    LINK.symlink_to(SERVICE)
    print("Installed the stopped tty8 trial. No change to tty7.")
