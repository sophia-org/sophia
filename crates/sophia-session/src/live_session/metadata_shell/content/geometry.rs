//! Logical extents for the shell. Only Session sees the desktop positions.
use sophia_engine::HeadlessOutput;
#[cfg(feature = "experimental-output-bindings")]
use sophia_protocol::{ContentGrant, ContentOutputFacts};
use sophia_protocol::{ContentOutputFactsEntry, ContentOutputId};

/// The wire extent is physical. Round outward to logical WM bounds using the
/// allocation's acknowledged scale, even after a topology change.
pub(super) fn logical_reservation(
    edge: u16,
    extent: u32,
    numerator: u32,
    denominator: u32,
) -> Result<sophia_protocol::ShellV1WorkAreaReservation, &'static str> {
    use sophia_protocol::ShellV1ReservationEdge;
    let edge = match edge {
        1 => ShellV1ReservationEdge::Top,
        2 => ShellV1ReservationEdge::Right,
        3 => ShellV1ReservationEdge::Bottom,
        4 => ShellV1ReservationEdge::Left,
        _ => return Err("content reservation has an invalid edge"),
    };
    if numerator == 0 || denominator == 0 {
        return Err("content reservation has an invalid scale");
    }
    let logical = (u64::from(extent) * u64::from(denominator)).div_ceil(u64::from(numerator));
    let thickness_px =
        u16::try_from(logical).map_err(|_| "content reservation exceeds protocol range")?;
    Ok(sophia_protocol::ShellV1WorkAreaReservation { edge, thickness_px })
}

/// Return the logical viewport and whether placement can address every pixel.
/// The viewport follows wm_output_bounds. Only exact rows can grant a surface.
pub(super) fn logical_output(
    generation: u64,
    previous: &[ContentOutputFactsEntry],
    output: HeadlessOutput,
) -> Result<(ContentOutputFactsEntry, bool), &'static str> {
    let scale = i32::try_from(output.scale).map_err(|_| "content output scale is too large")?;
    if scale == 0 || output.size.width <= 0 || output.size.height <= 0 {
        return Err("content output has no exact integer logical extent");
    }
    let exact = output.size.width % scale == 0 && output.size.height % scale == 0;
    let previous = previous
        .iter()
        .find(|entry| entry.output.id == output.id.raw());
    // Output and scale each keep the generation of the facts that introduced them.
    let scale_generation = match previous {
        Some(entry) if entry.scale_numerator == output.scale => entry.scale_generation,
        _ => generation
            .checked_add(1)
            .ok_or("shell content facts generation exhausted")?,
    };
    Ok((
        ContentOutputFactsEntry {
            output: ContentOutputId {
                id: output.id.raw(),
                generation: previous.map_or(scale_generation, |entry| entry.output.generation),
            },
            local_width: u32::try_from((output.size.width / scale).max(1))
                .map_err(|_| "content output width is not representable")?,
            local_height: u32::try_from((output.size.height / scale).max(1))
                .map_err(|_| "content output height is not representable")?,
            scale_numerator: output.scale,
            scale_denominator: 1,
            scale_generation,
        },
        exact,
    ))
}

#[cfg(feature = "experimental-output-bindings")]
pub(super) struct BindingProjection {
    pub facts: ContentOutputFacts,
    // A change of one physical pixel can change eligibility without changing
    // the logical extent or scale. It still needs a bindings publication.
    pub unsupported: Vec<ContentOutputId>,
}

#[cfg(feature = "experimental-output-bindings")]
impl BindingProjection {
    /// An affected binding loses input before publication. Use its own key
    /// even when a later incarnation already has the same numeric output id.
    pub fn interruption(
        &self,
        previous: &[ContentOutputFactsEntry],
        output: ContentOutputId,
    ) -> Option<u16> {
        let Some(row) = self.facts.outputs.iter().find(|row| row.output == output) else {
            return Some(7);
        };
        (!previous.contains(row) || self.unsupported.contains(&output)).then_some(6)
    }

    pub fn eligibility(&self, row: &ContentOutputFactsEntry) -> sophia_runtime::OutputEligibility {
        if self.unsupported.contains(&row.output) {
            sophia_runtime::OutputEligibility::UnsupportedScale
        } else {
            sophia_runtime::OutputEligibility::Eligible
        }
    }
}

#[cfg(feature = "experimental-output-bindings")]
pub(super) fn project(
    grant: ContentGrant,
    generation: u64,
    previous: &[ContentOutputFactsEntry],
    heads: &[HeadlessOutput],
) -> Result<BindingProjection, &'static str> {
    let mut outputs = Vec::with_capacity(heads.len());
    let mut unsupported = Vec::new();
    for &head in heads {
        let (row, exact) = logical_output(generation, previous, head)?;
        if !exact {
            unsupported.push(row.output);
        }
        outputs.push(row);
    }
    outputs.sort_unstable_by_key(|row| row.output.id);
    unsupported.sort_unstable();
    let facts_generation = if generation != 0 && previous == outputs {
        generation
    } else {
        generation
            .checked_add(1)
            .ok_or("shell content facts generation exhausted")?
    };
    Ok(BindingProjection {
        facts: ContentOutputFacts {
            grant,
            facts_generation,
            outputs,
        },
        unsupported,
    })
}
