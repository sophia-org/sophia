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
#[cfg(any(test, not(feature = "native-pixel-pull")))]
pub const REVIEWED: &[[u8; 32]] = &[
    // sophia-focus-demo
    [
        0x02, 0x24, 0x72, 0xe5, 0xf3, 0xb2, 0xdb, 0x54, 0x6b, 0xd6, 0xea, 0xd3, 0xaf, 0x92, 0x5d,
        0x27, 0x5b, 0x48, 0xf3, 0x8b, 0x98, 0x2c, 0xf6, 0x42, 0xc0, 0xfa, 0x07, 0xf6, 0x69, 0x54,
        0x4e, 0xa6,
    ],
    // sophia-colour-c
    [
        0x25, 0x4a, 0x24, 0x80, 0x97, 0x66, 0xd9, 0xab, 0x02, 0x32, 0xb7, 0x08, 0x2f, 0x12, 0x33,
        0x14, 0xfe, 0x81, 0xf5, 0x8d, 0xa9, 0x85, 0xfc, 0x94, 0x06, 0x90, 0xf8, 0x8f, 0x96, 0x88,
        0xf0, 0x66,
    ],
    // sophia-colour-rs
    [
        0x1c, 0xd7, 0x50, 0x89, 0x28, 0xdc, 0x12, 0x18, 0x25, 0xec, 0x17, 0x71, 0xb9, 0xa7, 0x67,
        0xb4, 0x64, 0x36, 0x29, 0xd3, 0x31, 0x30, 0xd9, 0x4c, 0x84, 0x23, 0xfd, 0x6d, 0xa5, 0xb9,
        0x85, 0x39,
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
    /// Only the release builder selects these three exact installed files.
    /// A missing review never admits binaries from the comparison release.
    pub(crate) fn for_session() -> Self {
        #[cfg(not(feature = "native-pixel-pull"))]
        return Self::new(REVIEWED);
        #[cfg(feature = "native-pixel-pull")]
        Self::pull_build([
            option_env!("SOPHIA_PULL_FOCUS_SHA256"),
            option_env!("SOPHIA_PULL_COLOUR_C_SHA256"),
            option_env!("SOPHIA_PULL_COLOUR_RS_SHA256"),
        ])
    }

    #[cfg(feature = "native-pixel-pull")]
    fn pull_build(entries: [Option<&str>; 3]) -> Self {
        let mut approved = [[0u8; 32]; 3];
        for (index, entry) in entries.into_iter().enumerate() {
            let Some(hex) = entry
                .filter(|hex| hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            else {
                return Self::new(&[]);
            };
            for (i, byte) in approved[index].iter_mut().enumerate() {
                *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("checked ASCII hex");
            }
            if approved[index] == [0; 32] || approved[..index].contains(&approved[index]) {
                return Self::new(&[]);
            }
        }
        Self::new(&approved)
    }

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
        !self.is_empty() && self.check(program, LARGEST_PROGRAM).unwrap_or(false)
    }

    // A separate list, size bound and cache for the private panel. This
    // check cannot add a program to application admission or vice versa.
    #[cfg(any(
        feature = "experimental-panel-default",
        all(
            feature = "experimental-panel-loan",
            target_pointer_width = "64",
            target_has_atomic = "64"
        )
    ))]
    pub(crate) fn panel(path: &Path, digest: [u8; 32]) -> bool {
        Self::new(&[digest]).check_panel(path)
    }

    #[cfg(any(
        feature = "experimental-panel-default",
        all(
            feature = "experimental-panel-loan",
            target_pointer_width = "64",
            target_has_atomic = "64"
        )
    ))]
    fn check_panel(&self, path: &Path) -> bool {
        const PANEL_LIMIT: u64 = 64 * 1024 * 1024;
        path.is_absolute()
            && path
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0 && m.len() > 0)
            && self.check(path, PANEL_LIMIT).unwrap_or(false)
    }

    fn check(&self, program: &Path, limit: u64) -> io::Result<bool> {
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
        if !found.is_file() || found.size() > limit {
            return Ok(false);
        }
        let version = Version::of(&found);
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        if read.get(program) == Some(&version) {
            return Ok(true);
        }
        let mut hash = Sha256::new();
        io::copy(&mut file.take(limit), &mut hash)?;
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
