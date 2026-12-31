//! Root-installed programs name exact runtime files. Never derive a
//! grant by running a loader or by following a request from the child.
use super::{Error, failed, image, regular};
use sha2::{Digest, Sha256};
use sophia_linux_peer::{ProcessPackage, SingleProcess};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::Path;

const STORE: &str = "/nix/store";
const LIST_LIMIT: u64 = 64 * 1024;
const IMAGE_LIMIT: u64 = 128 * 1024 * 1024;
const TOTAL_LIMIT: u64 = 256 * 1024 * 1024;

fn denied() -> Error {
    failed("invalid Linux runtime list")
}

// A writable ancestor could replace either the list or one of its inputs.
// /nix/store may let the build group add entries under the sticky bit.
fn trusted(path: &Path) -> Result<(), Error> {
    for directory in path
        .ancestors()
        .skip(1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let meta = fs::symlink_metadata(directory).map_err(failed)?;
        if !meta.is_dir()
            || meta.uid() != 0
            || (meta.mode() & 0o022 != 0
                && !(directory == Path::new(STORE) && meta.mode() & 0o1002 == 0o1000))
        {
            return Err(denied());
        }
    }
    Ok(())
}

fn verify(file: &File, expected: &str, remaining: &mut u64) -> Result<(), Error> {
    let meta = file.metadata().map_err(failed)?;
    if meta.uid() != 0 || meta.len() == 0 || meta.len() > IMAGE_LIMIT {
        return Err(denied());
    }
    *remaining = remaining.checked_sub(meta.len()).ok_or_else(denied)?;
    let mut digest = Sha256::new();
    let mut buf = [0; 16384];
    let mut offset = 0;
    while offset < meta.len() {
        let n = (meta.len() - offset).min(buf.len() as u64) as usize;
        file.read_exact_at(&mut buf[..n], offset).map_err(failed)?;
        digest.update(&buf[..n]);
        offset += n as u64;
    }
    if format!("{:x}", digest.finalize()) != expected {
        return Err(denied());
    }
    Ok(())
}

fn store_path(name: &str) -> Result<&Path, Error> {
    let relative = name.strip_prefix("/nix/store/").ok_or_else(denied)?;
    let mut parts = relative.split('/');
    let output = parts.next().ok_or_else(denied)?;
    if name.len() > 512
        || output.len() < 34
        || output.as_bytes()[32] != b'-'
        || !output.as_bytes()[..32]
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        || parts.clone().count() != 2
        || relative.split('/').any(|p| {
            matches!(p, "" | "." | "..")
                || !p
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"+-._".contains(&c))
        })
    {
        return Err(denied());
    }
    Ok(Path::new(name))
}

pub(super) fn for_profile(
    program: &File,
    profile: &SingleProcess,
) -> Result<Option<ProcessPackage>, Error> {
    let scope = match profile {
        SingleProcess::Shell { .. } => Scope::Shell,
        SingleProcess::WindowManager
        | SingleProcess::MetadataBroker(_)
        | SingleProcess::OutputAuthority(_)
        | SingleProcess::LockProvider { .. }
        | SingleProcess::System
        | SingleProcess::Battery(_)
        | SingleProcess::Network
        | SingleProcess::Volume(_) => Scope::Code(profile),
    };
    load(program, scope)
}

enum Scope<'a> {
    Shell,
    Code(&'a SingleProcess),
}

fn load(program: &File, scope: Scope<'_>) -> Result<Option<ProcessPackage>, Error> {
    let name = fs::read_link(format!("/proc/self/fd/{}", program.as_raw_fd())).map_err(failed)?;
    let list = name.with_added_extension(match scope {
        Scope::Shell => "sophia-runtime",
        Scope::Code(_) => "sophia-elf",
    });
    match fs::symlink_metadata(&list) {
        Err(e) if e.kind() == ErrorKind::NotFound && !name.starts_with(STORE) => return Ok(None),
        Err(e) => return Err(failed(e)),
        Ok(_) => {}
    }
    trusted(&list)?;
    let mut text = String::new();
    regular(&list, 0)?
        .take(LIST_LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(failed)?;
    let manifest = Manifest::parse(&text)?;
    if let Scope::Code(profile) = scope
        && (!manifest.fonts.is_empty()
            || !ProcessPackage::accepts_code(
                profile,
                manifest.libraries.iter().map(|entry| entry.path),
            ))
    {
        return Err(denied());
    }
    let mut remaining = TOTAL_LIMIT;
    verify(program, manifest.program, &mut remaining)?;
    let mut pin = |entry: Entry, font: bool| {
        let source = entry.path.canonicalize().map_err(failed)?;
        store_path(source.to_str().ok_or_else(denied)?)?;
        trusted(&source)?;
        let file = if font {
            regular(&source, 0)?
        } else {
            image(&source, 0)?
        };
        verify(&file, entry.hash, &mut remaining)?;
        Ok((entry.path.to_owned(), file))
    };
    Ok(Some(ProcessPackage {
        interpreter: pin(manifest.interpreter, false)?,
        libraries: manifest
            .libraries
            .into_iter()
            .map(|entry| pin(entry, false))
            .collect::<Result<_, Error>>()?,
        fonts: manifest
            .fonts
            .into_iter()
            .map(|entry| pin(entry, true))
            .collect::<Result<_, Error>>()?,
    }))
}

struct Entry<'a> {
    path: &'a Path,
    hash: &'a str,
}

struct Manifest<'a> {
    program: &'a str,
    interpreter: Entry<'a>,
    libraries: Vec<Entry<'a>>,
    fonts: Vec<Entry<'a>>,
}

fn hash(text: &str) -> Result<&str, Error> {
    if text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        Ok(text)
    } else {
        Err(denied())
    }
}

impl<'a> Manifest<'a> {
    fn parse(text: &'a str) -> Result<Self, Error> {
        let text = text.strip_suffix('\n').ok_or_else(denied)?;
        if text.len() as u64 >= LIST_LIMIT {
            return Err(denied());
        }
        let mut lines = text.split('\n');
        let program = hash(
            lines
                .next()
                .and_then(|l| l.strip_prefix("program "))
                .ok_or_else(denied)?,
        )?;
        let mut interpreter = None;
        let mut libraries = Vec::new();
        let mut fonts = Vec::new();
        let mut targets = BTreeSet::new();
        for line in lines {
            let (kind, rest) = line.split_once(' ').ok_or_else(denied)?;
            let (digest, name) = rest.split_once(' ').ok_or_else(denied)?;
            let path = store_path(name)?;
            if !targets.insert(path) {
                return Err(denied());
            }
            let entry = Entry {
                path,
                hash: hash(digest)?,
            };
            match kind {
                "loader" if interpreter.is_none() && path.ends_with("lib/ld-linux-x86-64.so.2") => {
                    interpreter = Some(entry);
                }
                "library"
                    if libraries.len() < 96
                        && path.parent().is_some_and(|p| p.ends_with("lib"))
                        && name
                            .rsplit('/')
                            .next()
                            .is_some_and(|n| n.starts_with("lib") && n.contains(".so")) =>
                {
                    libraries.push(entry);
                }
                "font" if fonts.len() < 16 && path.extension().is_some_and(|ext| ext == "ttf") => {
                    fonts.push(entry)
                }
                _ => return Err(denied()),
            }
        }
        if libraries.is_empty() {
            return Err(denied());
        }
        Ok(Self {
            program,
            interpreter: interpreter.ok_or_else(denied)?,
            libraries,
            fonts,
        })
    }
}

#[path = "../../../../tests/support/linux_package.rs"]
mod tests;
