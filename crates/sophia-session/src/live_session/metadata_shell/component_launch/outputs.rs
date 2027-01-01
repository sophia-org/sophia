//! Only a trusted component profile can select a second source. The
//! executable, attached monitors and client offer never choose the count.
use super::{LaunchResult, ShellComponentConfig, ShellComponentRole};
use sophia_config::ShellGpuMode;

fn each(selected: &[ShellComponentConfig]) -> bool {
    selected.iter().any(|entry| entry.each_output)
}

pub(super) fn validate_selection(selected: &[ShellComponentConfig]) -> LaunchResult<()> {
    if !each(selected) {
        return Ok(());
    }
    if !cfg!(all(
        feature = "experimental-output-host",
        target_os = "linux",
        target_arch = "x86_64"
    )) {
        return Err(r#"bar outputs "each" requires unavailable multi-output host support"#.into());
    }
    let mut bars = selected
        .iter()
        .filter(|entry| entry.role == ShellComponentRole::Bar);
    if selected.len() > 2
        || !bars
            .next()
            .is_some_and(|bar| bar.each_output && bar.preferred_output.is_none())
        || bars.next().is_some()
        || selected.iter().any(|entry| {
            entry.gpu != ShellGpuMode::Denied
                || (entry.role != ShellComponentRole::Bar
                    && (entry.role != ShellComponentRole::ApplicationLauncher || entry.each_output))
        })
    {
        return Err(r#"outputs "each" requires one CPU bar without a named output and at most a CPU launcher"#.into());
    }
    Ok(())
}

#[cfg(all(
    feature = "experimental-output-host",
    target_os = "linux",
    target_arch = "x86_64"
))]
impl super::ShellComponentLaunch {
    /// The owner has checked that the previous attempt was reaped. Do not
    /// replace the executable, its pins, service grants or GPU policy.
    pub(in crate::live_session::metadata_shell) fn apply_bar_output(
        &mut self,
        selected: &ShellComponentConfig,
    ) {
        self.selection.each_output = selected.each_output;
        self.selection
            .preferred_output
            .clone_from(&selected.preferred_output);
    }
}

pub(crate) fn validate_output_profile(
    selected: &[ShellComponentConfig],
    input: bool,
    shell_r20: bool,
) -> LaunchResult<()> {
    validate_selection(selected)?;
    if each(selected) && (!input || shell_r20) {
        return Err(
            r#"outputs "each" requires content-input and conflicts with --experimental-shell-r20"#
                .into(),
        );
    }
    Ok(())
}

/// A reload may change only the output selector on the existing bar.
/// Other component settings still belong to the startup profile.
pub(crate) fn validate_output_reload(
    startup: &[ShellComponentConfig],
    current: &[ShellComponentConfig],
    requested: &[ShellComponentConfig],
    input: bool,
    shell_r20: bool,
) -> LaunchResult<Option<ShellComponentConfig>> {
    validate_output_profile(requested, input, shell_r20)?;
    if !each(current) && !each(requested) {
        return Ok(None);
    }
    let bar = |entry: &&ShellComponentConfig| entry.role == ShellComponentRole::Bar;
    let Some((old, next)) = startup.iter().find(bar).zip(requested.iter().find(bar)) else {
        return Err(r#"outputs "each" requires an existing bar"#.into());
    };
    let mut updated = old.clone();
    updated.each_output = next.each_output;
    updated.preferred_output.clone_from(&next.preferred_output);
    if updated != *next {
        return Err("a bar selector reload cannot change its launch authority".into());
    }
    Ok(Some(updated))
}
