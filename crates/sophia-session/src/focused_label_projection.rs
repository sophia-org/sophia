//! Project each output's committed focus onto one read-only label for a bar.
//!
//! Pure, like `shell_indicator_projection`: it opens no transport and reads no
//! session state. Not yet called by the live session, because the shell wire
//! has no record to carry the result (t043).
//!
//! The result names an output and text. It never names the window, so two
//! windows with the same label are one publication.

use sophia_protocol::{
    DisplayLabel, MAX_CHROME_LABEL_LEN, MetadataDisclosure, OutputId, POLICY_MAX_OUTPUTS,
    PolicyOutputSnapshot, SurfaceId, shell_launcher_text_valid,
};

/// What the operator lets one granted component show.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FocusedLabelSetting {
    None,
    #[default]
    Class,
    Title,
}

/// What the broker currently discloses about one window.
#[derive(Clone, Copy, Debug)]
pub struct DisclosedIdentity<'a> {
    /// The broker's current rule for this window.
    pub ceiling: MetadataDisclosure,
    /// The descriptor label. Under `Full` it may be a title.
    pub label: Option<&'a DisplayLabel>,
    /// The class on its own. Broker files revision 2 cannot carry it, so it
    /// is absent today and a class setting under `Full` shows nothing.
    pub class: Option<&'a DisplayLabel>,
}

impl<'a> DisclosedIdentity<'a> {
    fn select(self, setting: FocusedLabelSetting) -> Option<&'a DisplayLabel> {
        use {FocusedLabelSetting as Setting, MetadataDisclosure as Ceiling};
        match (setting, self.ceiling) {
            (Setting::None, _) | (_, Ceiling::None) => None,
            // Under this rule the descriptor label can only be the class.
            (_, Ceiling::ClassOnly) => self.label,
            // Never the descriptor label: nothing says it is not the title.
            (Setting::Class, Ceiling::Full) => self.class,
            (Setting::Title, Ceiling::Full) => self.label,
        }
        // The text comes from an application. One the shell wire would refuse
        // must read as absent, or a window title could end the bar.
        .filter(|label| {
            !label.text.is_empty() && shell_launcher_text_valid(&label.text, MAX_CHROME_LABEL_LEN)
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FocusedLabel {
    pub output: OutputId,
    pub output_generation: u64,
    pub label: Option<DisplayLabel>,
}

/// A complete replacement: one row per current output, absence included.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FocusedLabelPublication {
    pub connection_epoch: u64,
    pub generation: u64,
    pub labels: Vec<FocusedLabel>,
}

/// Why an update was not recorded. The next update starts from current facts.
#[derive(Debug, Eq, PartialEq)]
pub enum FocusedLabelError<E> {
    /// More outputs than Engine admits to a scene.
    TooManyOutputs,
    GenerationExhausted,
    /// The publisher refused, and the reader still has the earlier labels.
    Publish(E),
}

/// One component connection's view. A reconnect starts a new one.
///
/// The grant and setting are fixed for the connection. Revoking them means
/// ending the connection: this type cannot withdraw labels already published.
#[derive(Debug)]
pub struct FocusedLabelState {
    connection_epoch: u64,
    grant: Option<FocusedLabelSetting>,
    /// What the reader has: only a publication its publisher accepted.
    last: Option<FocusedLabelPublication>,
}

impl FocusedLabelState {
    /// `grant` is absent unless the operator granted this component labels.
    pub fn new(connection_epoch: u64, grant: Option<FocusedLabelSetting>) -> Self {
        Self {
            connection_epoch,
            grant,
            last: None,
        }
    }

    /// Publishes the current labels when they differ from the last accepted
    /// ones, and returns whether it did.
    ///
    /// A refused publication is not recorded or queued. Calling again compares
    /// current facts with what the reader has, so a refused clear is retried
    /// and newer focus replaces it.
    ///
    /// `identity` is asked about the window focused now. When it has no answer
    /// the label is absent; the previous window's text is never kept.
    pub fn update<'a, E>(
        &mut self,
        outputs: &[PolicyOutputSnapshot],
        identity: impl Fn(SurfaceId) -> Option<DisclosedIdentity<'a>>,
        publish: impl FnOnce(&FocusedLabelPublication) -> Result<(), E>,
    ) -> Result<bool, FocusedLabelError<E>> {
        let Some(setting) = self.grant else {
            return Ok(false);
        };
        if outputs.len() > POLICY_MAX_OUTPUTS {
            return Err(FocusedLabelError::TooManyOutputs);
        }
        let rows = || {
            outputs.iter().map(|output| {
                let label = output.focus.and_then(&identity);
                (output, label.and_then(|identity| identity.select(setting)))
            })
        };
        // Compared borrowed: this runs every owner turn.
        if self.last.as_ref().is_some_and(|last| {
            last.labels.len() == outputs.len()
                && last
                    .labels
                    .iter()
                    .zip(rows())
                    .all(|(old, (output, label))| {
                        old.output == output.output
                            && old.output_generation == output.generation
                            && old.label.as_ref() == label
                    })
        }) {
            return Ok(false);
        }
        let generation = self
            .last
            .as_ref()
            .map_or(0, |last| last.generation)
            .checked_add(1)
            .ok_or(FocusedLabelError::GenerationExhausted)?;
        let labels = rows()
            .map(|(output, label)| FocusedLabel {
                output: output.output,
                output_generation: output.generation,
                label: label.cloned(),
            })
            .collect();
        let next = FocusedLabelPublication {
            connection_epoch: self.connection_epoch,
            generation,
            labels,
        };
        publish(&next).map_err(FocusedLabelError::Publish)?;
        self.last = Some(next);
        Ok(true)
    }
}
