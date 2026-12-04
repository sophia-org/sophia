"""Check the completed workload before accepting a QEMU Session profile."""
import json
from pathlib import Path
import sys

from log_transport import unpack


def verify(mode, exported):
    if mode == "1":
        prefix = "sophia_present_cpu_result "
        rows = [line[len(prefix):] for line in exported.splitlines() if line.startswith(prefix)]
        if len(rows) != 1 or json.loads(rows[0]).get("status") != "complete":
            raise ValueError("Session training workload did not complete")
        return
    if mode != "panel":
        raise ValueError("unknown Session training workload")

    _, session, _ = unpack(exported)
    lines = session.decode().splitlines()
    for receipt in (
        "sophia_live_session_lock schema=1 status=authenticator_ready",
        "sophia_live_wm schema=4 status=ready adapter=sophia_wm_fs_v1 socket=session_owned",
        "sophia_shell_component schema=1 status=negotiated slot=0 role=bar",
        "cpu_bar schema=1 source=owned_ring producer=cpu_shm fill=shade_mod128_a255",
        "panel_control_ring revision=10 active=true",
        "sophia_live_session_cleanup schema=1 status=clean",
    ):
        if not any(line.startswith(receipt) for line in lines):
            raise ValueError(f"missing panel training receipt: {receipt}")
    journal = [json.loads(line) for line in lines if line.startswith("{")]
    frames = json.loads(Path(__file__).with_name("panel_training.json").read_text())["frames"]
    terminals = [(r["candidate_generation"], r["outcome"]) for r in journal if r["event"] == "terminal"]
    ends = [r for r in journal if r["event"] == "end"]
    if (terminals != [(i, "presented") for i in range(1, frames + 1)]
            or len(ends) != 1
            or any(ends[0].get(k) != frames for k in ("completed", "offered"))
            or any(ends[0].get(k) != frames - 1 for k in ("explicit_retires_sent", "predecessor_releases_received"))):
        raise ValueError("authenticated panel training workload did not complete")


if __name__ == "__main__":
    verify(sys.argv[1], Path(sys.argv[2]).read_text())
