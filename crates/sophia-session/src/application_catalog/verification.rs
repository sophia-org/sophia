//! Check one chosen entry again before its launch, without scanning the rest.
use super::*;
use std::io::ErrorKind;

/// The command of `expected`, if a new scan would still give this exact entry.
/// Only paths that can carry its name are looked at, so the time does not grow
/// with the number of installed applications.
pub(super) fn verify_catalog_entry(
    config: &sophia_config::ApplicationCatalogConfig,
    registered: &[RegisteredCatalogApplication],
    environment: &ApplicationCatalogEnvironment,
    expected: &ApplicationCatalogEntry,
) -> Result<ApplicationLaunchCommand, String> {
    let current = if let Some(name) = expected.identity.strip_prefix("registered:") {
        registered
            .iter()
            .rev()
            .find(|app| app.name == name && config.applications.contains(&app.name))
            .map(|app| registered_entry(name, &app.command))
    } else if let Some(id) = expected.identity.strip_prefix("desktop:") {
        let terminal = catalog_terminal(config, registered)?;
        desktop_file(config, environment, terminal, id)?
    } else {
        None
    };
    let current = current
        .map(|mut entry| {
            assign_recipe(&mut entry, environment);
            entry
        })
        .filter(|entry| {
            entry.identity == expected.identity
                && entry.source == expected.source
                && entry.command == expected.command
                && entry.descriptor.label == expected.descriptor.label
                && entry.descriptor.available
        });
    revalidate_catalog_entry(&current.ok_or("catalog changed; reopen launcher")?)
}

/// The entry that `id` names now. The first source with such a file decides,
/// also when that file is hidden or malformed.
fn desktop_file(
    config: &sophia_config::ApplicationCatalogConfig,
    environment: &ApplicationCatalogEnvironment,
    terminal: Option<&ApplicationLaunchCommand>,
    id: &str,
) -> Result<Option<ApplicationCatalogEntry>, String> {
    let mut lookups = 0;
    for source in &config.sources {
        let Some(root) = source_root(source)? else {
            continue;
        };
        let mut found = Vec::new();
        named_files(&root, id, 0, &mut lookups, &mut found)?;
        let path = match found.as_slice() {
            [] => continue,
            [path] => path,
            _ => return Err("ambiguous desktop file identity".into()),
        };
        return Ok(read_desktop_file(&root, path)
            .and_then(|(path, bytes)| {
                desktop_entry::parse(
                    &path,
                    &bytes,
                    environment,
                    terminal,
                    &config.terminal_arguments,
                )
            })
            .map(|mut entry| {
                entry.identity = format!("desktop:{id}");
                entry
            }));
    }
    Ok(None)
}

/// Every file under `dir` whose path gives the name `rest`. The scan writes a
/// separator as "-", so each "-" may end the name of a directory.
fn named_files(
    dir: &Path,
    rest: &str,
    depth: usize,
    lookups: &mut usize,
    found: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if kind(&dir.join(rest), lookups)?.is_some_and(|kind| !kind.is_dir())
        && Path::new(rest).extension().is_some_and(|e| e == "desktop")
    {
        found.push(dir.join(rest));
    }
    for (at, _) in rest.match_indices('-') {
        let (name, below) = (&rest[..at], &rest[at + 1..]);
        // The scan never lists these names.
        if matches!(name, "" | "." | "..") || below.is_empty() {
            continue;
        }
        let below_dir = dir.join(name);
        if kind(&below_dir, lookups)?.is_some_and(|kind| kind.is_dir()) {
            if depth >= MAX_CATALOG_DEPTH {
                return Err("catalog directory depth exceeds limit".into());
            }
            named_files(&below_dir, below, depth + 1, lookups, found)?;
        }
    }
    Ok(())
}

/// What stands at `path` itself. Not being allowed to look is an error, since
/// an earlier source could hide the entry there.
fn kind(path: &Path, lookups: &mut usize) -> Result<Option<std::fs::FileType>, String> {
    *lookups += 1;
    if *lookups > MAX_CATALOG_SCAN_ENTRIES {
        return Err("catalog scan exceeds limit".into());
    }
    match path.symlink_metadata() {
        Ok(metadata) => Ok(Some(metadata.file_type())),
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidFilename
            ) =>
        {
            Ok(None)
        }
        Err(_) => Err("catalog entry unavailable".into()),
    }
}
