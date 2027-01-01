//! A filter for settings editors. A caller that owns a file can validate
//! the result in its own domain before committing an atomic save.
use sophia_config::{DESKTOP_PROFILE_MAX_BYTES, KdlField, replace_kdl_value, set_kdl_property};
use std::io::{self, Read, Write};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(super) fn run(args: &[String]) -> Result<()> {
    let mut path = Vec::new();
    let mut field = None;
    let mut value = None;
    for arg in args {
        if let Some(node) = arg.strip_prefix("--node=") {
            let (name, index) = node.rsplit_once(':').unwrap_or((node, "0"));
            if name.is_empty() || path.len() == 64 {
                return Err("expected a path of 1 to 64 named nodes".into());
            }
            path.push((name, index.parse::<usize>()?));
        } else if let Some(name) = arg.strip_prefix("--property=") {
            if name.is_empty() || field.replace(KdlField::Property(name)).is_some() {
                return Err("select one property or argument".into());
            }
        } else if let Some(index) = arg.strip_prefix("--argument=") {
            if field.replace(KdlField::Argument(index.parse()?)).is_some() {
                return Err("select one property or argument".into());
            }
        } else if let Some(literal) = arg.strip_prefix("--value=") {
            if value.replace(literal).is_some() {
                return Err("provide one --value KDL literal".into());
            }
        } else {
            return Err("unknown config edit option".into());
        }
    }
    let field = field.ok_or("expected --property=NAME or --argument=INDEX")?;
    let value = value.ok_or("expected --value=LITERAL")?;
    let mut text = String::new();
    io::stdin()
        .lock()
        .take(DESKTOP_PROFILE_MAX_BYTES as u64 + 1)
        .read_to_string(&mut text)?;
    if text.len() > DESKTOP_PROFILE_MAX_BYTES {
        return Err("input exceeds one MiB".into());
    }
    let edited = match field {
        KdlField::Property(name) => set_kdl_property(&text, &path, name, value)?,
        KdlField::Argument(_) => replace_kdl_value(&text, &path, field, value)?,
    };
    if edited.len() > DESKTOP_PROFILE_MAX_BYTES {
        return Err("result exceeds one MiB".into());
    }
    io::stdout().lock().write_all(edited.as_bytes())?;
    Ok(())
}
