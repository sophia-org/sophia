//! Wire-neutral typed model for the focused-window labels of a revision 10 bar.
use super::unique::unique;
use crate::{DisplayLabel, InvalidRecord, MAX_CHROME_LABEL_LEN, OutputId};

pub const SOPHIA_SHELL_CAPABILITY_FOCUSED_LABEL: u64 = 1 << 22;
pub const SOPHIA_SHELL_MAX_FOCUSED_LABELS: usize = 16;

/// The application class of the window focused on one output, or no label.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShellFocusedLabel {
    pub output: OutputId,
    pub output_generation: u64,
    pub label: Option<DisplayLabel>,
}

/// A complete replacement of the labels. No rows is a clear: an output
/// without a row has no label.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShellFocusedLabels {
    pub connection_epoch: u64,
    pub generation: u64,
    pub labels: Vec<ShellFocusedLabel>,
}

pub(crate) fn validate(value: &ShellFocusedLabels) -> Result<(), InvalidRecord> {
    let require = |ok: bool, field| ok.then_some(()).ok_or(InvalidRecord(field));
    require(
        value.connection_epoch != 0 && value.generation != 0,
        "focused labels identity",
    )?;
    require(
        value.labels.len() <= SOPHIA_SHELL_MAX_FOCUSED_LABELS,
        "focused label count",
    )?;
    require(
        value
            .labels
            .iter()
            .all(|row| row.output.raw() != 0 && row.output_generation != 0)
            && unique::<SOPHIA_SHELL_MAX_FOCUSED_LABELS>(
                value.labels.iter().map(|row| row.output.raw()),
            ),
        "focused label output",
    )?;
    require(
        value
            .labels
            .iter()
            .filter_map(|row| row.label.as_ref())
            .all(|label| {
                !label.text.is_empty()
                    && crate::shell_launcher_text_valid(&label.text, MAX_CHROME_LABEL_LEN)
            }),
        "focused label text",
    )
}
