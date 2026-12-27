//! Which installed programs may share images with Session. A launch gets them
//! for the file that it runs, never for a name or a path that anyone states.
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{File, Metadata};
use std::io::{self, Read as _};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// The SHA-256 of each reviewed build, wherever root has installed it.
///
/// Each entry needs the owner's approval of that build.
pub const REVIEWED: &[[u8; 32]] = &[
    // sophia-focus-demo
    [
        0xb3, 0x92, 0xcf, 0xd0, 0x5a, 0x2a, 0x5b, 0xc0, 0x7d, 0x11, 0x18, 0x98, 0x09, 0xb8, 0xab,
        0x05, 0x37, 0xd0, 0x05, 0x66, 0xcb, 0x28, 0x22, 0xbb, 0x49, 0x74, 0xee, 0xe8, 0x60, 0xfb,
        0x71, 0x55,
    ],
    // sophia-colour-c
    [
        0x04, 0x2e, 0x18, 0x7a, 0x69, 0x2a, 0xdb, 0x67, 0x7b, 0x3b, 0x50, 0xd4, 0x4b, 0x05, 0xcd,
        0x7a, 0x73, 0x02, 0x17, 0xfc, 0x80, 0xdd, 0xfd, 0x21, 0x0d, 0x01, 0xcb, 0x03, 0xac, 0x39,
        0xf4, 0x02,
    ],
    // sophia-colour-rs
    [
        0x17, 0x6b, 0x8c, 0x5f, 0x7c, 0x83, 0xbb, 0x8b, 0x55, 0x91, 0xf6, 0x00, 0xb0, 0xd6, 0xcd,
        0x35, 0xf8, 0xfb, 0xe7, 0xf2, 0xa6, 0xb9, 0xcf, 0x09, 0x30, 0x47, 0x8f, 0xf8, 0x67, 0xfd,
        0xf2, 0xcc,
    ],
];

/// Bounds the time that the first launch of a program takes to read it.
const LARGEST_PROGRAM: u64 = 16 * 1024 * 1024;

#[derive(Clone)]
pub struct ReviewedPrograms {
    reviewed: Arc<[[u8; 32]]>,
    /// Who may own a program: only root, except in tests.
    owners: [u32; 2],
    /// The reviewed files that were read, as they were then.
    read: Arc<Mutex<BTreeMap<PathBuf, Version>>>,
}

/// Changes whenever somebody writes or replaces the file.
#[derive(Clone, Copy, Eq, PartialEq)]
struct Version([i64; 5]);

impl Version {
    fn of(file: &Metadata) -> Self {
        let (device, inode) = (file.dev() as i64, file.ino() as i64);
        let (changed, nanoseconds) = (file.ctime(), file.ctime_nsec());
        Self([device, inode, file.size() as i64, changed, nanoseconds])
    }
}

impl ReviewedPrograms {
    pub fn new(reviewed: &[[u8; 32]]) -> Self {
        Self::owned_by([0, 0], reviewed)
    }

    pub(super) fn owned_by(owners: [u32; 2], reviewed: &[[u8; 32]]) -> Self {
        Self {
            reviewed: reviewed.into(),
            owners,
            read: Arc::default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.reviewed.is_empty()
    }

    /// Whether the file at this path is a reviewed build that only root can
    /// change. It reads the file once, until the file changes.
    pub fn allows(&self, program: &Path) -> bool {
        !self.is_empty() && self.check(program).unwrap_or(false)
    }

    fn check(&self, program: &Path) -> io::Result<bool> {
        // A link anywhere in the path could lead elsewhere later.
        if program.canonicalize()? != program {
            return Ok(false);
        }
        for part in program.ancestors() {
            let part = part.symlink_metadata()?;
            if !self.owners.contains(&part.uid()) || part.mode() & 0o022 != 0 {
                return Ok(false);
            }
        }
        let file = File::open(program)?;
        let found = file.metadata()?;
        if !found.is_file() || found.size() > LARGEST_PROGRAM {
            return Ok(false);
        }
        let version = Version::of(&found);
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        if read.get(program) == Some(&version) {
            return Ok(true);
        }
        let mut hash = Sha256::new();
        io::copy(&mut file.take(LARGEST_PROGRAM), &mut hash)?;
        let digest: [u8; 32] = hash.finalize().into();
        let same = Version::of(&program.symlink_metadata()?) == version;
        let allowed = same && self.reviewed.contains(&digest);
        if allowed {
            read.insert(program.to_owned(), version);
        }
        Ok(allowed)
    }
}

#[path = "../../tests/support/reviewed_programs.rs"]
mod tests;
