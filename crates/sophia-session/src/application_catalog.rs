mod confinement;
mod desktop_entry;
mod execution;
mod native_service;
pub use confinement::ApplicationConfinement;
pub use execution::*;
pub use native_service::*;
mod publication;
mod transfer;
pub use transfer::NativeCatalogPublication;
mod types;
mod verification;
mod worker;
pub use desktop_entry::desktop_exec_arguments;
pub use publication::PublishedApplicationCatalog;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};
pub use types::*;
pub use worker::*;

fn read_entry(path: &Path) -> Result<Vec<u8>, String> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::NOFOLLOW).bits() as i32)
        .open(path)
        .map_err(|_| "catalog file unavailable")?;
    if !file
        .metadata()
        .map_err(|_| "catalog metadata unavailable")?
        .is_file()
    {
        return Err("catalog entry is not a regular file".into());
    }
    if file
        .metadata()
        .map_err(|_| "catalog metadata unavailable")?
        .len()
        > MAX_DESKTOP_FILE_BYTES as u64
    {
        return Err("catalog file exceeds limit".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_DESKTOP_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "catalog read failed")?;
    if bytes.len() > MAX_DESKTOP_FILE_BYTES {
        return Err("catalog file exceeds limit".into());
    }
    Ok(bytes)
}

/// None is a source that does not exist, which is no error.
fn source_root(source: &Path) -> Result<Option<PathBuf>, String> {
    let source = sophia_config::expand_home(source).map_err(|_| "catalog source has no home")?;
    match source.canonicalize() {
        Ok(root) => Ok(Some(root)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("catalog source unavailable".into()),
    }
}

/// The real path and content of a file that lies inside its source.
fn read_desktop_file(root: &Path, path: &Path) -> Option<(PathBuf, Vec<u8>)> {
    let canonical = path.canonicalize().ok().filter(|p| p.starts_with(root))?;
    let bytes = read_entry(&canonical).ok()?;
    Some((canonical, bytes))
}

fn catalog_terminal<'a>(
    config: &sophia_config::ApplicationCatalogConfig,
    registered: &'a [RegisteredCatalogApplication],
) -> Result<Option<&'a ApplicationLaunchCommand>, String> {
    let Some(id) = &config.terminal else {
        return Ok(None);
    };
    registered
        .iter()
        .rev()
        .find(|app| app.name == *id)
        .map(|app| Some(&app.command))
        .ok_or_else(|| "unknown catalog terminal".into())
}

fn registered_entry(name: &str, command: &ApplicationLaunchCommand) -> ApplicationCatalogEntry {
    ApplicationCatalogEntry {
        identity: format!("registered:{name}"),
        descriptor: sophia_protocol::ShellApplicationDescriptor {
            slot: 0,
            label: desktop_entry::label(name, 128),
            keywords: String::new(),
            available: desktop_entry::executable(&command.executable),
        },
        command: Some(command.clone()),
        source: None,
    }
}

/// The policy names the recipe. An entry whose request it refuses cannot run.
fn assign_recipe(entry: &mut ApplicationCatalogEntry, environment: &ApplicationCatalogEnvironment) {
    let Some(command) = entry.command.as_mut() else {
        return;
    };
    match environment
        .namespace_policy
        .select_application(&entry.identity, command.namespace_recipe.as_deref())
    {
        Ok(Some(recipe)) => command.namespace_recipe = Some(recipe.name.clone()),
        Ok(None) => {}
        Err(_) => {
            entry.command = None;
            entry.descriptor.available = false;
        }
    }
}

