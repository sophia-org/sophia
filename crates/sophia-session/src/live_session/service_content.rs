//! The files behind the `theme` and `settings` services (t539). Session reads
//! them at the start, at each profile reload and, where the host has a watcher,
//! after a change. A file that cannot be used leaves the last good version in
//! place. The rules are those of `docs/sophia-service-files.md`.
use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use sophia_config::{ConfigWatcher, DesktopComponents, ServiceName};
use sophia_protocol::service_files::SERVICE_FILE_MAX_CONTENT_BYTES;
use sophia_runtime::service_files::HostServices;

pub(super) struct ServiceContentFiles {
    host: HostServices,
    files: Vec<ContentFile>,
}

struct ContentFile {
    /// The component whose settings these are, or `None` for the theme.
    component: Option<String>,
    path: PathBuf,
    watcher: Option<ConfigWatcher>,
    /// Why it could not be used, so that the operator hears of it once.
    problem: Option<&'static str>,
}

impl ServiceContentFiles {
    /// Only a file that some component may read is opened.
    pub(super) fn start(components: &DesktopComponents, host: HostServices) -> Self {
        let reads = |service| {
            components
                .shell_components
                .iter()
                .filter(move |component| component.services.contains(&service))
        };
        let theme = components
            .theme
            .iter()
            .filter(|_| reads(ServiceName::Theme).next().is_some())
            .map(|path| (None, path));
        let settings = reads(ServiceName::Settings)
            .filter_map(|component| Some((Some(component.id.clone()), component.config.as_ref()?)));
        let files = theme
            .chain(settings)
            .map(|(component, path)| {
                // Without a home the path stays as written, and reading reports it.
                let path = sophia_config::expand_home(path).unwrap_or_else(|_| path.clone());
                ContentFile {
                    component,
                    // Watch first, so that no change falls before the first read.
                    watcher: watch(&path),
                    path,
                    problem: None,
                }
            })
            .collect();
        let mut started = Self { host, files };
        started.reload();
        started
    }

    /// Read every file again.
    pub(super) fn reload(&mut self) {
        for file in &mut self.files {
            file.read(&self.host);
        }
    }

    /// Read the files that changed. It never waits for a change.
    pub(super) fn poll(&mut self) {
        for file in &mut self.files {
            let changed = file
                .watcher
                .as_ref()
                .is_some_and(|watcher| std::iter::from_fn(|| watcher.try_recv().ok()).count() != 0);
            if changed {
                file.read(&self.host);
            }
        }
    }
}

impl ContentFile {
    fn read(&mut self, host: &HostServices) {
        let problem = match read(&self.path) {
            Ok(bytes) => {
                let mut state = host.state();
                let published = match &self.component {
                    None => state.publish_theme(&bytes),
                    Some(component) => state.publish_settings(component, &bytes),
                };
                published.err().map(|_| "too_large")
            }
            Err(problem) => Some(problem),
        };
        if problem == self.problem {
            return;
        }
        self.problem = problem;
        let (service, component) = match &self.component {
            None => ("theme", "all"),
            Some(component) => ("settings", component.as_str()),
        };
        match problem {
            Some(reason) => crate::session_eprintln!(
                "sophia_service_content schema=1 service={service} component={component} status=unusable reason={reason}"
            ),
            None => crate::session_println!(
                "sophia_service_content schema=1 service={service} component={component} status=recovered"
            ),
        }
    }
}

/// A host without a watcher still reads at each profile reload.
fn watch(path: &Path) -> Option<ConfigWatcher> {
    match ConfigWatcher::spawn(path) {
        Ok(watcher) => Some(watcher),
        Err(error) => {
            crate::session_eprintln!(
                "sophia_service_content schema=1 status=not_watched detail={error}"
            );
            None
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>, &'static str> {
    // A pipe or device put in its place must not hold up Session.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open(path)
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => "missing",
            _ => "unreadable",
        })?;
    if !file.metadata().map_err(|_| "unreadable")?.is_file() {
        return Err("not_a_regular_file");
    }
    let mut bytes = Vec::new();
    file.take(SERVICE_FILE_MAX_CONTENT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "unreadable")?;
    Ok(bytes)
}

#[path = "../../tests/support/service_content.rs"]
mod tests;
