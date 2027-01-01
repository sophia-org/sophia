//! One owner for the bar, its popout and every picture of both.
use crate::{
    launch::{Error, Launch, stopping},
    pictures::{Picture, Pictures, Use},
    rest::rest,
    scene,
};
use sophia_shell_client::{
    Admission, ClientContentCandidate, ContentActionDispatch, ContentLifecycle, Custody,
    FrameStream, FrameStreamState, JournalRecord, RingUpload, ShellConnection, Ticket,
};
use sophia_shell_protocol::{
    shell_files::{
        ShellFileKind, ShellFrameCommit, ShellFrameRecord, ShellFrameRetire, ShellFrameStreamKey,
    },
    *,
};
use std::time::{Duration, Instant};

const REPLY: Duration = Duration::from_secs(5);
const POPOUT_SIZE: (u32, u32) = (240, 160);
// Allocation requests, their answers and frame outcomes.
const CREATE: u16 = 1;
const RELEASE: u16 = 3;
const GRANTED: u16 = 1;
const REFUSED: u16 = 2;
const RELEASED: u16 = 3;
const INVALIDATED: u16 = 4;
const PREPARED: u16 = 1;
const PRESENTED: u16 = 2;
const REJECTED: u16 = 3;

struct Popout {
    grant: ContentAllocationResult,
    /// Session took the space back, so there is nothing to give up.
    dismissed: bool,
}

struct Panel {
    connection: ShellConnection,
    lifecycle: ContentLifecycle,
    stream: FrameStream,
    limits: ContentLimits,
    facts: ContentOutputFacts,
    bar: ContentAllocationResult,
    popout: Option<Popout>,
    /// The request that Session has not answered, and when to give up on it.
    asked: Option<(ContentAllocationRequest, Instant)>,
    pictures: Pictures,
    loan: Option<(u64, usize)>,
    /// The bar and popout pictures of the frame that Session is deciding on.
    frame: Option<(usize, Option<usize>)>,
    tickets: Vec<Ticket>,
    open: bool,
    next: u64,
    generation: u64,
    epoch: u64,
    #[cfg(feature = "experimental-target-pointer")]
    slider: crate::slider::Slider,
}

pub fn run(launch: Launch) -> Result<(), Error> {
    let Launch {
        mut connection,
        source,
        thickness,
        _channel,
        _pins,
    } = launch;
    let limits = match receive(&mut connection)? {
        ShellContentRecord::Limits(limits) => limits,
        _ => return Err("Session did not start with its limits".into()),
    };
    #[cfg(not(feature = "experimental-target-pointer"))]
    limits.validate().map_err(|e| format!("limits: {e:?}"))?;
    let facts = match receive(&mut connection)? {
        ShellContentRecord::OutputFacts(facts) => facts,
        _ => return Err("Session did not describe the outputs".into()),
    };
    let [output] = facts.outputs.as_slice() else {
        return Err("this profile needs exactly one output".into());
    };
    #[cfg(not(feature = "experimental-target-pointer"))]
    let lifecycle = ContentLifecycle::new(limits.clone());
    #[cfg(feature = "experimental-target-pointer")]
    let lifecycle =
        ContentLifecycle::with_pointer_limits(connection.pointer_limits().ok_or("no limits")?);
    let mut lifecycle = lifecycle.map_err(|e| format!("{e:?}"))?;
    lifecycle
        .dispatch(
            TransactionId::from_raw(1),
            ShellContentRecord::OutputFacts(facts.clone()),
        )
        .map_err(|e| format!("{e:?}"))?;
    let request = ContentAllocationRequest {
        grant: limits.grant,
        output: output.output,
        allocation_request_id: 1,
        operation: CREATE,
        role: 1,
        edge: 1,
        prior: Default::default(),
        parent: Default::default(),
        parent_presentation_epoch: 0,
        anchor_parent_rect: Default::default(),
        desired_width: output.local_width,
        desired_height: (thickness * output.scale_denominator / output.scale_numerator).max(1),
        margins: Default::default(),
    };
    connection.enqueue_content(
        TransactionId::from_raw(1),
        &ShellContentRecord::AllocationRequest(request),
    )?;
    let bar = match receive(&mut connection)? {
        ShellContentRecord::AllocationResult(bar) if bar.status == GRANTED => bar,
        other => return Err(format!("Session refused the bar: {other:?}").into()),
    };
    connection.bind_panel_source(source, &bar, facts.facts_generation, Instant::now() + REPLY)?;
    connection.set_automatic_event_delivery(false)?;
    eprintln!("bar granted {}x{}", bar.pixel.width, bar.pixel.height);
    let mut panel = Panel {
        connection,
        lifecycle,
        stream: FrameStream::new(),
        limits,
        facts,
        bar,
        popout: None,
        asked: None,
        pictures: Pictures::new(),
        loan: None,
        frame: None,
        tickets: Vec::new(),
        open: false,
        next: 2,
        generation: 1,
        epoch: 0,
        #[cfg(feature = "experimental-target-pointer")]
        slider: Default::default(),
    };
    while !stopping() {
        panel.connection.poll_io()?;
        panel.check_tickets()?;
        while panel.event()? {}
        #[cfg(feature = "experimental-target-pointer")]
        panel.acknowledge()?;
        let checked = Instant::now();
        panel.advance()?;
        if panel
            .asked
            .as_ref()
            .is_some_and(|(_, until)| Instant::now() >= *until)
        {
            return Err("Session did not answer an allocation request".into());
        }
        let sleep = panel.pictures.sleep(checked, Instant::now());
        rest(&mut panel.connection, panel.facts.facts_generation, sleep)?;
    }
    Ok(())
}

