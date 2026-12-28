//! Bounded validation on immutable CPU storage. No owner-loop scan.
use super::ContentStoreError;
use sophia_linux_peer::SealedMapping;

/// Default validation unit; an owner may publish a smaller byte budget.
pub const ISB_PIXEL_VALIDATION_BYTES: usize = 65_536;

pub struct CpuPixelValidation {
    backing: ImmutableCpuPixels,
    checked: usize,
    failed: bool,
    opaque: bool,
}

/// Only the complete premultiplied-pixel scan can construct this value.
pub struct ValidatedCpuPixels {
    backing: ImmutableCpuPixels,
    opaque: bool,
}

/// Existing sealed-ISB entry point; owned-copy admission uses its own source type.
pub type IsbPixelValidation = CpuPixelValidation;
/// Compatibility name for the existing sealed-ISB completion API.
pub type ValidatedIsbPixels = ValidatedCpuPixels;

enum ImmutableCpuPixels {
    Sealed(SealedMapping),
    Owned(Box<[u8]>),
}

impl ImmutableCpuPixels {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Sealed(mapping) => mapping.bytes(),
            Self::Owned(bytes) => bytes,
        }
    }
}

impl ValidatedCpuPixels {
    pub fn bytes(&self) -> &[u8] {
        self.backing.bytes()
    }

    /// Every four-byte pixel in this backing has alpha 255, including padding.
    pub const fn opaque(&self) -> bool {
        self.opaque
    }

    /// Transfer validated backing to an immutable consumer lease without a
    /// pixel copy. This does not grant presentation or release accounting.
    pub fn into_shared(self) -> crate::SharedPixels {
        match self.backing {
            ImmutableCpuPixels::Sealed(mapping) => crate::SharedPixels::isb(mapping),
            ImmutableCpuPixels::Owned(bytes) => crate::SharedPixels::owned(bytes),
        }
    }
}

impl CpuPixelValidation {
    pub fn new(mapping: SealedMapping) -> Result<Self, ContentStoreError> {
        Self::from_backing(ImmutableCpuPixels::Sealed(mapping))
    }

    /// Consume a Session-owned copy. No producer mapping or mutable alias may
    /// enter here. This supplies pixel validation, not ring admission or budget
    /// authorization: the caller must reserve resource/worker credit first.
    pub fn from_owned(bytes: Box<[u8]>) -> Result<Self, ContentStoreError> {
        Self::from_backing(ImmutableCpuPixels::Owned(bytes))
    }

    fn from_backing(backing: ImmutableCpuPixels) -> Result<Self, ContentStoreError> {
        if !backing.bytes().len().is_multiple_of(4) {
            return Err(ContentStoreError::Malformed);
        }
        Ok(Self {
            backing,
            checked: 0,
            failed: false,
            opaque: true,
        })
    }

    /// Runs at most one bounded unit. The worker checks cancellation and the
    /// wall-clock deadline between calls; progress never renews that deadline.
    pub fn step(&mut self) -> Result<bool, ContentStoreError> {
        self.step_with_budget(ISB_PIXEL_VALIDATION_BYTES)
    }

    /// Honor even a budget smaller than one pixel. The immutable alpha byte
    /// may be inspected before its colour components have all been visited.
    pub fn step_with_budget(&mut self, bytes: usize) -> Result<bool, ContentStoreError> {
        if bytes == 0 {
            return Err(ContentStoreError::Malformed);
        }
        if self.failed {
            return Err(ContentStoreError::Malformed);
        }
        let end = self
            .checked
            .saturating_add(bytes.min(ISB_PIXEL_VALIDATION_BYTES))
            .min(self.backing.bytes().len());
        let pixels = self.backing.bytes();
        let Some(opaque) = valid_unit(pixels, self.checked, end) else {
            self.failed = true;
            return Err(ContentStoreError::Malformed);
        };
        self.opaque &= opaque;
        self.checked = end;
        Ok(end == self.backing.bytes().len())
    }

    pub fn finish(self) -> Result<ValidatedCpuPixels, ContentStoreError> {
        if self.failed || self.checked != self.backing.bytes().len() {
            return Err(ContentStoreError::Incomplete);
        }
        Ok(ValidatedCpuPixels {
            backing: self.backing,
            opaque: self.opaque,
        })
    }
}

/// `None` when a pixel in the unit is not premultiplied; otherwise whether every
/// pixel the unit touched is opaque.
pub(crate) fn valid_unit(pixels: &[u8], start: usize, end: usize) -> Option<bool> {
    // A budget may split a pixel. Only its alpha can be read beyond the unit;
    // colour components outside the unit must wait for a later step.
    let head_end = (start + (4 - start % 4) % 4).min(end);
    if (start..head_end).any(|i| pixels[i] > pixels[i | 3]) {
        return None;
    }
    let (whole, tail) = pixels[head_end..end].as_chunks::<4>();
    // Fixed-size arrays expose a constant trip count to the vectorizer. Test
    // accumulated validity per block; failure leaves the unit uncommitted.
    let (blocks, remainder) = whole.as_chunks::<16>();
    // Prove opacity once per bounded unit so the fallback keeps its vector loop.
    let common = whole
        .iter()
        .fold(u32::MAX, |bits, pixel| bits & u32::from_le_bytes(*pixel));
    if common >> 24 != 255 {
        for block in blocks {
            let mut valid = true;
            for &[b, g, r, a] in block {
                valid &= (b <= a) & (g <= a) & (r <= a);
            }
            if !valid {
                return None;
            }
        }
        if remainder
            .iter()
            .any(|&[b, g, r, a]| b > a || g > a || r > a)
        {
            return None;
        }
    }
    let tail_start = end - tail.len();
    if !(tail_start..end).all(|i| pixels[i] <= pixels[i | 3]) {
        return None;
    }
    // Whole pixels are opaque when `common` kept every alpha bit; a split
    // pixel is judged by its alpha byte, which is always inside the slice.
    Some(
        common >> 24 == 255
            && (start..head_end)
                .chain(tail_start..end)
                .all(|i| pixels[i | 3] == 255),
    )
}
