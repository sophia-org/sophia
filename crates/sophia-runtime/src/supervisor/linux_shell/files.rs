//! Keep the original inodes alive across the asynchronous spawn. Cloning
//! the plan shares the same pins. It carries no communication channel.
use super::{Pin, ShellInputs};
use std::io;
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug)]
struct Selection {
    program: PathBuf,
    socket: Pin,
    config: Option<(Pin, NonZeroU16)>,
    reader: Option<Pin>,
}

#[derive(Clone, Debug)]
pub(in crate::supervisor) struct Files(Arc<Selection>);

impl PartialEq for Files {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Files {}

impl Pin {
    fn duplicate(&self) -> io::Result<Self> {
        Ok(Self {
            kind: self.kind,
            path: self.path.clone(),
            file: self.file.try_clone()?,
        })
    }
}

impl Files {
    pub(in crate::supervisor) fn new(program: &Path, inputs: ShellInputs<'_>) -> io::Result<Self> {
        inputs.check_before_spawn()?;
        let socket = inputs.shell.0.duplicate()?;
        let reader = inputs
            .panel
            .as_ref()
            .and_then(|p| p.reader)
            .map(|reader| reader.0.duplicate())
            .transpose()?;
        Ok(Self(Arc::new(Selection {
            program: program.to_owned(),
            socket,
            reader,
            config: inputs.panel.map(|panel| (panel.config, panel.thickness)),
        })))
    }

    pub(in crate::supervisor) fn program(&self) -> &Path {
        &self.0.program
    }

    pub(in crate::supervisor) fn panel(&self) -> Option<(&Path, NonZeroU16)> {
        self.0.config.as_ref().map(|(p, t)| (p.path.as_path(), *t))
    }

    pub(in crate::supervisor) fn has_reader(&self) -> bool {
        self.0.reader.is_some()
    }

    pub(in crate::supervisor) fn profile(&self) -> io::Result<sophia_linux_peer::SingleProcess> {
        let selected = &self.0;
        let checked = |pin: &Pin| {
            pin.verify()?;
            pin.file.try_clone()
        };
        let config = if let Some((pin, _)) = &selected.config {
            Some((pin.path.clone(), checked(pin)?))
        } else {
            None
        };
        Ok(sophia_linux_peer::SingleProcess::Shell {
            socket: checked(&selected.socket)?,
            reader: selected.reader.as_ref().map(checked).transpose()?,
            config,
        })
    }
}
