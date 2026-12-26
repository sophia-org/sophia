//! Trusted, separately linked integer desk calculator. The launch channel
//! carries no keystrokes. Only an authenticated 9P root has a key file.
#![forbid(unsafe_code)]
mod calculator;
mod paint;
#[path = "../../../../crates/sophia-session/src/darwin_headless/wire.rs"]
mod wire;

use sophia_9p_client::pipeline::Reply;
use sophia_darwin_ring::{Writer, offset};
use sophia_launch_client::Client;
use std::{io, os::unix::net::UnixStream, time::Instant};
use wire::{TIMEOUT, error, require};

fn main() -> io::Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [child, path, mode] = &args[..] else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    require(
        child == "--child"
            && mode == "app"
            && std::env::var(sophia_runtime::LAUNCH_AUTH_FD_ENV).as_deref() == Ok("3")
            && sophia_linux_peer::DarwinProcess::open_descriptors()? == [0, 1, 2, 3],
        "expected supervised app launch",
    )?;
    let relay = sophia_runtime::inherited_launch_channel()?;
    let mut client =
        Client::over(UnixStream::connect(path)?, relay, wire::USER, wire::TREE).map_err(error)?;
    let mut calculator = calculator::Calculator::default();
    for phase in 0..2 {
        let mut auth = wire::authenticate(client)?;
        let status = wire::open(&mut auth, b"status", 0)?;
        let key = wire::open(&mut auth, b"key", 0)?;
        let pipe = &mut auth.role;
        let mut writer = Writer::new(phase)?;
        let mut step = 0;
        let early = pipe.read(status, offset(phase, 0), 64).map_err(error)?;
        require(
            matches!(pipe.wait(early, Instant::now() + TIMEOUT), Ok(Reply::Error(e)) if sophia_9p::Errno(e.0) == sophia_9p::Errno::EINVAL),
            "publication before key delivery",
        )?;
        loop {
            require(step < 32, "key bound")?;
            let end = Instant::now() + TIMEOUT;
            let tag = pipe.read(key, step as u64, 2).map_err(error)?;
            let Reply::Read(data) = pipe.wait(tag, end).map_err(error)? else {
                return Err(io::Error::other("key read"));
            };
            let [button, last @ 0..=1] = data[..] else {
                return Err(io::ErrorKind::InvalidData.into());
            };
            if step == 0 {
                // No duplicate or read-ahead, even across a reattachment.
                for offset in [0, 1] {
                    let tag = pipe.read(key, offset, 2).map_err(error)?;
                    require(
                        matches!(pipe.wait(tag, end), Ok(Reply::Error(e)) if sophia_9p::Errno(e.0) == sophia_9p::Errno::EINVAL),
                        "key duplicate or read ahead",
                    )?;
                }
            }
            calculator.press(button)?;
            writer.publish_into(step, |pixels| {
                paint::draw(pixels, calculator.display().as_bytes(), button);
                Ok(())
            })?;
            let stale = (phase == 1 && step == 0).then(|| offset(0, 0));
            wire::acknowledge(pipe, status, offset(phase, step), stale)?;
            writer.release(step)?;
            step += 1;
            if last == 1 {
                break;
            }
        }
        // A never-acknowledged offer must die with this attachment.
        writer.queue(step, &vec![0; sophia_linux_peer::FRAME_BYTES])?;
        if phase == 1 {
            return wire::withdrawn(pipe, status, false);
        }
        let tag = pipe.read(key, 0, 2).map_err(error)?;
        require(
            matches!(pipe.wait(tag, Instant::now() + TIMEOUT), Ok(Reply::Error(e)) if sophia_9p::Errno(e.0) == sophia_9p::Errno::EACCES),
            "key before reauthentication",
        )?;
        client = auth.reauthenticate().map_err(error)?;
    }
    Err(io::Error::other("missing withdrawal"))
}