fn receive(connection: &mut ShellConnection) -> Result<ShellContentRecord, Error> {
    let until = Instant::now() + REPLY;
    loop {
        if let Some((_, record)) = connection.poll_content()? {
            return Ok(record);
        }
        if Instant::now() >= until {
            return Err("Session did not answer during startup".into());
        }
        connection.wait_for_io(Duration::from_millis(50))?;
    }
}

impl Panel {
    fn transaction(&mut self) -> TransactionId {
        self.next += 1;
        TransactionId::from_raw(self.next)
    }

    fn admitted(&mut self, admission: Admission) {
        self.tickets.extend(admission.tickets());
    }

    fn send(&mut self, record: ShellContentRecord) -> Result<(), Error> {
        let transaction = self.transaction();
        let admission = self
            .connection
            .enqueue_content_tracked(transaction, &record)?;
        self.admitted(admission);
        Ok(())
    }

    /// Nothing is sent twice, so any submission that Session did not take ends the run.
    fn check_tickets(&mut self) -> Result<(), Error> {
        let connection = &self.connection;
        let mut lost = None;
        self.tickets
            .retain(|ticket| match connection.custody(*ticket) {
                Some(Custody::Queued | Custody::InFlight) => true,
                Some(Custody::Submitted | Custody::Stored) => false,
                other => {
                    lost = Some(format!("Session did not take a record: {other:?}"));
                    false
                }
            });
        lost.map_or(Ok(()), |error| Err(error.into()))
    }

    #[cfg(feature = "experimental-target-pointer")]
    fn acknowledge(&mut self) -> Result<(), Error> {
        while let Some(ack) = self
            .connection
            .pointer_state()
            .and_then(|state| self.slider.next_ack(state))
        {
            let transaction = self.transaction();
            let admission = self
                .connection
                .enqueue_pointer_ack(transaction)?
                .ok_or("no ack was owed")?;
            self.admitted(admission);
            eprintln!("r20 {ack}");
        }
        Ok(())
    }

    fn event(&mut self) -> Result<bool, Error> {
        let Some(event) = self.connection.journal_event() else {
            return Ok(false);
        };
        match event.record {
            JournalRecord::Content(transaction, record) => {
                let record = record.clone();
                self.content(transaction, record)?;
            }
            JournalRecord::Frame(record) => {
                let record = record.clone();
                self.frame_event(record)?;
            }
            // `rest` takes the object itself.
            JournalRecord::ObjectPublished(_) | JournalRecord::IndicatorOutcome(..) => {}
            #[cfg(feature = "experimental-target-pointer")]
            JournalRecord::Pointer(input) => {
                eprintln!("r20 {}", self.slider.heard(input)?);
            }
            _ => return Err("unexpected event".into()),
        }
        self.connection.consume_journal_event()?;
        self.connection.poll_io()?;
        Ok(true)
    }

