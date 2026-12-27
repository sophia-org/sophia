//! A link to an application's images with nothing behind it.
#![cfg(test)]
use super::*;

impl ImageLink {
    /// The link, where its events come from, and where its commands go.
    pub(crate) fn pair(
        wake: sophia_9p::unix::Wake,
    ) -> (
        Self,
        Sender<(ClientAdmissionContext, ImageEvent)>,
        Receiver<ImageCommand>,
    ) {
        let (sender, events) = channel();
        let (commands, receiver) = channel();
        let link = Self {
            events,
            commands,
            wake,
        };
        (link, sender, receiver)
    }
}
