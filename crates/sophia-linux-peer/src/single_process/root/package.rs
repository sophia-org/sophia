//! Exact targets for a preverified, packaged direct process. The supervisor
//! checks the release and pins files before handing them to the kernel layer.
use super::{Mount, Root, SingleProcess};
use crate::single_process::{filter, install};
use std::collections::BTreeSet;
use std::ffi::CString;
use std::fs::File;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct ProcessPackage {
    pub interpreter: (PathBuf, File),
    pub libraries: Vec<(PathBuf, File)>,
    pub fonts: Vec<(PathBuf, File)>,
}

impl ProcessPackage {
    /// A code list may narrow a role's fixed libraries. A CPU lock renderer
    /// linked to graphics libraries can instead use the complete set below.
    /// Neither form grants a render node or permits duplicate names.
    pub fn accepts_code<'a>(
        profile: &SingleProcess,
        libraries: impl Iterator<Item = &'a Path>,
    ) -> bool {
        if !matches!(
            profile,
            SingleProcess::WindowManager
                | SingleProcess::MetadataBroker(_)
                | SingleProcess::OutputAuthority(_)
                | SingleProcess::LockProvider { .. }
                | SingleProcess::System
                | SingleProcess::Battery(_)
                | SingleProcess::Network
                | SingleProcess::Volume(_)
        ) {
            return false;
        }
        let mut fixed: BTreeSet<_> = profile.libraries().iter().copied().collect();
        // The loader resolves these even when the renderer uses only the CPU.
        let mut graphics = if matches!(profile, SingleProcess::LockProvider { .. }) {
            BTreeSet::from([
                "libEGL.so.1",
                "libGLESv2.so.2",
                "libGLdispatch.so.0",
                "libdl.so.2",
                "libdrm.so.2",
                "libgbm.so.1",
                "libgcc_s.so.1",
                "libpthread.so.0",
                "librt.so.1",
            ])
        } else {
            BTreeSet::new()
        };
        let mut needs_graphics = false;
        for path in libraries {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                return false;
            };
            if fixed.remove(name) {
                continue;
            }
            if !graphics.remove(name) {
                return false;
            }
            needs_graphics = true;
        }
        if needs_graphics {
            return fixed.is_empty() && graphics.is_empty();
        }
        fixed.len() < profile.libraries().len()
    }

    /// Only the interpreter and the selected program may execute. A font directory
    /// is synthetic. Listing it reveals only the individually selected files.
    pub fn restrict_on_exec(
        self,
        command: &mut Command,
        program: &File,
        profile: SingleProcess,
    ) -> io::Result<()> {
        // A desktop role receives code only. Fonts and the ephemeral
        // cache are private to a separately selected pull producer.
        if !matches!(&profile, SingleProcess::Shell { .. })
            && (!self.fonts.is_empty()
                || !Self::accepts_code(
                    &profile,
                    self.libraries.iter().map(|(path, _)| path.as_path()),
                ))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if self.libraries.is_empty() || self.libraries.len() > 96 || self.fonts.len() > 16 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut root = Root {
            mounts: vec![],
            dirs: Default::default(),
            proc_dirs: vec![],
            readable: vec![],
        };
        let (path, loader) = self.interpreter;
        let mut targets = BTreeSet::new();
        let mut dirs = BTreeSet::new();
        let mut add = |root: &mut Root, path: &Path, file: &File, data: bool| -> io::Result<()> {
            let name = path
                .strip_prefix("/")
                .map_err(|_| io::ErrorKind::InvalidInput)?;
            let meta = file.metadata()?;
            if !meta.is_file()
                || meta.uid() != 0
                || meta.mode() & 0o6022 != 0
                || !targets.insert(name.to_owned())
            {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            root.parents(name)?;
            let mut mount = Mount::new(file, name)?;
            mount.change = Some((meta.ctime(), meta.ctime_nsec()));
            mount.data = data;
            root.mounts.push(mount);
            Ok(())
        };
        add(&mut root, Path::new(profile.executable()), program, false)?;
        let store = Path::new("/nix/store");
        if !path.starts_with(store) || !path.ends_with("lib/ld-linux-x86-64.so.2") {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        add(&mut root, &path, &loader, false)?;
        for (path, file) in self.libraries {
            if !path.starts_with(store) || !path.parent().is_some_and(|dir| dir.ends_with("lib")) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            add(&mut root, &path, &file, false)?;
            root.readable.push(file);
        }
        for (path, file) in self.fonts {
            if !path.starts_with(store) || path.extension().is_none_or(|ext| ext != "ttf") {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
            dirs.insert(CString::new(dir.as_os_str().as_encoded_bytes())?);
            add(&mut root, &path, &file, true)?;
            root.readable.push(file);
        }
        let mut root = root.inputs(&profile)?;
        let rules = filter::filesystem(program, &loader, &[], &root.readable)?;
        // The program and interpreter receive execute permission separately,
        // but must stay pinned as long as the libraries and fonts.
        root.readable.push(program.try_clone()?);
        root.readable.push(loader);
        install(command, profile, root, rules, dirs.into_iter().collect())
    }
}
