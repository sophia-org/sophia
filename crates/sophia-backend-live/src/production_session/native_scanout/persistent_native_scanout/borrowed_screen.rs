//! Tells a screen that could not borrow a renderer from every other failure.

use super::*;

/// A screen that draws on another card's GPU could not be set up. The other
/// screens had no part in it, so a session may go on without this one.
#[derive(Debug)]
pub struct LiveBorrowedScreenRefusal(Box<dyn std::error::Error>);

impl LiveBorrowedScreenRefusal {
    pub fn new(cause: impl Into<Box<dyn std::error::Error>>) -> Self {
        Self(cause.into())
    }
}

impl std::fmt::Display for LiveBorrowedScreenRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "a screen without its own GPU was refused: {}",
            self.0
        )
    }
}

impl std::error::Error for LiveBorrowedScreenRefusal {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.0.as_ref())
    }
}

/// A screen that draws on another card's GPU gave no first picture: its renderer
/// did not start, or its frame was refused before any commit.
#[derive(Debug)]
pub struct LiveBorrowedPictureRefusal {
    pub head: RenderHeadId,
    cause: Box<dyn std::error::Error>,
    /// What went wrong while the start was undone, if anything did.
    pub cleanup: Option<String>,
}

impl LiveBorrowedPictureRefusal {
    pub fn new(head: RenderHeadId, cause: impl Into<Box<dyn std::error::Error>>) -> Self {
        Self {
            head,
            cause: cause.into(),
            cleanup: None,
        }
    }
}

impl std::fmt::Display for LiveBorrowedPictureRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "the first picture of head {}, a screen without its own GPU, was refused: {}",
            self.head.raw(),
            self.cause
        )?;
        self.cleanup
            .as_ref()
            .map_or(Ok(()), |cleanup| write!(formatter, "; {cleanup}"))
    }
}

impl std::error::Error for LiveBorrowedPictureRefusal {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.cause.as_ref())
    }
}

/// Names the head of a failed first picture if it borrows its renderer. Every
/// other head's error stays as it is.
fn blame_first_picture<T>(
    borrowed: bool,
    head: RenderHeadId,
    result: Result<T, Box<dyn std::error::Error>>,
) -> Result<T, Box<dyn std::error::Error>> {
    result.map_err(|error| {
        if borrowed {
            LiveBorrowedPictureRefusal::new(head, error).into()
        } else {
            error
        }
    })
}

impl LiveProductionNativeScanout {
    /// One record for each failed preparation, in the ordinary log.
    pub(super) fn report_scanout_refusal(
        &self,
        index: usize,
        refusal: sophia_renderer_live::LiveScanoutRefusal,
    ) {
        let head = &self.heads[index];
        let record = refusal.record(head.output.id.raw(), head.head.raw());
        tracing::warn!(target: "sophia_scanout_evidence", "{record}");
    }

    /// Records that a head's renderer did not start, and names the head if it
    /// borrows that renderer.
    pub(super) fn blame_renderer_start(
        &self,
        index: usize,
        started: Result<(), Box<dyn std::error::Error>>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Err(error) = &started {
            let errno = error
                .downcast_ref::<std::io::Error>()
                .and_then(std::io::Error::raw_os_error);
            self.report_scanout_refusal(
                index,
                sophia_renderer_live::LiveScanoutRefusal::new(
                    sophia_renderer_live::LiveScanoutRefusalReason::RendererStartFailed,
                    errno,
                ),
            );
        }
        self.blame_borrowed_picture(index, started)
    }

    pub(super) fn blame_borrowed_picture<T>(
        &self,
        index: usize,
        result: Result<T, Box<dyn std::error::Error>>,
    ) -> Result<T, Box<dyn std::error::Error>> {
        blame_first_picture(
            self.exporters[index].borrows_renderer(),
            self.heads[index].head,
            result,
        )
    }
}

/// Marks an error of a screen that borrows its renderer, and no other error.
pub(super) fn blame_borrowed<T, E: Into<Box<dyn std::error::Error>>>(
    borrowed: bool,
    result: Result<T, E>,
) -> Result<T, Box<dyn std::error::Error>> {
    result.map_err(|error| {
        if borrowed {
            LiveBorrowedScreenRefusal::new(error).into()
        } else {
            error.into()
        }
    })
}

#[path = "../../../../tests/support/borrowed_screen.rs"]
mod tests;