    fn content(
        &mut self,
        transaction: TransactionId,
        record: ShellContentRecord,
    ) -> Result<(), Error> {
        let seen = self
            .lifecycle
            .dispatch(transaction, record)
            .map_err(|e| format!("event order: {e:?}"))?;
        match seen.record {
            ShellContentRecord::ResourceStatus(status) => {
                if !self.pictures.status(&status, Instant::now())? {
                    eprintln!("picture cancelled reason {}", status.reason);
                }
            }
            ShellContentRecord::ResourceReleased(released) => {
                self.pictures.released(released.resource)?;
            }
            ShellContentRecord::AllocationResult(result) => self.allocation(result)?,
            ShellContentRecord::Action(action)
                if seen.action != Some(ContentActionDispatch::Cancelled) =>
            {
                self.click(
                    &action,
                    seen.action == Some(ContentActionDispatch::Eligible),
                )?;
            }
            _ => {}
        }
        Ok(())
    }

    fn click(&mut self, action: &ContentAction, eligible: bool) -> Result<(), Error> {
        let popout = self
            .popout
            .as_ref()
            .is_some_and(|p| !p.dismissed && p.grant.allocation == action.allocation);
        // A press outside the popout. Session takes the space back by itself.
        let dismissed = popout && action.kind == 2;
        let accepted = eligible && (popout || action.allocation == self.bar.allocation);
        self.send(ShellContentRecord::ActionAck(ContentActionAck {
            grant: action.grant,
            output: action.output,
            candidate_generation: action.candidate_generation,
            presentation_epoch: action.presentation_epoch,
            interaction_generation: action.interaction_generation,
            allocation: action.allocation,
            target_id: action.target_id,
            target_generation: action.target_generation,
            action_id: action.action_id,
            event_id: action.event_id,
            disposition: if accepted || dismissed { 1 } else { 2 },
        }))?;
        if eligible {
            self.lifecycle.finish_action(action.event_id);
        }
        if dismissed {
            self.show(false);
            eprintln!("dismissal asks popout closed");
        }
        if accepted {
            self.pictures.resume(!popout, Instant::now());
            self.show(!popout && !self.open);
            eprintln!(
                "click {} wants popout {}",
                if popout { "popout" } else { "bar" },
                if self.open { "open" } else { "closed" }
            );
        }
        if !accepted && !dismissed {
            eprintln!("click was stale");
        }
        Ok(())
    }

    fn show(&mut self, open: bool) {
        self.pictures.bar_dirty |= self.open != open;
        self.open = open;
    }

    fn allocation(&mut self, result: ContentAllocationResult) -> Result<(), Error> {
        self.pictures.resume(false, Instant::now());
        if result.status == INVALIDATED {
            let popout = self
                .popout
                .as_mut()
                .filter(|p| p.grant.allocation == result.allocation)
                .ok_or("Session took back the bar")?;
            popout.dismissed = true;
            self.connection.release_panel_popout(result.allocation)?;
            self.show(false);
            eprintln!("popout dismissed by Session");
            return Ok(());
        }
        let (request, _) = self.asked.take().ok_or("an answer to no request")?;
        if request.allocation_request_id != result.allocation_request_id {
            return Err("an answer to another request".into());
        }
        match (request.operation, result.status) {
            (CREATE, GRANTED) => {
                self.connection.bind_panel_popout(&result)?;
                eprintln!(
                    "popout granted {}x{}",
                    result.pixel.width, result.pixel.height
                );
                self.popout = Some(Popout {
                    grant: result,
                    dismissed: false,
                });
            }
            (CREATE, REFUSED) => {
                eprintln!("popout refused reason {}", result.reason);
                self.show(false);
            }
            // The release crossed Session's own dismissal. The space is gone.
            (RELEASE, REFUSED) if self.popout.as_ref().is_some_and(|p| p.dismissed) => {}
            (RELEASE, RELEASED) => {
                self.connection.release_panel_popout(result.allocation)?;
                self.popout = None;
                eprintln!("popout released");
            }
            _ => return Err(format!("allocation answer {result:?}").into()),
        }
        Ok(())
    }

