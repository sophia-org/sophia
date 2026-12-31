"""Disposable Linux root shared by the device-free development-seat checks."""
import os
from pathlib import Path


def namespace(*, root=False, mounts=False, cwd="/"):
    runner = Path(os.environ["SOPHIA_XTASK"])
    if not runner.is_absolute():
        raise ValueError("SOPHIA_XTASK must name an absolute path")
    argv = [str(runner), "namespace", "--tmpfs", "/", "--ro", "/usr", "/usr",
            "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib", "/lib64",
            "--symlink", "usr/bin", "/bin", "--dev", "/dev", "--proc", "/proc",
            "--chdir", cwd]
    if Path("/nix/store").is_dir():
        argv += ["--ro", "/nix/store", "/nix/store"]
    if root or mounts:
        argv += ["--map-root"]
    if mounts:
        argv += ["--allow-mount"]
    return argv
