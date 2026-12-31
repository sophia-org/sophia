use super::{DesktopProfileError, KdlDocument, KdlNode, schema_error};
use crate::{ConfigParseError, DESKTOP_OUTPUT_MAX_NAMED, Rgb8, SOPHIA_CONFIG_MAX_ARGUMENT_BYTES};
use std::path::{Component, Path, PathBuf};

pub const WALLPAPER_SETTINGS_MAX_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WallpaperMode {
    #[default]
    Exact,
    Fit,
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

/// Parse a personal wallpaper.kdl without expanding includes or loading images.
/// Images default to Fill here. The desktop profile keeps its Exact default.
pub fn parse_wallpaper_settings(text: &str) -> Result<Vec<DesktopWallpaper>, DesktopProfileError> {
    if text.len() > WALLPAPER_SETTINGS_MAX_BYTES {
        return Err(DesktopProfileError::Limit(
            "wallpaper settings exceed 64 KiB".to_owned(),
        ));
    }
    let document =
        KdlDocument::parse_v2(text).map_err(|error| ConfigParseError::Syntax(error.to_string()))?;
    let mut entries = Vec::new();
    for node in document.nodes() {
        if node.name().value() != "wallpaper" {
            return Err(schema_error("wallpaper.kdl accepts only wallpaper entries"));
        }
        add(&mut entries, node, WallpaperMode::Fill)?;
    }
    Ok(entries)
}

pub(super) fn add(
    entries: &mut Vec<DesktopWallpaper>,
    node: &KdlNode,
    image_default: WallpaperMode,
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
        (true, mode) => mode.unwrap_or(image_default),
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
