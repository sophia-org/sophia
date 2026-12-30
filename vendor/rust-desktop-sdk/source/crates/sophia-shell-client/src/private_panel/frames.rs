//! Exact two-scene ST1 test. Revision 13 below only selects record layouts.
use super::*;

fn tx(n: u64) -> TransactionId {
    TransactionId::from_raw(1_000_000 + n)
}

fn key(grant: ContentGrant) -> ShellFrameStreamKey {
    ShellFrameStreamKey {
        grant,
        output: OUTPUT,
        allocation: ALLOCATION,
        facts_generation: 1,
        stream_id: 1,
    }
}

fn commit(grant: ContentGrant, n: u64) -> ShellFrameRecord {
    ShellFrameRecord::Commit(ShellFrameCommit {
        transaction: tx(n + 3),
        candidate: ContentCandidate {
            grant,
            output: OUTPUT,
            candidate_generation: n,
            facts_generation: 1,
            pacing_permit: 1,
            interaction_generation: 1,
            surfaces: vec![ContentSurface {
                allocation: ALLOCATION,
                scale_generation: 1,
                role: 1,
                edge: 1,
                margins: Default::default(),
                reservation_extent: HEIGHT,
                parent_surface_index: u16::MAX,
                anchor_parent_rect: Default::default(),
            }],
            placements: vec![ContentPlacement {
                resource: resource(n),
                surface_index: 0,
                destination_x_px: 0,
                destination_y_px: 0,
            }],
            targets: vec![],
        },
        image: None,
        retire: (n == 2).then(|| ShellFrameRetire {
            transaction: tx(6),
            resource: resource(1),
        }),
    })
}

fn encode(h: ShellFileHeader, r: &ShellFrameRecord) -> Result<Vec<u8>> {
    check(
        matches!(
            r,
            ShellFrameRecord::Open { .. }
                | ShellFrameRecord::Close { .. }
                | ShellFrameRecord::Commit(ShellFrameCommit { image: None, .. })
        ) && h.sequence == 0,
        "retained frame requests only",
    )?;
    encode_shell_frame_record(h, r, SHELL_FRAME_REVISION).map_err(|e| codec(e).into())
}

#[derive(Clone, Copy)]
pub(super) enum Notice {
    Opened,
    Prepared(u64),
    Presented(u64),
    Closed,
}

impl Notice {
    pub(super) fn matches(self, grant: ContentGrant, bytes: &[u8]) -> Result<bool> {
        let event = decode_shell_frame_record(
            bytes,
            ShellFileClass::Event,
            SHELL_FRAME_REVISION,
            SHELL_FILE_MAX_CANDIDATE_BYTES,
        )
        .map_err(codec)?;
        let k = key(grant);
        Ok(match (self, event) {
            (
                Self::Opened,
                ShellFrameRecord::Opened {
                    transaction, key, ..
                },
            ) => transaction == tx(3) && key == k,
            (
                Self::Closed,
                ShellFrameRecord::Closed {
                    transaction,
                    key,
                    reason,
                },
            ) => transaction == tx(7) && key == k && reason == 11,
            (
                Self::Prepared(n) | Self::Presented(n),
                ShellFrameRecord::Outcome {
                    transaction,
                    outcome,
                    stream_id,
                    allocation,
                    facts_generation,
                    credit_expires_msec,
                },
            ) => {
                let presented = matches!(self, Self::Presented(_));
                transaction == tx(n + 3)
                    && outcome.grant == grant
                    && outcome.output == k.output
                    && outcome.candidate_generation == n
                    && outcome.work_area_generation != 0
                    && outcome.wm_commit_generation != 0
                    && stream_id == k.stream_id
                    && allocation == k.allocation
                    && facts_generation == k.facts_generation
                    && outcome.kind == if presented { 2 } else { 1 }
                    && (credit_expires_msec != 0) == presented
            }
            _ => false,
        })
    }
}

impl Journal {
    fn frame(&mut self, id: u64, record: ShellFrameRecord) -> Result<()> {
        check(self.mode == Mode::RetainedPair, "frames not selected")?;
        let h = header(self.grant.connection_epoch, id, record.kind());
        self.submit(h, encode(h, &record)?)
    }

    pub(super) fn present(&mut self, n: u64) -> Result<()> {
        let key = key(self.grant);
        if n == 1 {
            self.frame(
                3,
                ShellFrameRecord::Open {
                    transaction: tx(3),
                    key,
                },
            )?;
            self.expect(Expect::Frame(Notice::Opened))?;
        }
        self.frame(n + 3, commit(self.grant, n))?;
        self.expect(Expect::Frame(Notice::Prepared(n)))?;
        self.expect(Expect::Frame(Notice::Presented(n)))?;
        if n == 2 {
            // Only this terminal grants permission for the predecessor return.
            // It can arrive before the Close receipt or after Closed.
            self.retired = 1;
            self.frame(
                6,
                ShellFrameRecord::Close {
                    transaction: tx(7),
                    key,
                },
            )?;
            self.expect(Expect::Frame(Notice::Closed))?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/support/private_panel_frames.rs"]
mod tests;
