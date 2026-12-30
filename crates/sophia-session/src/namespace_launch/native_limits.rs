//! The memory and task limits of each launched native program: one cgroup v2
//! leaf, `p1` to `pN` of a tree that was made for this Session before login.
//! A leaf serves one launch and is never used again. Session takes the limits
//! that it finds there and makes no group, so without an unused one a native
//! program does not start.
use super::{MAX_CLIENTS, NamespaceLaunchService};
use sophia_config::namespace_policy::NamespaceRecipeProfile;
use sophia_linux_peer::launch_limit::{LaunchLimit, Limits};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// Names the tree of the native programs, by its absolute path.
pub const NATIVE_CGROUP_ROOT_ENV: &str = "SOPHIA_NATIVE_CGROUP_ROOT";

/// What happens to a native recipe.
pub(super) enum NativeLaunches {
    /// Why none can start.
    Refused(String),
    Limited(NativeLimits),
    /// Only ordinary fixtures may omit a tree. The pull guest must
    /// exercise the same compulsory policy as an installed launch.
    #[cfg(all(test, not(t461_pull)))]
    Unlimited,
}

impl Default for NativeLaunches {
    fn default() -> Self {
        Self::Refused("Session set no limits".into())
    }
}

/// The leaves that this Session may still use.
#[derive(Debug)]
pub struct NativeLimits {
    root: PathBuf,
    parent: Limits,
    next: Mutex<u32>,
}

/// `max` is no limit, and is refused.
fn number(group: &Path, file: &str) -> io::Result<u64> {
    let path = group.join(file);
    let text = fs::read_to_string(&path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    text.trim()
        .parse()
        .map_err(|_| io::Error::other(format!("{}: no finite number", path.display())))
}

fn limits(group: &Path) -> io::Result<Limits> {
    Ok(Limits {
        memory: number(group, "memory.max")?,
        tasks: number(group, "pids.max")?
            .try_into()
            .map_err(io::Error::other)?,
    })
}

impl NativeLimits {
    /// The tree that this variable of Session names.
    pub fn from_environment(variable: &str) -> io::Result<Self> {
        let root = std::env::var_os(variable)
            .ok_or_else(|| io::Error::other(format!("{variable} is not set")))?;
        Self::open(root.into())
    }

    pub fn open(root: PathBuf) -> io::Result<Self> {
        let parent = limits(&root)?;
        super::pressure::initialize()?;
        limits(&root.join("p1"))?;
        Ok(Self {
            root,
            parent,
            next: Mutex::new(1),
        })
    }

    /// Passes over the leaves that an earlier Session used. An unused one
    /// that is not as it should be stops here: it is not passed over.
    pub(crate) fn reserve(&self) -> io::Result<LaunchLimit> {
        let mut next = self
            .next
            .lock()
            .map_err(|_| io::Error::other("leaf inventory"))?;
        let (name, leaf) = loop {
            let name = format!("p{next}");
            let leaf = self.root.join(&name);
            let peak = number(&leaf, "pids.peak").map_err(|error| {
                if error.kind() == io::ErrorKind::NotFound && !leaf.exists() {
                    io::Error::new(
                        error.kind(),
                        format!(
                            "launch inventory exhausted after {} single-use groups",
                            *next - 1
                        ),
                    )
                } else {
                    error
                }
            })?;
            if peak == 0 {
                break (name, leaf);
            }
            *next += 1;
        };
        let leaf_limits = limits(&leaf)?;
        let limit = match super::pressure::baseline(&self.root)? {
            Some(counters) => LaunchLimit::reserve_recovered(
                &self.root,
                &name,
                self.parent,
                leaf_limits,
                counters,
            )?,
            None => LaunchLimit::reserve(&self.root, &name, self.parent, leaf_limits)?,
        };
        *next += 1;
        Ok(limit)
    }
}

impl NamespaceLaunchService {
    /// Until this is called every native recipe is refused. An error is kept
    /// and told at each such launch. Other recipes start as before.
    #[must_use]
    pub fn limit_native(mut self, limits: io::Result<NativeLimits>) -> Self {
        self.native = match limits {
            Ok(limits) => NativeLaunches::Limited(limits),
            Err(error) => NativeLaunches::Refused(error.to_string()),
        };
        self
    }

    #[cfg(all(test, not(t461_pull)))]
    pub(crate) fn unlimited_native(mut self) -> Self {
        self.native = NativeLaunches::Unlimited;
        self
    }

    /// The leaf for this launch, unless the caller brought one.
    pub(super) fn native_limit(
        &self,
        profile: NamespaceRecipeProfile,
        limit: Option<LaunchLimit>,
    ) -> Result<Option<LaunchLimit>, String> {
        if profile != NamespaceRecipeProfile::Native {
            return Ok(limit);
        }
        super::pressure::check(super::pressure::Role::Native, super::pressure::NEW_LANE).map_err(
            |e| {
                crate::session_println!(
                    "sophia_pixel_admission role=native native launch refused: {e}"
                );
                format!("native launch refused: {e}")
            },
        )?;
        if limit.is_some() {
            return Ok(limit);
        }
        let refused = |why: &dyn std::fmt::Display| format!("native launch limits: {why}");
        match &self.native {
            NativeLaunches::Refused(why) => Err(refused(why)),
            // A launch that has no place must not use up a leaf.
            NativeLaunches::Limited(_) if self.occupied() >= MAX_CLIENTS => {
                Err("namespace client capacity exhausted".into())
            }
            NativeLaunches::Limited(limits) => limits.reserve().map(Some).map_err(|e| refused(&e)),
            #[cfg(all(test, not(t461_pull)))]
            NativeLaunches::Unlimited => Ok(None),
        }
    }
}

#[path = "../../tests/support/native_limits.rs"]
mod tests;
