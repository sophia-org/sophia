//! Session keeps a bar through a scanout rebuild. A change in output size
//! or scale removes its frame from composition before the first repaint.
//! Session can still roll the change back until it commits the retiring row.
use super::*;

pub(super) struct OutputBar {
    grant: ContentGrant,
    output: ContentOutputId,
    descriptor: HeadlessOutput,
    held: Option<HeldBar>,
    previous: Option<PresentedContentBinding>,
    resuming: bool,
    retiring: bool,
}

struct HeldBar {
    content: AdmittedShellContent,
    claim: bool,
}

impl OutputBar {
    pub(super) fn matches(&self, grant: ContentGrant, output: ContentOutputId) -> bool {
        self.grant == grant && self.output == output
    }

    pub(super) fn incompatible(&self, owned: &AdmittedShellContent, next: HeadlessOutput) -> bool {
        self.matches(owned.frame.grant, owned.frame.content_output) && self.descriptor != next
    }

    pub(super) fn awaits_first_frame(&self, binding: &PresentedContentBinding) -> bool {
        self.resuming && self.matches(binding.grant, binding.output)
    }

    pub(super) fn blocks_committed_input(
        &self,
        owned: &AdmittedShellContent,
        locked: bool,
    ) -> bool {
        (self.resuming || locked) && self.matches(owned.frame.grant, owned.frame.content_output)
    }

    /// The previous projection supplies continuity only after a new frame
    /// independently proves the same bar visible and its transform current.
    pub(super) fn take_previous(
        &mut self,
        shown: &PresentedContentBinding,
    ) -> Option<PresentedContentBinding> {
        if !self.matches(shown.grant, shown.output) || self.held.is_some() {
            return None;
        }
        self.resuming = false;
        let mut previous = self.previous.take()?;
        if !shown.authority_current {
            return None;
        }
        previous.transform = shown.transform.clone();
        Some(previous)
    }
}

impl LiveProductionVisualRuntime {
    /// Only the Session owner of a published binding can opt this exact bar
    /// into scoped retirement. Other layers keep their ordinary claim checks.
    pub fn register_output_bar(
        &mut self,
        grant: ContentGrant,
        output: ContentOutputId,
        descriptor: HeadlessOutput,
    ) -> Result<(), &'static str> {
        if descriptor.id.raw() != output.id {
            return Err("bar output identity does not match its descriptor");
        }
        if let Some(bar) = self.output_bars.get(&descriptor.id) {
            return if !bar.retiring && bar.matches(grant, output) && bar.descriptor == descriptor {
                Ok(())
            } else {
                Err("old bar binding still owns this output")
            };
        }
        self.output_bars.insert(
            descriptor.id,
            OutputBar {
                grant,
                output,
                descriptor,
                held: None,
                previous: None,
                resuming: false,
                retiring: false,
            },
        );
        Ok(())
    }

    /// The retiring row is published. A full journal can still delay the
    /// candidate's terminal and the release of its exact presentation claim.
    pub fn begin_output_bar_retirement(&mut self, grant: ContentGrant, output: ContentOutputId) {
        if let Some(bar) = self.output_bars.get_mut(&OutputId::from_raw(output.id))
            && bar.matches(grant, output)
        {
            bar.retiring = true;
            bar.previous = None;
        }
    }

    pub(super) fn can_hold_output_bar(&self, key: ShellContentKey, grant: ContentGrant) -> bool {
        let Some(bar) = self.output_bars.get(&key.0) else {
            return false;
        };
        key.1 == LiveShellContentLayer::Shell
            && bar.held.is_none()
            && self.shell_content.get(&key).is_some_and(|owned| {
                owned.frame.grant == grant
                    && bar.matches(grant, owned.frame.content_output)
                    && owned
                        .frame
                        .images
                        .iter()
                        .all(|image| image.output_size_px == bar.descriptor.size)
            })
    }

    pub(super) fn hold_changed_output_bars(&mut self, outputs: &[HeadlessOutput]) {
        for (&id, bar) in &mut self.output_bars {
            let key = (id, LiveShellContentLayer::Shell);
            if !bar.retiring && outputs.contains(&bar.descriptor) {
                // A topology rollback before Session committed a retirement.
                if let Some(held) = bar.held.take() {
                    self.shell_content.insert(key, held.content);
                    if held.claim {
                        self.retained_projection_retirements.insert(key, bar.grant);
                    }
                }
            } else if self
                .shell_content
                .get(&key)
                .is_some_and(|owned| bar.matches(owned.frame.grant, owned.frame.content_output))
            {
                let mut content = self.shell_content.remove(&key).expect("checked frame");
                if self.session_lock.is_some() {
                    content.remove_held_popouts(None);
                }
                let claim = self.retained_projection_retirements.remove(&key).is_some();
                bar.held = Some(HeldBar { content, claim });
            }
        }
    }

    pub(super) fn remember_output_bar_input(&mut self) {
        if self.session_lock.is_some() {
            return;
        }
        for projection in &self.input_projections {
            if let Some(bar) = self.output_bars.get_mut(&projection.output)
                && !bar.retiring
                && let Some(binding) = projection.content.iter().find(|binding| {
                    bar.matches(binding.grant, binding.output) && binding.authority_current
                })
            {
                bar.previous = Some(binding.clone());
            }
        }
    }

    pub(super) fn reproject_output_bars(&mut self) {
        for (&id, bar) in &mut self.output_bars {
            let Some(owned) = self
                .shell_content
                .get_mut(&(id, LiveShellContentLayer::Shell))
            else {
                continue;
            };
            let Some(viewport) = self.outputs.logical_viewport(id) else {
                continue;
            };
            if bar.matches(owned.frame.grant, owned.frame.content_output) && bar.held.is_none() {
                bar.resuming = true;
                owned.transform.viewport = viewport;
                owned.transform.layout_generation = self.content_layout_generation;
                if let Some(ReplacedShellContent(Some(previous))) = &mut owned.unpresented {
                    previous.transform = owned.transform.clone();
                }
                self.retained_projection_pending = true;
            }
        }
    }

    pub(super) fn interrupt_output_bars(&mut self) {
        for bar in self.output_bars.values_mut() {
            bar.previous = None;
            if let Some(held) = &mut bar.held {
                held.content.remove_held_popouts(None);
            }
        }
    }

    pub(super) fn withdraw_held_popout(
        &mut self,
        grant: ContentGrant,
        output: ContentOutputId,
        allocation: ContentAllocationId,
    ) {
        if let Some(bar) = self.output_bars.get_mut(&OutputId::from_raw(output.id))
            && bar.matches(grant, output)
            && let Some(held) = &mut bar.held
        {
            held.content.remove_held_popouts(Some(allocation));
        }
    }

    pub(super) fn revoke_output_bars(&mut self, grant: ContentGrant) -> usize {
        let mut removed = 0;
        self.output_bars.retain(|_, bar| {
            if bar.grant != grant {
                return true;
            }
            removed += usize::from(bar.held.as_ref().is_some_and(|held| held.claim));
            false
        });
        removed
    }
}
