//! A separate process retains a read-only descriptor. The connected control
//! socket signals owner loss even on SIGKILL. Nothing wakes per publication.
use super::{LIVE, Recorder, SAVED, bad, high, snapshot, verify_file};
use crate::diagnostics::{boot_id, start_ticks, storage::Directory};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub(in crate::diagnostics) struct Witness {
    child: Child,
    control: UnixStream,
    backup: Option<(Directory, File)>,
}

impl Witness {
    pub(in crate::diagnostics) fn start(
        path: &Path,
        recorder: &Recorder,
        exe: &Path,
    ) -> io::Result<Self> {
        let run = Directory::open(path, false)?;
        let source = recorder.ring.reader()?;
        let (mut control, peer) = UnixStream::pair()?;
        control.set_read_timeout(Some(Duration::from_secs(3)))?;
        let mut child = Command::new(exe)
            .arg("_frame-witness")
            .current_dir(path)
            .env_clear()
            .process_group(0)
            .stdin(source.try_clone()?)
            .stdout(Stdio::from(std::os::fd::OwnedFd::from(peer)))
            .stderr(Stdio::null())
            .spawn()?;
        let mut ack = [0; 1];
        if control.read_exact(&mut ack).is_err() || ack != [1] {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("frame witness did not start"));
        }
        Ok(Self {
            child,
            control,
            backup: Some((run, source)),
        })
    }
}

impl Drop for Witness {
    fn drop(&mut self) {
        let _ = self.control.shutdown(std::net::Shutdown::Write);
        let end = Instant::now() + Duration::from_millis(500);
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) if status.success() => return,
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(5)),
                Ok(None) => {
                    // Even if storage is stalled, leave the witness to finish
                    // after owner exit. Do not kill a pending durable write.
                    tracing::warn!("frame witness still saving");
                    return;
                }
                _ => break,
            }
        }
        // A lost witness must not silently discard an orderly shutdown.
        // Never block TTY recovery on a file lock or a stalled disk.
        let Some((run, source)) = self.backup.take() else {
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let result = std::thread::Builder::new()
            .name("frame-salvage".into())
            .spawn(move || {
                let _ = tx.send(save(&run, &source, "fallback"));
            });
        if result.is_err()
            || !matches!(
                rx.recv_timeout(end.saturating_duration_since(Instant::now())),
                Ok(Ok(()))
            )
        {
            tracing::warn!("frame snapshot unconfirmed after witness loss");
        }
    }
}

fn save(run: &Directory, file: &File, status: &str) -> io::Result<()> {
    let bytes = snapshot(file)?;
    let _lock = run.lock()?;
    run.replace_bytes(SAVED, &bytes)?;
    let cpu = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
    run.replace(
        "flight.health",
        &format!(
            "schema=1 status={status} published={} retained={} cpu_ns={}\n",
            super::word(&bytes, 1),
            super::word(&bytes, 2),
            cpu.tv_sec * 1_000_000_000 + cpu.tv_nsec
        ),
    )
}

pub fn witness_main() -> io::Result<()> {
    use rustix::fs::{OFlags, fcntl_getfl};
    let file = File::from(sophia_linux_peer::duplicate_inherited_fd(0)?);
    verify_file(&file)?;
    if fcntl_getfl(&file)?.intersects(OFlags::WRONLY | OFlags::RDWR) || high(&file)? != 0 {
        return Err(bad());
    }
    let socket = sophia_linux_peer::duplicate_inherited_fd(1)?;
    if !File::from(socket.try_clone()?)
        .metadata()?
        .file_type()
        .is_socket()
    {
        return Err(bad());
    }
    let mut control = UnixStream::from(socket);
    control.peer_addr()?;
    rustix::thread::set_name(c"sophia-flight")?;
    let run = Directory::open(Path::new("."), false)?;
    let meta = file.metadata()?;
    let pid = std::process::id();
    {
        let _lock = run.lock()?;
        for name in [LIVE, SAVED, super::MARK, "flight.health"] {
            if !matches!(run.stat(name),Err(e) if e.kind()==io::ErrorKind::NotFound) {
                return Err(bad());
            }
        }
        run.replace(
            LIVE,
            &format!(
                "{} {pid} {} {} {}\n",
                boot_id()?,
                start_ticks(pid)?,
                meta.dev(),
                meta.ino()
            ),
        )?;
    }
    control.write_all(&[1])?;
    // EOF or a broken connection are both terminal.
    let _ = control.read(&mut [0]);
    save(&run, &file, "saved")
}
