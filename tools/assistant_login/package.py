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
    parser.add_argument("--command", required=True)
    parser.add_argument("--greetd", type=Path, help="patched 0.10.3 binary for the ordinary VT")
    args = parser.parse_args()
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
    if not args.command or not args.command.isprintable() or not args.command.isascii():
        parser.error("expected a single printable command name")
    spec = dict(user=user.pw_name, uid=user.pw_uid, gid=user.pw_gid,
                command=args.command, wm=str(wm),
                wm_digest=hashlib.sha256(wm.read_bytes()).hexdigest())
    if args.greetd:
        spec["greetd"] = True
    args.directory.mkdir()
    package = args.directory / "login.zip"
    with tempfile.TemporaryDirectory() as temp, zipfile.ZipFile(package, "x", zipfile.ZIP_DEFLATED, compresslevel=1) as out:
        obj = Path(temp) / "binary"
        subprocess.run(["cc", "-std=c11", "-O2", "-D_FORTIFY_SOURCE=3", "-fstack-protector-strong",
                        "-fPIE", "-pie", "-Wl,-z,relro,-z,now", "-Wall", "-Wextra", "-Werror",
                        *(["-DSOPHIA_GREETD"] if args.greetd else []),
                        src / "login.c", "-lpam_misc", "-lpam", "-lelogind", "-o", obj], check=True)
        out.write(obj, "manager")
        if args.greetd:
            subprocess.run(["strip", "-o", obj, args.greetd], check=True)
            out.write(obj, "greetd")
        for name in ("sophia", "sophia-factotum", "sophia-factotum-pam", "sophia-assistant-login",
                     "sophia-assistant-action", "sophia-assistant-signer"):
            subprocess.run(["strip", "-o", obj, debug / name], check=True)
            out.write(obj, name)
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