    fn frame_event(&mut self, record: ShellFrameRecord) -> Result<(), Error> {
        self.stream.observe(&record)?;
        match record {
            ShellFrameRecord::Outcome {
                transaction,
                outcome,
                ..
            } => {
                let kind = outcome.kind;
                let (reason, epoch) = (outcome.reason, outcome.presentation_epoch);
                self.lifecycle
                    .dispatch(transaction, ShellContentRecord::CandidateOutcome(outcome))
                    .map_err(|e| format!("frame order: {e:?}"))?;
                if kind == PREPARED {
                    return Ok(());
                }
                let (bar, popout) = self.frame.take().ok_or("an outcome for no frame")?;
                if kind != PRESENTED {
                    // Pictures accepted for it are still ours to use or give up.
                    eprintln!("frame not shown reason {reason}");
                    let cleanup = popout.is_none() && self.pictures.list[bar].state == Use::Shown;
                    if cleanup && (kind, reason) == (REJECTED, 11) {
                        self.pictures.cleanup_cancelled(Instant::now());
                    } else {
                        self.pictures.attempt_ended();
                        self.pictures.turned_down(Instant::now());
                    }
                    return Ok(());
                }
                self.pictures.attempt_ended();
                self.epoch = epoch;
                for (i, picture) in self.pictures.list.iter_mut().enumerate() {
                    if i == bar || Some(i) == popout {
                        picture.state = Use::Shown;
                    } else if picture.state == Use::Shown {
                        picture.state = Use::Retiring;
                    }
                }
                eprintln!(
                    "presented {}",
                    if popout.is_some() {
                        "bar and popout"
                    } else {
                        "bar"
                    }
                );
            }
            // The frame crossed the stream's expiry. Its pictures are still ours.
            ShellFrameRecord::Refused {
                transaction,
                grant,
                output,
                candidate_generation,
                request_kind: ShellFileKind::FrameCommit,
                reason,
                ..
            } => {
                let outcome = ContentCandidateOutcome {
                    grant,
                    candidate_generation,
                    output,
                    kind: REJECTED,
                    reason,
                    presentation_epoch: 0,
                    work_area_generation: 0,
                    wm_commit_generation: 0,
                };
                self.lifecycle
                    .dispatch(transaction, ShellContentRecord::CandidateOutcome(outcome))
                    .map_err(|e| format!("frame order: {e:?}"))?;
                self.frame = None;
                self.pictures.attempt_ended();
                self.pictures.turned_down(Instant::now());
                eprintln!("frame refused reason {reason}");
            }
            ShellFrameRecord::Refused { reason, .. } => {
                return Err(format!("Session refused the frame stream: {reason}").into());
            }
            // Session closes a stream that idles. `commit` opens the next one.
            _ => {}
        }
        Ok(())
    }

    /// Take the next step, one at a time: return a loan, show, paint or ask.
    fn advance(&mut self) -> Result<(), Error> {
        if let Some((number, _)) = self.loan {
            if !self.connection.panel_settle(number)? {
                return Ok(());
            }
            self.loan = None;
        }
        if self.frame.is_some() {
            return Ok(());
        }
        // A picture for a popout that has gone will never be shown.
        let live = self.open && self.popout.as_ref().is_some_and(|p| !p.dismissed);
        if !live && let Some(i) = self.pictures.find(true, Use::Ready) {
            let resource = self.pictures.list[i].id;
            self.pictures.list[i].state = Use::Retiring;
            return self.send(ShellContentRecord::ResourceRetire(ContentResourceRetire {
                grant: self.limits.grant,
                resource,
            }));
        }
        let ready = self.pictures.find(false, Use::Ready);
        let bar = ready.or(self.pictures.find(false, Use::Shown));
        let shown = self.pictures.find(true, Use::Shown);
        let fresh = self.pictures.find(true, Use::Ready);
        if let Some(bar) = bar {
            let popout = if live { fresh.or(shown) } else { None };
            // One changed picture in each frame. A closing popout goes first.
            let change = if !live && shown.is_some() {
                self.pictures.find(false, Use::Shown).map(|bar| (bar, None))
            } else if ready.is_some() {
                Some((bar, shown.filter(|_| live)))
            } else if fresh.is_some() {
                Some((bar, popout))
            } else {
                None
            };
            if let Some((bar, popout)) = change {
                return self.commit(bar, popout);
            }
        }
        if self.pictures.bar_dirty && self.paint(false)? {
            self.pictures.bar_dirty = false;
            return Ok(());
        }
        if live && shown.is_none() && self.connection.panel_popout_ready() && self.paint(true)? {
            return Ok(());
        }
        self.settle_popout()
    }

