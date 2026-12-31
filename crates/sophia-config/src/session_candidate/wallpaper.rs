use super::{DesktopProfileError, KdlDocument, KdlNode, schema_error};
use crate::{ConfigParseError, DESKTOP_OUTPUT_MAX_NAMED, Rgb8, SOPHIA_CONFIG_MAX_ARGUMENT_BYTES};
use std::path::{Component, Path, PathBuf};

pub const WALLPAPER_SETTINGS_MAX_BYTES: usize = crate::DESKTOP_PROFILE_MAX_BYTES;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WallpaperMode {
    Exact,
    Fit,
    #[default]
    Fill,
    Stretch,
}

/// A trusted Session choice. The shell and window manager receive neither the
/// file name nor the ability to replace it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DesktopWallpaper {
    /// None supplies the fallback for every otherwise unmatched output.
    pub connector: Option<String>,
    pub color: Rgb8,
    pub image: Option<PathBuf>,
    pub mode: WallpaperMode,
}

fn argument(node: &KdlNode) -> Option<&kdl::KdlValue> {
    let [entry] = node.entries() else {
        return None;
    };
    (node.ty().is_none()
        && node.children().is_none()
        && entry.name().is_none()
        && entry.ty().is_none())
    .then(|| entry.value())
}

pub(super) fn opt_in(node: &KdlNode) -> Result<bool, DesktopProfileError> {
    argument(node)
        .and_then(|value| value.as_bool())
        .ok_or_else(|| schema_error("user-wallpaper requires one boolean"))
}

/// Extract direct session wallpaper settings from a personal desktop.kdl.
/// Only the selected profile can enable this lookup. Never expand includes.
pub fn parse_wallpaper_settings(text: &str) -> Result<Vec<DesktopWallpaper>, DesktopProfileError> {
    if text.len() > WALLPAPER_SETTINGS_MAX_BYTES {
        return Err(DesktopProfileError::Limit(
            "personal desktop profile exceeds one MiB".to_owned(),
        ));
    }
    let document =
        KdlDocument::parse_v2(text).map_err(|error| ConfigParseError::Syntax(error.to_string()))?;
    let mut schema_seen = false;
    let mut session = None;
    for node in document.nodes() {
        match node.name().value() {
            "schema" => {
                if schema_seen || argument(node).and_then(|value| value.as_integer()) != Some(1) {
                    return Err(schema_error("expected a single schema 1 declaration"));
                }
                schema_seen = true;
            }
            "session" => {
                if session.is_some() || node.ty().is_some() || !node.entries().is_empty() {
                    return Err(schema_error("ambiguous session section"));
                }
                session = Some(
                    node.children()
                        .ok_or_else(|| schema_error("session requires children"))?,
                );
            }
            _ => {}
        }
    }
    let mut entries = Vec::new();
    if let Some(session) = session {
        for node in session.nodes() {
            if node.name().value() == "wallpaper" {
                add(&mut entries, node)?;
            }
        }
    }
    Ok(entries)
}

pub(super) fn add(
    entries: &mut Vec<DesktopWallpaper>,
    node: &KdlNode,
) -> Result<(), DesktopProfileError> {
    let [first, options @ ..] = node.entries() else {
        return Err(schema_error("wallpaper requires a connector or *"));
    };
    if node.ty().is_some()
        || node.children().is_some()
        || first.name().is_some()
        || first.ty().is_some()
    {
        return Err(schema_error("invalid wallpaper setting"));
    }
    let connector = match first.value().as_string() {
        Some("*") => None,
        Some(name) if crate::output_candidate::valid_desktop_output_connector(name) => {
            Some(name.to_owned())
        }
        _ => return Err(schema_error("wallpaper requires a connector or *")),
    };
    if entries.iter().any(|item| item.connector == connector)
        || (connector.is_some()
            && entries
                .iter()
                .filter(|item| item.connector.is_some())
                .count()
                >= DESKTOP_OUTPUT_MAX_NAMED)
    {
        return Err(schema_error("duplicate wallpaper or too many outputs"));
    }
    let mut color = None;
    let mut image = None;
    let mut mode = None;
    for option in options {
        let value = option
            .value()
            .as_string()
            .filter(|_| option.ty().is_none())
            .ok_or_else(|| schema_error("wallpaper values must be untyped strings"))?;
        match option.name().map(|key| key.value()) {
            Some("color") if color.is_none() => {
                color = Some(
                    crate::parse::parse_rgb(value)
                        .map_err(|_| schema_error("wallpaper color must use #RRGGBB"))?,
                );
            }
            Some("image") if image.is_none() => {
                let path = Path::new(value);
                if !path.is_absolute()
                    || path.file_name().is_none()
                    || value.len() > SOPHIA_CONFIG_MAX_ARGUMENT_BYTES
                    || value.chars().any(char::is_control)
                    || path.components().any(|part| part == Component::ParentDir)
                {
                    return Err(schema_error(
                        "wallpaper image requires an absolute file path",
                    ));
                }
                image = Some(path.to_owned());
            }
            Some("mode") if mode.is_none() => {
                mode = Some(match value {
                    "exact" => WallpaperMode::Exact,
                    "fit" => WallpaperMode::Fit,
                    "fill" => WallpaperMode::Fill,
                    "stretch" => WallpaperMode::Stretch,
                    _ => return Err(schema_error("unknown wallpaper mode")),
                });
            }
            _ => return Err(schema_error("unknown or repeated wallpaper property")),
        }
    }
    let mode = match (image.is_some(), mode) {
        (true, mode) => mode.unwrap_or_default(),
        (false, None) => WallpaperMode::Exact,
        (false, Some(_)) => return Err(schema_error("wallpaper mode requires an image")),
    };
    entries.push(DesktopWallpaper {
        connector,
        color: color.ok_or_else(|| schema_error("wallpaper requires a fallback color"))?,
        image,
        mode,
    });
    Ok(())
}
