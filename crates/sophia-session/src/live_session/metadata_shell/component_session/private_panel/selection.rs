//! The package supplies a digest of the final, relocated binary. Only the
//! protected bar in the selected profile can use its immutable sibling.
use super::*;
use std::path::PathBuf;

pub(super) fn choose(
    roles: &[ShellComponentConfig],
    policy: ShellContentAdmissionPolicy,
    hex: Option<&str>,
    check: impl FnOnce(&Path, [u8; 32]) -> bool,
) -> std::result::Result<(usize, PathBuf), &'static str> {
    if !cfg!(target_os = "linux") {
        return Err("host");
    }
    let text = hex.filter(|s| !s.is_empty()).ok_or("no_digest")?;
    if text.len() != 64
        || !text
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err("bad_digest");
    }
    let mut digest = [0; 32];
    for (i, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).map_err(|_| "bad_digest")?;
    }
    if !matches!(
        policy,
        ShellContentAdmissionPolicy::Granted {
            discrete_input: true
        }
    ) {
        return Err("policy");
    }
    let mut bars = roles
        .iter()
        .enumerate()
        .filter(|(_, v)| v.role == ShellComponentRole::Bar);
    let (slot, bar) = bars.next().ok_or("role")?;
    if bars.next().is_some() {
        return Err("role");
    }
    if bar.gpu != ShellGpuMode::Direct {
        return Err("gpu");
    }
    let ordinary = &bar.executable;
    if !ordinary.is_absolute() {
        return Err("program");
    }
    let mut name = ordinary.file_name().ok_or("program")?.to_owned();
    name.push("-panel-trial");
    let program = ordinary.with_file_name(name);
    if !check(&program, digest) {
        return Err("program");
    }
    Ok((slot, program))
}

#[path = "../../../../../tests/support/panel_default.rs"]
mod tests;
