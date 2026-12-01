//! What an authority asks the pointer to look like over one of its surfaces.
//!
//! Passive answers. The Session decides which presented surface is under the
//! pointer and whether an application's cursor may be shown at all; the
//! authority decides which cursor that surface asks for at that point.
use std::sync::Arc;

use crate::{SeatId, SurfaceId};

/// The pointer situation an answer was resolved for.
///
/// The Session issues a new generation each time the application surface
/// under the pointer changes, including back to one it was over before, and
/// accepts an answer only for the generation it holds now. An answer for an
/// earlier visit to the same surface is therefore told apart from a current
/// one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityPointerCursorContext {
    pub seat: SeatId,
    pub surface: SurfaceId,
    pub generation: u64,
}

/// A cursor image in the Engine's cursor form: premultiplied `[b, g, r, a]`
/// rows with a hotspot inside the image.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorityCursorImage {
    pub width: u16,
    pub height: u16,
    pub hotspot_x: u16,
    pub hotspot_y: u16,
    pub premultiplied_bgra: Vec<u8>,
}

/// How a cursor looks, as far as the authority can say.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuthorityCursorAppearance {
    /// Pixels the application supplied. Shared, never copied per change.
    Image(Arc<AuthorityCursorImage>),
    /// A standard cursor by name. A role: the Session's configured theme
    /// decides its pixels.
    Named(&'static str),
    /// The application chose a cursor the authority cannot describe. The
    /// Session shows its own.
    Unresolved,
}

/// The cursor one context asks for. Complete in itself: nothing earlier has
/// to have arrived for it to be shown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorityPointerCursor {
    pub context: AuthorityPointerCursorContext,
    /// The authority's identity for the cursor, so an unchanged cursor is
    /// recognised without comparing pixels. Never reused.
    pub identity: u64,
    pub appearance: AuthorityCursorAppearance,
}
