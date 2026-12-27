use sophia_protocol::ShellApplicationDescriptor;
use std::path::PathBuf;

pub const MAX_DESKTOP_FILE_BYTES: usize = 65_536;
pub const MAX_CATALOG_SOURCE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_CATALOG_SCAN_ENTRIES: usize = 16_384;
pub(super) const MAX_CATALOG_DEPTH: usize = 8;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationLaunchCommand {
    pub executable: PathBuf,
    pub arguments: Vec<String>,
    pub working_directory: Option<PathBuf>,
    /// Metadata requests policy; the scanner resolves it against its trusted
    /// snapshot. Retained in command equality so dispatch cannot erase it.
    pub namespace_recipe: Option<String>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegisteredCatalogApplication {
    pub name: String,
    pub command: ApplicationLaunchCommand,
}
#[derive(Clone, Debug)]
pub struct ApplicationCatalogEnvironment {
    pub namespace_policy: sophia_config::namespace_policy::NamespacePolicyConfig,
    pub search_path: Vec<PathBuf>,
    pub locale: String,
    pub current_desktop: Vec<String>,
}
#[derive(Clone, Debug)]
pub struct ApplicationCatalogEntry {
    /// Stable Session-owned name, independent of label, slot and locale.
    pub identity: String,
    pub descriptor: ShellApplicationDescriptor,
    pub command: Option<ApplicationLaunchCommand>,
    pub(super) source: Option<(PathBuf, Vec<u8>)>,
}
#[derive(Clone, Debug, Default)]
pub struct ApplicationCatalog {
    pub entries: Vec<ApplicationCatalogEntry>,
    pub skipped: usize,
    /// Directories that this user may not read. The scan went on without them.
    pub unreadable_directories: usize,
}
