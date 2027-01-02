/// Keep only bounded counters from the native owner. Never store cursor
/// positions, renderer handles or a client-provided field.
pub(super) fn reduce(line: &str) -> Option<String> {
    let mut fields = line.split(' ');
    let name = fields.next()?;
    if fields.next()? != "schema=1" {
        return None;
    }
    let keys: &[&str] = match name {
        "sophia_live_display_cursor" => {
            if !matches!(
                fields.next()?,
                "path=legacy_ioctl" | "path=atomic_plane" | "path=composed"
            ) {
                return None;
            }
            &["output", "head", "admitted", "coalesced", "max_wait_usec"]
        }
        "sophia_live_image_migration" => &["deferred", "ready", "refused"],
        _ => return None,
    };
    for &key in keys {
        let value = fields.next()?.strip_prefix(key)?.strip_prefix('=')?;
        if value.parse::<u64>().ok()?.to_string() != value {
            return None;
        }
    }
    fields.next().is_none().then(|| line.to_owned())
}
