//! Verify the experimental Procage path with Sophia's independent descriptor fixture.
#![forbid(unsafe_code)]

use procage::puredarwin::{channel_profile, spawn_program};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

fn trial(refuse: bool) -> io::Result<()> {
    let (mut auth, auth_child) = UnixStream::pair()?;
    let (mut role, role_child) = UnixStream::pair()?;
    for stream in [&auth, &role] {
        stream.set_read_timeout(Some(Duration::from_secs(8)))?;
    }
    let channels = [
        ("SOPHIA_LAUNCH_AUTH_FD", &auth_child),
        ("PROBE_ROLE_FD", &role_child),
    ];
    let program = Path::new("/channel-probe");
    let result = spawn_program(program, &channels);
    drop(auth_child);
    drop(role_child);
    if refuse {
        match result {
            Err(error) if error.kind() == io::ErrorKind::Unsupported => {}
            Err(error) => return Err(error),
            Ok(mut child) => {
                let _ = child.kill();
                child.wait()?;
                return Err(io::Error::other("unexpected launch on the pinned kernel"));
            }
        }
    } else {
        let mut child = result?;
        let exchange = (|| -> io::Result<()> {
            role.write_all(b"R")?;
            let mut reply = [0; 4];
            role.read_exact(&mut reply)?;
            if &reply != b"ROLE" {
                return Err(io::Error::other("wrong role reply"));
            }
            let mut ready = [0; 6];
            auth.read_exact(&mut ready)?;
            if &ready != b"READY\n" {
                return Err(io::Error::other("wrong authentication reply"));
            }
            auth.write_all(b"Q")
        })();
        if exchange.is_err() {
            let _ = child.kill();
        }
        let status = child.wait()?;
        exchange?;
        if !status.success() {
            return Err(io::Error::other(format!(
                "channel probe exited with {status}"
            )));
        }
    }
    for stream in [&mut auth, &mut role] {
        if stream.read(&mut [0])? != 0 {
            return Err(io::Error::other("expected end of stream"));
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    if channel_profile()?.as_bytes() != std::fs::read("/probe.sb")? {
        return Err(io::Error::other("guest and host profiles differ"));
    }
    match std::env::args().nth(1).as_deref() {
        Some("pinned") => {
            trial(true)?;
            println!("RUST program grant refused");
        }
        Some("development") => {
            trial(false)?;
            trial(false)?;
            println!("RUST private streams passed twice");
        }
        _ => return Err(io::Error::other("expected pinned or development")),
    }
    Ok(())
}
