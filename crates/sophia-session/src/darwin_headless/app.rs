//! One fixed companion. Only the child knows how to interpret its keys.
//! The parent observes exact private pixels before and after reattachment.
use super::{Endpoint, require};
use crate::storage;
use sha2::{Digest, Sha256};
use sophia_9p::Errno;
use sophia_linux_peer::FRAME_BYTES;
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
};

pub(super) const DEFAULT: &str = "12+30=*7=/3=-21=";

/// The build pairs these two executables. Copy only the bytes we checked
/// into the endpoint we just created with mode 0700. Neither PATH nor a
/// client-supplied image can select the program. Like the rest of this
/// diagnostic, this assumes a trusted account and a trusted build.
pub(super) fn stage(endpoint: &Endpoint) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, open};
    let expected = option_env!("SOPHIA_DARWIN_APP_SHA256")
        .ok_or_else(|| io::Error::other("use tools/darwin/run session-app"))?;
    let path = std::env::current_exe()?.with_file_name("sophia-darwin-app");
    let source = File::from(open(
        path,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    )?);
    let metadata = source.metadata()?;
    const MAX: u64 = 16 * 1024 * 1024;
    require(
        metadata.is_file() && (1..=MAX).contains(&metadata.len()),
        "invalid companion file",
    )?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    source.take(MAX + 1).read_to_end(&mut bytes)?;
    require(
        bytes.len() as u64 == metadata.len() && format!("{:x}", Sha256::digest(&bytes)) == expected,
        "companion digest mismatch",
    )?;
    let mut staged = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o500)
        .open(format!("{}/app", endpoint.0))?;
    staged.write_all(&bytes)?;
    Ok(staged)
}

pub(super) struct Input {
    keys: Box<[u8]>,
    pub pending: bool,
}

impl Input {
    pub fn new(keys: &str) -> io::Result<Self> {
        require(
            storage::CASE == "ring"
                && (2..=64).contains(&keys.len())
                && keys.bytes().all(|b| b.is_ascii_graphic()),
            "expected 2 to 64 printable keys on the ring build",
        )?;
        Ok(Self {
            keys: keys.as_bytes().into(),
            pending: false,
        })
    }

    pub fn count(&self, phase: usize) -> usize {
        let first = self.keys.len().div_ceil(2);
        if phase == 0 {
            first
        } else {
            self.keys.len() - first
        }
    }

    // An explicit last-key flag tells the child when to reauthenticate.
    // The next event is unavailable until the matching offer is accepted.
    pub fn read(
        &mut self,
        phase: usize,
        completed: usize,
        offset: u64,
        count: u32,
    ) -> Result<Vec<u8>, Errno> {
        let step = completed
            .checked_sub(phase * self.count(0))
            .ok_or(Errno::EINVAL)?;
        if self.pending
            || phase > 1
            || step >= self.count(phase)
            || offset != step as u64
            || count != 2
        {
            return Err(Errno::EINVAL);
        }
        let key = *self.keys.get(completed).ok_or(Errno::EINVAL)?;
        self.pending = true;
        Ok(vec![key, u8::from(step + 1 == self.count(phase))])
    }
}

pub(super) struct Proof {
    expected: usize,
    all: Sha256,
    retained: Vec<[u8; 32]>,
}

impl Proof {
    pub fn new(input: &Input) -> Self {
        Self {
            expected: input.keys.len(),
            all: Sha256::new(),
            retained: Vec::with_capacity(2),
        }
    }

    pub fn record(&mut self, bytes: &[u8], last: bool) -> io::Result<()> {
        require(bytes.len() == FRAME_BYTES, "app frame extent")?;
        let hash: [u8; 32] = Sha256::digest(bytes).into();
        self.all.update(hash);
        if last {
            self.retained.push(hash);
        }
        Ok(())
    }

    pub fn finish(self, accepted: usize, images: &[storage::Frame], raw: bool) -> io::Result<()> {
        require(
            accepted == self.expected && self.retained.len() == 2,
            "app frame count",
        )?;
        for (frame, expected) in images.iter().zip(self.retained) {
            require(
                Sha256::digest(frame.bytes()).as_slice() == expected,
                "retained app bytes changed",
            )?;
        }
        if raw {
            return super::frames::write_images(images);
        }
        crate::report(format_args!(
            r#"{{"case":"app","accepted":{accepted},"discarded":3,"stale_denied":true,"bytes_per_frame":{FRAME_BYTES},"reset_denied":true,"revoked":true,"reaped":true,"sequence_sha256":"{:x}","sha256":["{:x}","{:x}"]}}"#,
            self.all.finalize(),
            Sha256::digest(images[0].bytes()),
            Sha256::digest(images[1].bytes())
        ))
    }
}
