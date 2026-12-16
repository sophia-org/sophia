//! Stage a signed SDK tree and verify it against its own contract before replacing a pin.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: u32,
    pub repository: String,
    pub revision: String,
    pub files: BTreeMap<String, String>,
}

/// Nested SDK checks honor Cargo's selected build directory. A contained
/// check must not fall back to writing into its read-only source checkout.
pub fn target_root(repo: &Path, configured: Option<&std::ffi::OsStr>) -> PathBuf {
    repo.join(
        configured
            .map(Path::new)
            .unwrap_or_else(|| Path::new("target")),
    )
}

pub struct Sdk {
    pub repository: &'static str,
    pub directory: &'static str,
    pub verify: fn(&Path, &Path) -> Result<String, String>,
}

impl Sdk {
    /// Replaces the vendored snapshot with the signed SDK `revision` from the
    /// local checkout `sdk`, offline: `git archive` into a scratch stage, the raw
    /// commit object beside it, the manifest from the shared Git inventory. The
    /// stage must pass the SDK verifier before it replaces anything, so a failure
    /// leaves the current pin untouched.
    pub fn vendor(&self, repo: &Path, arguments: &[String]) -> Result<Vec<String>, String> {
        let [sdk, revision] = arguments else {
            return Err(format!(
                "usage: cargo xtask vendor-{} SDK_CHECKOUT REVISION",
                self.directory
            ));
        };
        let sdk = Path::new(sdk);
        let git = |arguments: &[&str]| -> Result<Vec<u8>, String> {
            let output = std::process::Command::new("git")
                .arg("-C")
                .arg(sdk)
                .args(arguments)
                .output()
                .map_err(|error| format!("could not run git: {error}"))?;
            if output.status.success() {
                Ok(output.stdout)
            } else {
                Err(format!(
                    "git {arguments:?}: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ))
            }
        };
        let revision = String::from_utf8(git(&[
            "rev-parse",
            "--verify",
            &format!("{revision}^{{commit}}"),
        ])?)
        .map_err(|_| "non-UTF-8 revision".to_owned())?
        .trim()
        .to_owned();
        git(&["verify-commit", &revision])?;
        let stage = target_root(repo, std::env::var_os("CARGO_TARGET_DIR").as_deref())
            .join(format!("{}-stage-{}", self.directory, std::process::id()));
        let _ = std::fs::remove_dir_all(&stage);
        let result = (|| {
            let source = stage.join("source");
            std::fs::create_dir_all(&source)
                .map_err(|error| format!("could not create {}: {error}", source.display()))?;
            let archive = git(&["archive", &revision])?;
            let mut tar = std::process::Command::new("tar")
                .arg("-x")
                .arg("-C")
                .arg(&source)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .map_err(|error| format!("could not run tar: {error}"))?;
            std::io::Write::write_all(tar.stdin.as_mut().ok_or("tar stdin")?, &archive)
                .map_err(|error| format!("could not feed tar: {error}"))?;
            drop(tar.stdin.take());
            if !tar.wait().map_err(|error| error.to_string())?.success() {
                return Err("tar could not extract the SDK archive".to_owned());
            }
            let raw = git(&["cat-file", "commit", &revision])?;
            self.install(repo, &stage, &raw, &revision)
        })();
        let _ = std::fs::remove_dir_all(&stage);
        result.map(|()| vec![format!("{} vendored revision={revision}", self.directory)])
    }

    /// Completes a stage holding `source/`: writes its raw commit and manifest,
    /// verifies it as the check does, and only then swaps it in for the
    /// committed snapshot.
    pub fn install(
        &self,
        repo: &Path,
        stage: &Path,
        raw: &[u8],
        revision: &str,
    ) -> Result<(), String> {
        let write = |path: &Path, bytes: &[u8]| {
            std::fs::write(path, bytes)
                .map_err(|error| format!("could not write {}: {error}", path.display()))
        };
        write(&stage.join("upstream.commit"), raw)?;
        let inventory = crate::git_tree::inventory(&stage.join("source"))?;
        let manifest = Manifest {
            schema: 1,
            repository: self.repository.to_owned(),
            revision: revision.to_owned(),
            files: inventory.files,
        };
        let mut json =
            serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())?;
        json.push('\n');
        write(&stage.join("manifest.json"), json.as_bytes())?;
        (self.verify)(stage, repo)?;
        let snapshot = repo.join("vendor").join(self.directory);
        let retired = stage.join("retired-source");
        let rename = |from: &Path, to: &Path| {
            std::fs::rename(from, to).map_err(|error| {
                format!(
                    "could not move {} to {}: {error}",
                    from.display(),
                    to.display()
                )
            })
        };
        rename(&snapshot.join("source"), &retired)?;
        rename(&stage.join("source"), &snapshot.join("source"))?;
        for name in ["manifest.json", "upstream.commit"] {
            rename(&stage.join(name), &snapshot.join(name))?;
        }
        std::fs::remove_dir_all(&retired)
            .map_err(|error| format!("could not remove {}: {error}", retired.display()))
    }
}
