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
/// Empty: no build is approved, so no application gets images. Each entry
/// needs the owner's approval of that build.
pub const REVIEWED: &[[u8; 32]] = &[];

/// Bounds the time that the first launch of a program takes to read it.
const LARGEST_PROGRAM: u64 = 16 * 1024 * 1024;

#[derive(Clone)]
pub struct ReviewedPrograms {
    reviewed: Arc<[[u8; 32]]>,
    /// Who else than root may own a program. Only tests name another user.
    owner: u32,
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
        Self::owned_by(0, reviewed)
    }

    fn owned_by(owner: u32, reviewed: &[[u8; 32]]) -> Self {
        Self {
            reviewed: reviewed.into(),
            owner,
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
            if ![0, self.owner].contains(&part.uid()) || part.mode() & 0o022 != 0 {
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
