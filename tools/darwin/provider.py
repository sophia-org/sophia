"""Boot a prebuilt headless_provider on the full ARM64 development guest."""
import argparse
from contextlib import chdir
from pathlib import Path
import tempfile

from full_guest import FullGuest
import puredarwin


class Provider:
    def __init__(self, session):
        self.session = session

    def files(self):
        # The same executable runs the owner and its confined child.
        Path("unused").touch()
        return [(self.session, "rust-launch"), (self.session, "channel-probe"),
                ("unused", "probe.sb")]

    def check(self, log):
        expected = [b"PROVIDER admitted 2", b"PROVIDER retired 2",
                    b"PROVIDER admitted 3", b"PROVIDER retired 3"]
        records = [line for line in log.splitlines() if line.startswith(b"PROVIDER ")]
        if records != expected or b"cs_invalid_page" in log:
            raise ValueError(f"provider check failed {log[-1200:]!r}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("session", "kernel", "bundle"):
        parser.add_argument(name, type=lambda arg: Path(arg).resolve(strict=True))
    args = parser.parse_args()
    guest = FullGuest(args.bundle, args.kernel, puredarwin.verify, development_control=True)
    with tempfile.TemporaryDirectory() as tmp, chdir(tmp):
        puredarwin.boot(None, None, Provider(args.session), guest)
        print("PASS  PureDarwin confined provider login, retirement and replacement")


if __name__ == "__main__":
    main()
