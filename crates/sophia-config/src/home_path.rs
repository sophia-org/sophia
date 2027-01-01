//! Paths a shared profile can name without knowing who logs in.
use std::ffi::OsStr;
use std::io;
use std::path::{Component, Path, PathBuf};

/// The part after `~/`, when `path` is such a path and stays below it. `~name`
/// is not supported, and `..` could name a file outside the home directory.
fn below_home(path: &Path) -> Option<&Path> {
    path.strip_prefix("~").ok().filter(|rest| {
        rest.components().next().is_some()
            && rest
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
    })
}

pub fn is_home_relative(path: &Path) -> bool {
    below_home(path).is_some()
}

/// A profile may name an absolute path, or one below the user's home.
pub(crate) fn absolute_or_home(path: &Path) -> bool {
    path.is_absolute() || is_home_relative(path)
}

/// `~/` in front of `path` becomes the home directory of the user running this
/// process. Any other path is returned as it is.
pub fn expand_home(path: &Path) -> io::Result<PathBuf> {
    expand_from(path, std::env::var_os("HOME").as_deref())
}

pub(crate) fn expand_from(path: &Path, home: Option<&OsStr>) -> io::Result<PathBuf> {
    let Some(rest) = below_home(path) else {
        return Ok(path.to_path_buf());
    };
    home.map(Path::new)
        .filter(|home| home.is_absolute())
        .map(|home| home.join(rest))
        .ok_or_else(|| io::Error::other("no absolute home directory"))
}

#[cfg(test)]
#[path = "../tests/support/home_path.rs"]
mod tests;
