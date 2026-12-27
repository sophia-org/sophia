#!/usr/bin/python3 -IS
"""Exercise installation inside a new device-hidden user and mount namespace."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import zipfile


def check():
    os.umask(0o022)
    kit = zipfile.ZipFile("/kit")
    spec = json.loads(kit.read("spec"))
    wm = Path(spec["wm"])
    wm.parent.mkdir(parents=True)
    shutil.copy("/policy", wm)
    if "agent" in spec:
        # Host root is unmapped here. Recreate the protected file as namespace root.
        agent = Path(spec["agent"])
        agent.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy("/agent", agent)
    key = Path("/dev/input/by-id/test-event-kbd")
    key.parent.mkdir(parents=True)
    key.symlink_to("/dev/null")
    import runpy
    installer = runpy.run_path("/install.py")
    install = installer["install"]
    greetd = spec.get("greetd") is True
    desktop = "entry" in spec
    root = installer["DESKTOP" if desktop else "GREETD" if greetd else "BASE"]
    service = installer["SERVICE"]
    try:
        install(kit, Path("/dev/null"))
        raise AssertionError("accepted a path outside the keyboard directory")
    except SystemExit as error:
        assert ("seat" if greetd else "keyboard") in str(error)
    assert not root.exists()
    selection_key = None if greetd else key
    if spec.get("hold_for_pause"):
        from unittest.mock import patch
        for bad in (dict(spec, attended=False), dict(spec, hold_for_pause="yes")):
            with patch.object(kit, "read", return_value=json.dumps(bad)):
                try:
                    install(kit, selection_key)
                    raise AssertionError("accepted an invalid takeover registration")
                except SystemExit as error:
                    assert "Takeover needs an attended check" in str(error)
            assert not root.exists()
    if "demo" in spec:
        from unittest.mock import patch
        for bad in (dict(commands=["focus-next"]), dict(inspection=True), dict(standing=True), dict(focus=True)):
            with patch.object(kit, "read", return_value=json.dumps(dict(spec, **bad))):
                try:
                    install(kit, selection_key)
                    raise AssertionError("accepted a wider demo registration")
                except SystemExit as error:
                    assert str(error) in ("Invalid demo scope", "Invalid focus agent scope")
            assert not root.exists()
    with contextlib.redirect_stdout(io.StringIO()) as output:
        install(kit, selection_key)
    print(output.getvalue(), end="")
    state = root / "state"
    if desktop:
        for name, path in (("installation", root), ("state", state)):
            info = path.stat()
            assert f"--{name} {info.st_dev}:{info.st_ino}" in output.getvalue().splitlines()
    if greetd:
        assert not service.exists() and not installer["LINK"].is_symlink()
        assert not (state / "keyboard").is_symlink()
        assert not Path("/etc/sv/greetd").exists()
        assert not Path("/etc/pam.d/greetd").exists()
        if desktop:
            assert not (root / "sessions").exists() and not (root / "config.toml").exists()
            assert (root / "core.kdl").read_bytes() == kit.read("core.kdl")
        else:
            import tomllib
            config = tomllib.loads((root / "config.toml").read_text())
            assert config["terminal"]["vt"] == 7
            assert config["default_session"]["user"] == "_greeter"
            command = config["default_session"]["command"].split()
            assert command[command.index("--sessions") + 1] == f"/usr/share/wayland-sessions:{root}/sessions"
            assert "--remember-user-session" not in command
            entry = (root / "sessions/sophia-assistant.desktop").read_text().splitlines()
            assert [line for line in entry if line.startswith("Exec=")] == [f"Exec={root}/manager"]
        for name in ("greetd", "manager"):
            assert (root / name).stat().st_mode & 0o7777 == 0o700
        assert subprocess.run([root / "manager", str(spec["uid"])], stdin=subprocess.DEVNULL).returncode == 1
    else:
        assert (installer["LINK"].resolve() == service and (service / "down").is_file())
        subprocess.run(["/bin/sh", "-n", service / "run"], check=True)
    for name in ("", "assistant", "policies", "receipts"):
        assert (state / name).stat().st_mode & 0o777 == 0o700
    assert (state / "assistant/identity").stat().st_mode & 0o777 == 0o600
    assert not (state / "started").exists()
    assert subprocess.run([root / "manager"], stdin=subprocess.DEVNULL).returncode == 1
    selection = json.loads((state / "selection").read_bytes())
    assert selection["commands"] == spec["commands"]
    assert selection["inspection"] == spec.get("inspection", False)
    assert selection["consent"] == ("AlwaysAllowWhileUnlocked" if spec.get("standing") else "AskEveryTime")
    assert selection.get("demo") == spec.get("demo")
    profile = json.loads((state / "profile").read_bytes())
    if "demo" in spec:
        assert profile["program"] == str(root / "sophia-assistant-demo")
        assert bytes(profile["sha256"]) == hashlib.sha256(kit.read("sophia-assistant-demo")).digest()
        assert profile["button_lease_ms"] == 10000
    assert profile["sha256"] == list(hashlib.sha256(Path(profile["program"]).read_bytes()).digest())
    if "agent" in spec:
        assert profile["program"] == spec["agent"]
        assert bytes(profile["sha256"]).hex() == spec["agent_digest"]
    if spec.get("focus"):
        assert selection["inspection"] and len(selection["commands"]) == 1
        program = "sophia-assistant-takeover" if spec.get("hold_for_pause") else "sophia-assistant-focus"
        assert profile["program"] == str(root / program)
        assert bytes(profile["sha256"]) == hashlib.sha256(kit.read(program)).digest()
        assert profile["button_lease_ms"] == 10000
        if spec.get("hold_for_pause"):
            assert spec["attended"] and "sophia-assistant-focus" not in kit.namelist()
    assert profile["args"][0] == ("--assistant-f9" if spec.get("attended") else "--assistant-scroll-lock")
    session_args = profile["args"][1:]
    if spec.get("attended"):
        assert desktop and spec["focus"] and spec["standing"]
        assert session_args.pop(0) == "--assistant-status"
        assert [a for a in session_args if a.startswith("--max-runtime")] == ["--max-runtime-ms=300000"]
    assert "--assistant-status" not in session_args
    if desktop:
        assert not any(a.startswith(("--session-start", "--session-app=", "--admit-xtest"))
                       for a in session_args)
        if not spec.get("attended"):
            assert not any(a.startswith("--max-runtime") for a in session_args)
        assert f"--config={root}/core.kdl" in profile["args"]
        assert "host-admin" not in (root / "desktop.kdl").read_text()
    env = dict(profile["environment"])
    env["USER"] = env["LOGNAME"] = profile["user"]
    subprocess.run([profile["session"], "session", "run", *session_args, "--validate-session-args"],
                   env=env, check=True)
    try:
        install(kit, selection_key)
        raise AssertionError("replaced installation")
    except SystemExit as error:
        assert "replace" in str(error)
    print("Verified inert installation, protected provisioning, profile, refusal outside the VT and no replacement")


if __name__ == "__main__":
    if len(sys.argv) == 1 and __file__ == "/check.py":
        check()
    else:
        package = Path(sys.argv[1]).resolve(strict=True)
        with zipfile.ZipFile(package) as kit:
            spec = json.loads(kit.read("spec"))
            wm = spec["wm"]
            assert kit.read("install.py") == Path(__file__).with_name("install.py").read_bytes()
        os.umask(0o022)
        subprocess.run(["/usr/bin/bwrap", "--die-with-parent", "--unshare-all", "--uid", "0", "--gid", "0",
                        "--ro-bind", "/usr", "/usr", "--symlink", "usr/lib", "/lib",
                        "--symlink", "usr/lib", "/lib64", "--symlink", "usr/bin", "/bin",
                        "--ro-bind", "/etc/passwd", "/etc/passwd", "--ro-bind", "/etc/group", "/etc/group",
                        "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/tmp", "--dir", "/opt",
                        "--dir", "/etc/sv", "--dir", "/var/service", "--ro-bind", wm, "/policy",
                        *(["--ro-bind", spec["agent"], "/agent"] if "agent" in spec else []),
                        "--ro-bind", package, "/kit", "--ro-bind", __file__, "/check.py",
                        "--ro-bind", Path(__file__).with_name("install.py"), "/install.py", "--clearenv",
                        "/usr/bin/python3", "-IS", "/check.py"], check=True)