/// Runs on the catalog worker. Directory enumeration and parsing never run in
/// the session's input/render loop, and a partial scan is never published.
pub fn build_application_catalog(
    config: &sophia_config::ApplicationCatalogConfig,
    registered: &[RegisteredCatalogApplication],
    environment: &ApplicationCatalogEnvironment,
) -> Result<ApplicationCatalog, String> {
    let apps = registered
        .iter()
        .map(|a| (a.name.as_str(), &a.command))
        .collect::<BTreeMap<_, _>>();
    let terminal = catalog_terminal(config, registered)?;
    let mut catalog = ApplicationCatalog::default();
    let mut seen = BTreeSet::new();
    // Identity prefixes of unreadable directories. They mask later sources too.
    let mut masked = Vec::new();
    let mut total_bytes = 0;
    let mut scanned = 0;
    for name in &config.applications {
        let command = apps
            .get(name.as_str())
            .ok_or("unknown registered catalog application")?;
        catalog.entries.push(registered_entry(name, command));
    }
    for source in &config.sources {
        let Some(root) = source_root(source)? else {
            continue;
        };
        let mut pending = vec![(root.clone(), 0)];
        let mut files = BTreeMap::new();
        let mut unreadable = Vec::new();
        while let Some((dir, depth)) = pending.pop() {
            let items = match std::fs::read_dir(&dir) {
                Ok(items) => items,
                // One foreign directory must not cost the launcher. An unreadable
                // source still does: nobody knows what it masks.
                Err(e) if depth > 0 && e.kind() == std::io::ErrorKind::PermissionDenied => {
                    let below = dir
                        .strip_prefix(&root)
                        .map_err(|_| "catalog source escaped")?;
                    unreadable.push(below.to_string_lossy().replace('/', "-") + "-");
                    continue;
                }
                Err(_) => return Err("catalog directory unavailable".into()),
            };
            for item in items {
                scanned += 1;
                if scanned > MAX_CATALOG_SCAN_ENTRIES {
                    return Err("catalog scan exceeds limit".into());
                }
                let item = item.map_err(|_| "catalog enumeration failed")?;
                let kind = item.file_type().map_err(|_| "catalog entry unavailable")?;
                if kind.is_dir() {
                    if depth >= MAX_CATALOG_DEPTH {
                        return Err("catalog directory depth exceeds limit".into());
                    }
                    pending.push((item.path(), depth + 1));
                    continue;
                }
                let path = item.path();
                if path.extension().is_none_or(|e| e != "desktop") {
                    continue;
                }
                let id = path
                    .strip_prefix(&root)
                    .map_err(|_| "catalog source escaped")?
                    .to_str()
                    .ok_or("catalog filename is not UTF-8")?
                    .replace('/', "-");
                if files.insert(id, path).is_some() {
                    return Err("ambiguous desktop file identity".into());
                }
            }
        }
        for (id, path) in files {
            // A hidden or malformed higher-priority entry still masks a lower
            // source; falling through would undo the operator's source order.
            if !seen.insert(id.clone()) || masked.iter().any(|p: &String| id.starts_with(p)) {
                continue;
            }
            let Some((canonical, bytes)) = read_desktop_file(&root, &path) else {
                catalog.skipped += 1;
                continue;
            };
            total_bytes += bytes.len();
            if total_bytes > MAX_CATALOG_SOURCE_BYTES {
                return Err("catalog bytes exceed limit".into());
            }
            if let Some(mut entry) = desktop_entry::parse(
                &canonical,
                &bytes,
                environment,
                terminal,
                &config.terminal_arguments,
            ) {
                entry.identity = format!("desktop:{id}");
                catalog.entries.push(entry);
            } else {
                catalog.skipped += 1;
            }
            if catalog.entries.len() > sophia_protocol::SOPHIA_SHELL_MAX_APPLICATIONS {
                return Err("application catalog exceeds limit".into());
            }
        }
        catalog.unreadable_directories += unreadable.len();
        masked.append(&mut unreadable);
    }
    let mut identities = BTreeSet::new();
    for (index, entry) in catalog.entries.iter_mut().enumerate() {
        if entry.identity.len() > sophia_protocol::SOPHIA_SHELL_CATALOG_IDENTITY_MAX_BYTES
            || entry.identity.chars().any(char::is_control)
            || !identities.insert(entry.identity.clone())
        {
            return Err("invalid or duplicate catalog identity".into());
        }
        assign_recipe(entry, environment);
        entry.descriptor.slot = (index + 1) as u16;
    }
    Ok(catalog)
}

/// A selection cannot silently acquire a replacement desktop command. The
/// immutable snapshot supplies argv; current bytes and executable availability
/// are checked again on the worker before the session dispatches the launch.
pub fn revalidate_catalog_entry(
    entry: &ApplicationCatalogEntry,
) -> Result<ApplicationLaunchCommand, String> {
    if let Some((path, bytes)) = &entry.source
        && read_entry(path)? != *bytes
    {
        return Err("desktop entry changed; reopen launcher".into());
    }
    let command = entry.command.clone().ok_or("application unavailable")?;
    if !desktop_entry::executable(&command.executable) {
        return Err("application executable unavailable".into());
    }
    Ok(command)
}