    /// Ask for the popout's space, or give it back once its pictures are gone.
    fn settle_popout(&mut self) -> Result<(), Error> {
        if self.asked.is_some() {
            return Ok(());
        }
        let output = self.bar.output;
        let empty = ContentAllocationRequest {
            grant: self.limits.grant,
            output,
            allocation_request_id: self.next + 1,
            operation: RELEASE,
            role: 2,
            edge: 1,
            prior: Default::default(),
            parent: Default::default(),
            parent_presentation_epoch: 0,
            anchor_parent_rect: Default::default(),
            desired_width: 0,
            desired_height: 0,
            margins: Default::default(),
        };
        let request = match &self.popout {
            None if self.open && self.epoch != 0 && !self.pictures.bar_dirty => {
                ContentAllocationRequest {
                    operation: CREATE,
                    parent: self.bar.allocation,
                    parent_presentation_epoch: self.epoch,
                    anchor_parent_rect: scene::button(self.bar.pixel.width, self.bar.pixel.height),
                    desired_width: POPOUT_SIZE.0,
                    desired_height: POPOUT_SIZE.1,
                    ..empty
                }
            }
            Some(popout)
                if (popout.dismissed || !self.open)
                    && !self
                        .pictures
                        .list
                        .iter()
                        .any(|p| p.popout && p.state != Use::Free) =>
            {
                if popout.dismissed {
                    self.popout = None;
                    return Ok(());
                }
                ContentAllocationRequest {
                    prior: popout.grant.allocation,
                    ..empty
                }
            }
            _ => return Ok(()),
        };
        self.send(ShellContentRecord::AllocationRequest(request.clone()))?;
        self.asked = Some((request, Instant::now() + REPLY));
        Ok(())
    }

    /// Paint one whole surface and lend it. False means no picture is free yet.
    fn paint(&mut self, popout: bool) -> Result<bool, Error> {
        if self.pictures.waiting(Instant::now()) {
            return Ok(false);
        }
        let slot = match self.pictures.find(popout, Use::Free) {
            Some(slot) => {
                self.pictures.list[slot].id.generation += 1;
                slot
            }
            None if self
                .pictures
                .list
                .iter()
                .filter(|p| p.popout == popout)
                .count()
                < 2 =>
            {
                self.pictures.list.push(Picture {
                    id: ContentResourceId {
                        id: self.pictures.list.len() as u64 + 1,
                        generation: 1,
                    },
                    popout,
                    state: Use::Free,
                });
                self.pictures.list.len() - 1
            }
            None => return Ok(false),
        };
        let site = match &self.popout {
            Some(child) if popout => &child.grant,
            _ => &self.bar,
        };
        let (width, height) = (site.pixel.width, site.pixel.height);
        let id = self.pictures.list[slot].id;
        let upload = RingUpload {
            resource: id.id,
            resource_generation: id.generation,
            allocation: site.allocation.id,
            allocation_generation: site.allocation.generation,
            output: site.output.id,
            output_generation: site.output.generation,
            topology_generation: self.facts.facts_generation,
            width,
            height,
        };
        let mut fill = self
            .connection
            .panel_fill(width as usize * height as usize * 4)?;
        let pixels = fill.pixels_mut().map_err(|e| format!("{e:?}"))?;
        scene::paint(pixels, width, height, popout, self.open);
        let number = self.connection.panel_offer(&mut fill, upload)?;
        self.pictures.list[slot].state = Use::Lent;
        self.loan = Some((number, slot));
        Ok(true)
    }

