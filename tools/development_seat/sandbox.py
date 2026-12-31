"""Pure command construction for the one fixed development Session."""
import bootstrap


NAMESPACES = ("mnt", "pid", "ipc", "uts", "net", "user")


def environment(config, login):
    return {"PATH": "/usr/bin:/bin", "HOME": "/home/development", "PWD": "/home/development", "LANG": "C.UTF-8",
            "USER": config["user"], "LOGNAME": config["user"],
            "XDG_RUNTIME_DIR": f"/run/user/{config['uid']}",
            "XDG_SESSION_ID": login["session"], "XDG_SEAT": config["seat"],
            "XDG_SESSION_TYPE": "wayland", "LIBSEAT_BACKEND": "logind"}


def session_command(config):
    return [config["tools"]["sophia"]["path"], "session", "--native-scanout", "--no-input",
            f"--development-seat={config['seat']}", f"--max-runtime-ms={config['runtime_ms']}",
            f"--desktop-profile={config['profile']}"]


def command(config, run, login, inventory, admission_fd, *, nix_store):
    # Only the child that has dropped credentials gets the Session environment.
    # The guard enters the PID namespace before starting this fixed helper.
    card, render = inventory["nodes"]
    env = [f"{key}={value}" for key, value in environment(config, login).items()]
    return [config["tools"]["drop"]["path"], str(config["uid"]), str(config["gid"]),
            str(run), config["bundle"], card["node"], render["node"],
            "store" if nix_store else "no-store", *env,
            "--", *bootstrap.command(config, "audit", str(admission_fd))]
