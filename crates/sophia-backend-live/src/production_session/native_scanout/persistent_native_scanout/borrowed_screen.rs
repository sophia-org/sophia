//! Tells a screen that could not borrow a renderer from every other failure.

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
