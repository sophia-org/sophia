//! Leave the exact host socket reachable so admission is the boundary under test.
use std::{path::Path, process::Command};

pub fn client(executable: &Path, socket: &Path) -> Command {
    let mut root =
        sophia_linux_peer::namespace::Namespace::new("sophia-peer", Path::new("/")).unwrap();
    root.desktop().unwrap();
    for path in [Path::new("/usr"), executable, socket] {
        root.bind(path, path, false).unwrap();
    }
    let mut command = Command::new(executable);
    root.install(&mut command).unwrap();
    command
}
