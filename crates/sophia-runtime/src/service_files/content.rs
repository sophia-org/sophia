//! The `theme` and `settings` services: bytes that Session read from a file the
//! operator named. Nothing here interprets them.
use super::*;

/// One file as it was last read whole. Every reader shares its bytes.
#[derive(Clone, Debug, Default)]
pub struct Contents {
    /// Zero until the file has been read once.
    version: u64,
    bytes: Arc<[u8]>,
}

impl Contents {
    /// The version and bytes, or `None` while there has never been any.
    pub fn current(&self) -> Option<(u64, &[u8])> {
        (self.version != 0).then_some((self.version, &*self.bytes))
    }

    /// True if this is a new version. The same bytes again change nothing.
    fn replace(&mut self, bytes: &[u8]) -> Result<bool, Errno> {
        if bytes.len() > SERVICE_FILE_MAX_CONTENT_BYTES {
            return Err(Errno::EINVAL);
        }
        if self.version != 0 && *self.bytes == *bytes {
            return Ok(false);
        }
        self.version += 1;
        self.bytes = bytes.into();
        Ok(true)
    }
}

impl HostServices {
    /// The same services for one shell component, which alone reads the
    /// settings published under `identity`.
    pub fn for_component(&self, identity: &str) -> Self {
        Self(self.0.clone(), Some(identity.into()))
    }
}

impl HostState {
    pub fn theme(&self) -> &Contents {
        &self.theme
    }

    pub fn settings(&self, component: &str) -> Option<&Contents> {
        self.settings.get(component)
    }

    /// Serve a new theme. A lock holds it back until the unlock.
    pub fn publish_theme(&mut self, bytes: &[u8]) -> Result<bool, Errno> {
        self.theme.replace(bytes)
    }

    pub fn publish_settings(&mut self, component: &str, bytes: &[u8]) -> Result<bool, Errno> {
        self.settings
            .entry(component.into())
            .or_default()
            .replace(bytes)
    }
}

impl ServiceFileExport {
    pub(super) fn newest_contents(&mut self, index: usize) -> Result<Option<Arc<Object>>, Errno> {
        let service = self.told[index].service;
        let contents = {
            let state = self.service.state();
            if state.locked {
                return Ok(None);
            }
            match (service, &self.service.1) {
                (ServiceId::Theme, _) => state.theme.clone(),
                (ServiceId::Settings, Some(component)) => {
                    state.settings.get(component).cloned().unwrap_or_default()
                }
                _ => return Err(Errno::EACCES),
            }
        };
        // An object that only waits needs a revision too.
        let revision = contents.version + 1;
        let last = self.told[index].object.as_ref();
        if let Some(object) = last.filter(|object| object.revision == revision) {
            return Ok(Some(object.clone()));
        }
        let generation = last.map_or(0, |object| object.generation) + 1;
        let state = contents
            .current()
            .map_or(ServiceState::Waiting, |(version, bytes)| {
                ServiceState::Available(ServiceContent { version, bytes })
            });
        let mut record = encode_service_file_content(
            self.epoch,
            ServiceFileContent {
                service,
                generation,
                state,
            },
        )
        .map_err(|_| Errno::EIO)?;
        // Readers differ only in what comes before the bytes.
        record.truncate(SERVICE_FILE_HEADER_BYTES + SERVICE_FILE_CONTENT_PREFIX_BYTES);
        record.shrink_to_fit();
        self.keep(index, revision, generation, record, contents.bytes)
            .map(Some)
    }
}