    fn commit(&mut self, bar: usize, popout: Option<usize>) -> Result<(), Error> {
        if self.pictures.waiting(Instant::now()) {
            return Ok(());
        }
        match self.stream.state() {
            FrameStreamState::Closed => {
                let transaction = self.transaction();
                let key = ShellFrameStreamKey {
                    grant: self.limits.grant,
                    output: self.bar.output,
                    allocation: self.bar.allocation,
                    facts_generation: self.facts.facts_generation,
                    stream_id: transaction.raw(),
                };
                let admission = self.stream.open(&mut self.connection, transaction, key)?;
                self.admitted(admission);
                return Ok(());
            }
            FrameStreamState::Open if self.stream.has_credit() => {}
            FrameStreamState::Unknown => return Err("the frame stream was lost".into()),
            _ => return Ok(()),
        }
        let stream = self.stream.key().ok_or("no frame stream")?.stream_id;
        let sites: Vec<_> = [
            Some((&self.bar, bar)),
            self.popout.as_ref().map(|p| &p.grant).zip(popout),
        ]
        .into_iter()
        .flatten()
        .collect();
        let candidate = ContentCandidate {
            grant: self.limits.grant,
            candidate_generation: self.generation,
            output: self.bar.output,
            facts_generation: self.facts.facts_generation,
            pacing_permit: stream,
            interaction_generation: 1,
            surfaces: sites
                .iter()
                .enumerate()
                .map(|(i, (site, _))| ContentSurface {
                    allocation: site.allocation,
                    scale_generation: site.scale_generation,
                    role: i as u16 + 1,
                    edge: 1,
                    margins: site.margins,
                    reservation_extent: if i == 0 { site.pixel.height } else { 0 },
                    parent_surface_index: if i == 0 { u16::MAX } else { 0 },
                    anchor_parent_rect: site.acknowledged_anchor,
                })
                .collect(),
            placements: sites
                .iter()
                .enumerate()
                .map(|(i, (_, picture))| ContentPlacement {
                    resource: self.pictures.list[*picture].id,
                    surface_index: i as u16,
                    destination_x_px: 0,
                    destination_y_px: 0,
                })
                .collect(),
            targets: sites
                .iter()
                .enumerate()
                .map(|(i, (site, _))| ContentTarget {
                    surface_index: i as u16,
                    action_kind: 1,
                    target_id: i as u64 + 1,
                    target_generation: 1,
                    action_id: 1,
                    bounds_px: scene::button(site.pixel.width, site.pixel.height),
                })
                .collect(),
        };
        let old = self
            .pictures
            .list
            .iter()
            .enumerate()
            .find(|(i, p)| p.state == Use::Shown && *i != bar && Some(*i) != popout)
            .map(|(_, p)| p.id);
        let retire = old.map(|resource| ShellFrameRetire {
            transaction: self.transaction(),
            resource,
        });
        let transaction = self.transaction();
        let begin = ContentCandidateBegin {
            grant: candidate.grant,
            candidate_generation: candidate.candidate_generation,
            output: candidate.output,
            facts_generation: candidate.facts_generation,
            pacing_permit: candidate.pacing_permit,
            interaction_generation: candidate.interaction_generation,
            surface_count: candidate.surfaces.len() as u32,
            placement_count: candidate.placements.len() as u32,
            target_count: candidate.targets.len() as u32,
        };
        self.lifecycle
            .register(ClientContentCandidate {
                transaction,
                begin,
                surfaces: candidate.surfaces.clone(),
                targets: candidate.targets.clone(),
            })
            .map_err(|e| format!("frame: {e:?}"))?;
        #[cfg_attr(
            not(feature = "experimental-target-pointer"),
            expect(unused_mut, reason = "only the trial moves the targets out")
        )]
        let mut commit = ShellFrameCommit {
            transaction,
            candidate,
            image: None,
            retire,
        };
        #[cfg(not(feature = "experimental-target-pointer"))]
        let admission = self
            .stream
            .submit(&mut self.connection, &ShellFrameRecord::Commit(commit))?;
        #[cfg(feature = "experimental-target-pointer")]
        let admission = {
            let limits = self.connection.pointer_limits().ok_or("no limits")?;
            let target = commit.candidate.targets.swap_remove(0);
            commit.candidate.targets.clear();
            let row = crate::slider::row(limits, target, &self.bar)?;
            self.stream
                .submit_targets(&mut self.connection, &commit, &[row])?
        };
        self.admitted(admission);
        self.generation += 1;
        self.frame = Some((bar, popout));
        Ok(())
    }
}
