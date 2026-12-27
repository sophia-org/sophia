#!/usr/bin/python3 -IS
"""Build an offline, one-shot login kit from the current Cargo slot as a normal user."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import pwd
import subprocess
import tempfile
import zipfile


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    parser.add_argument("--wm", required=True, type=Path)
    parser.add_argument("--profile", required=True, type=Path)
    parser.add_argument("--command", action="append", default=[])
    parser.add_argument("--inspection", action="store_true", help="request separate access to window inspection")
    parser.add_argument("--greetd", type=Path, help="patched 0.10.3 binary for the ordinary VT")
    parser.add_argument("--desktop-entry", type=Path, help="existing command bound into the desktop greetd build")
    parser.add_argument("--core", type=Path, help="reviewed core configuration for the desktop")
    client = parser.add_mutually_exclusive_group()
    client.add_argument("--focus-agent", action="store_true", help="bundle the focus agent for one command plus inspection")
    client.add_argument("--agent", type=Path, help="protected executable implementing the private Assistant protocol")
    client.add_argument("--demo", nargs=5, metavar=("RECIPE", "WIDTH", "HEIGHT", "X", "Y"),
                        help="bundle the demo agent for the six fixed steps in the one window of this recipe")
    parser.add_argument("--while-unlocked", action="store_true", help="request standing consent during local enrollment")
    parser.add_argument("--attended-check", action="store_true",
                        help="use plain F9 for the five-minute focus trial and record private approval stages")
    parser.add_argument("--hold-for-pause", action="store_true",
                        help="keep the attended focus grant open until local interruption or its lease ends")
    args = parser.parse_args()
    if args.hold_for_pause and not args.attended_check:
        parser.error("--hold-for-pause requires --attended-check")
    if args.attended_check and not (args.focus_agent and args.while_unlocked):
        parser.error("the attended check requires the focus agent and standing consent")
    if args.desktop_entry:
        if not args.greetd or not args.core or not args.desktop_entry.is_absolute():
            parser.error("desktop integration requires a patched greetd, a core configuration and an absolute entry")
    elif args.core or args.agent or args.focus_agent or args.demo or args.while_unlocked:
        parser.error("agent registration requires the desktop entry")
    if args.focus_agent and not args.inspection:
        parser.error("the focus agent requires explicit inspection approval")
    if args.inspection and not (args.agent or args.focus_agent):
        parser.error("inspection requires a registered agent")
    if args.demo:
        if args.command or args.inspection or args.while_unlocked:
            parser.error("the demo takes no commands, no inspection and no standing consent")
        width, height, x, y = map(int, args.demo[1:])
        if not (0 <= x < width and 0 <= y < height):
            parser.error("the demo's click must be inside its window")
    elif not args.command and not args.inspection:
        parser.error("select commands or inspection")
    if len(args.command) != 1 and not args.agent and not args.demo:
        parser.error("the built-in requester supports one command")
    if not os.getuid() or os.getuid() != os.geteuid():
        parser.error("prepare the kit as the intended login account")
    os.umask(0o077)
    src = Path(__file__).resolve().parent
    debug = Path(os.environ["CARGO_TARGET_DIR"]) / "debug"
    wm = args.wm.resolve(strict=True)
    user = pwd.getpwuid(os.getuid())
    for parent in [wm, *wm.parents]:
        if parent.stat().st_uid or parent.stat().st_mode & 0o022:
            parser.error("the WM and its ancestors must be protected")
    if (len(args.command) > 15 or len(set(args.command)) != len(args.command) or
            any(not c or len(c) > 124 or not c.isprintable() or not c.isascii() for c in args.command)):
        parser.error("expected up to 15 distinct printable command names")
    spec = dict(user=user.pw_name, uid=user.pw_uid, gid=user.pw_gid,
                commands=sorted(args.command), wm=str(wm),
                wm_digest=hashlib.sha256(wm.read_bytes()).hexdigest())
    if args.greetd:
        spec["greetd"] = True
    if args.desktop_entry:
        if str(args.desktop_entry).encode() not in args.greetd.read_bytes():
            parser.error("greetd build does not contain the requested desktop entry")
        spec.update(entry=str(args.desktop_entry), standing=args.while_unlocked)
        if args.focus_agent:
            spec.update(focus=True, inspection=True)
            if args.attended_check:
                spec["attended"] = True
            if args.hold_for_pause:
                spec["hold_for_pause"] = True
        if args.demo:
            spec["demo"] = dict(recipe=args.demo[0], size=[width, height], click=[x, y])
        if args.agent:
            agent = args.agent.resolve(strict=True)
            if not os.access(agent, os.X_OK) or not agent.is_file() or agent.stat().st_mode & 0o6000:
                parser.error("expected an executable without set-id bits")
            for parent in [agent, *agent.parents]:
                if parent.stat().st_uid or parent.stat().st_mode & 0o022:
                    parser.error("the agent and its ancestors must be protected")
            spec.update(agent=str(agent), inspection=args.inspection, agent_digest=hashlib.sha256(agent.read_bytes()).hexdigest())
    args.directory.mkdir()
    package = args.directory / "login.zip"
    with tempfile.TemporaryDirectory() as temp, zipfile.ZipFile(package, "x", zipfile.ZIP_DEFLATED, compresslevel=1) as out:
        obj = Path(temp) / "binary"
        subprocess.run(["cc", "-std=c11", "-O2", "-D_FORTIFY_SOURCE=3", "-fstack-protector-strong",
                        "-fPIE", "-pie", "-Wl,-z,relro,-z,now", "-Wall", "-Wextra", "-Werror",
                        *(["-DSOPHIA_GREETD"] if args.greetd else []),
                        *(["-DSOPHIA_DESKTOP"] if args.desktop_entry else []),
                        src / "login.c", "-lpam_misc", "-lpam", "-lelogind", "-o", obj], check=True)
        out.write(obj, "manager")
        if args.greetd:
            subprocess.run(["strip", "-o", obj, args.greetd], check=True)
            out.write(obj, "greetd")
        for name in ("sophia", "sophia-factotum", "sophia-factotum-pam", "sophia-assistant-login",
                     "sophia-assistant-action", "sophia-assistant-signer"):
            subprocess.run(["strip", "-o", obj, debug / name], check=True)
            out.write(obj, name)
        if args.focus_agent or args.demo:
            program = ("sophia-assistant-demo" if args.demo else
                       "sophia-assistant-takeover" if args.hold_for_pause else "sophia-assistant-focus")
            subprocess.run(["strip", "-o", obj, debug / "examples" / program], check=True)
            out.write(obj, program)
        if args.desktop_entry:
            out.write(args.core, "core.kdl")
        out.write(args.profile, "desktop.kdl")
        out.write(src / "install.py", "install.py")
        out.writestr("spec", json.dumps(spec))
    digest = hashlib.sha256(package.read_bytes()).hexdigest()
    entry = args.directory / "install"
    entry.write_text((src / "install").read_text().replace("KIT_SHA256", digest)
                     .replace("GREETD_KIT", str(bool(args.greetd))))
    entry.chmod(0o700)
    print(f"{digest}  {package}")


if __name__ == "__main__":
    main()
