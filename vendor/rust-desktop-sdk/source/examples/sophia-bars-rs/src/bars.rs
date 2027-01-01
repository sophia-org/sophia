//! What is on each output, and the next step for each of them.
use sophia_shell_client::{
    Ask, BindingState, Change, Custody, LoanEnd, OutputBinding, OwnedRingSlotFill, PointerInput,
    Scene, ShellClientError, ShellConnection, Ticket, Want,
};
use sophia_shell_protocol::shell_files::{ShellFileKind, ShellFrameRecord};
use sophia_shell_protocol::*;
use std::{
    collections::VecDeque,
    io::Write,
    time::{Duration, Instant},
};

pub type Error = Box<dyn std::error::Error>;

const BAR_HEIGHT: u32 = 24;
const POPOUT: (u32, u32) = (200, 120);
const CONSUMED: u16 = 1;
const STALE: u16 = 2;
/// Session was taking the popout away.
const CANCELLED: u16 = 11;
/// After a cancelled removal of the popout.
const RETRY: Duration = Duration::from_secs(1);
/// By source, as 0xRRGGBB.
const PALETTES: [[u32; 4]; 3] = [
    [0x102040, 0x2060a0, 0x40a0e0, 0xa0e0ff],
    [0x401020, 0xa02060, 0xe040a0, 0xffa0e0],
    [0x204010, 0x60a020, 0xa0e040, 0xe0ffa0],
];

/// One whole line in one write.
pub fn line(text: &str) {
    let _ = std::io::stderr().write_all(format!("{text}\n").as_bytes());
}

/// Fills a whole picture. `repaints` is none for a popout.
fn draw(pixels: &mut [u8], width: u32, source: u32, repaints: Option<u32>) {
    let palette = &PALETTES[source as usize - 1];
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i as u32 % width, i as u32 / width);
        let tone = match repaints {
            Some(n) => (x / 32 + y / 8 + n) % 4,
            None => 3 * ((x / 20 + y / 20) % 2),
        };
        pixel.copy_from_slice(&(palette[tone as usize] | 0xff00_0000).to_le_bytes());
    }
}

/// None if the connection is not ready for it: try again after more events.
fn later<T>(result: Result<T, ShellClientError>) -> Result<Option<T>, Error> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(ShellClientError::QueueSaturated | ShellClientError::InvalidArgument(_)) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Where the newest picture of a bar or the popout is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stage {
    Want,
    Lent,
    Ready,
    Flight,
    Shown,
    /// It only waits for its `ResourceReleased`.
    Gone,
}

struct Surface {
    grant: Option<ContentAllocationResult>,
    stage: Stage,
    /// Painted, and not offered yet.
    fill: Option<OwnedRingSlotFill>,
}

impl Surface {
    fn new() -> Self {
        Self {
            grant: None,
            stage: Stage::Want,
            fill: None,
        }
    }

    fn is(&self, allocation: ContentAllocationId) -> bool {
        let grant = self.grant.as_ref();
        grant.is_some_and(|grant| grant.allocation == allocation)
    }

    /// Paints and offers the picture that is wanted.
    fn lend(
        &mut self,
        connection: &mut ShellConnection,
        source: u32,
        repaints: Option<u32>,
    ) -> Result<(), Error> {
        let Some(grant) = self.grant.as_ref().filter(|_| self.stage == Stage::Want) else {
            return Ok(());
        };
        if self.fill.is_none() {
            let Some(mut fill) = later(connection.paint_pixels(grant.allocation.id))? else {
                return Ok(());
            };
            let pixels = fill.pixels_mut().map_err(|error| format!("{error:?}"))?;
            draw(pixels, grant.pixel.width, source, repaints);
            self.fill = Some(fill);
        }
        let Some(fill) = &mut self.fill else {
            return Ok(());
        };
        match connection.offer_pixels(fill) {
            Ok(_) => {
                self.fill = None;
                self.stage = Stage::Lent;
            }
            Err(ShellClientError::QueueSaturated) => {}
            // The target has changed, so it is painted again if it is wanted.
            Err(ShellClientError::InvalidArgument(_)) => self.give_up(connection)?,
            Err(error) => return Err(error.into()),
        }
        Ok(())
    }

    fn give_up(&mut self, connection: &mut ShellConnection) -> Result<(), Error> {
        if let Some(mut fill) = self.fill.take() {
            connection.abort_pixels(&mut fill)?;
        }
        Ok(())
    }
}

struct Bar {
    output: ContentOutputId,
    binding: u64,
    source: u32,
    request: u64,
    surface: Surface,
    /// Painted so far, without the first picture.
    repaints: u32,
    /// Clicks that are answered and not painted yet.
    clicks: u32,
    flight: Option<Change>,
    /// Offers that Session cancelled since the last accepted picture. From two on
    /// each click allows one more.
    cancelled: u32,
    /// Session cancelled the scene with the accepted picture, as it does when the
    /// lock comes. Only a click on this bar commits that picture again.
    waits: bool,
    /// Session cancelled the scene that takes the popout away. Until then this bar
    /// commits nothing, opens no stream and is not painted again.
    pause: Option<Instant>,
    /// A click brought the last attempt forward. None may shorten the next pause.
    early: bool,
    /// Of the last scene that was presented, or 0.
    epoch: u64,
}

struct Popout {
    binding: u64,
    /// Of the request that has no answer yet: the first, or the release.
    request: Option<u64>,
    surface: Surface,
    /// Held by Session from its acceptance to its release.
    picture: Option<ContentResourceId>,
    closing: bool,
}

impl Popout {
    /// Session may have returned the picture already.
    fn settle(&mut self, stage: Stage) {
        let held = self.picture.is_some();
        self.surface.stage = if held { stage } else { Stage::Gone };
    }
}

pub struct Bars {
    connection: ShellConnection,
    say: fn(&str),
    now: fn() -> Instant,
    facts: Option<ContentOutputFacts>,
    rows: Vec<OutputBinding>,
    bars: Vec<Bar>,
    popout: Option<Popout>,
    /// The binding that wants a popout next.
    wish: Option<u64>,
    actions: VecDeque<ContentAction>,
    tickets: Vec<(Ticket, u64)>,
    /// Refusals, by binding. They are no error if it is not Bound any more.
    trouble: Vec<(u64, String)>,
    requests: u64,
    checked: bool,
}

pub fn run(connection: ShellConnection, stopping: fn() -> bool) -> Result<(), Error> {
    let mut bars = Bars::new(connection, line, Instant::now);
    while !stopping() {
        if !bars.step()? {
            return Ok(());
        }
        match bars.connection.wait_for_io(bars.wait()) {
            Ok(()) => {}
            Err(ShellClientError::PeerClosed) => return Ok(()),
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

impl Bars {
    pub fn new(connection: ShellConnection, say: fn(&str), now: fn() -> Instant) -> Self {
        Self {
            connection,
            say,
            now,
            facts: None,
            rows: Vec::new(),
            bars: Vec::new(),
            popout: None,
            wish: None,
            actions: VecDeque::new(),
            tickets: Vec::new(),
            trouble: Vec::new(),
            requests: 0,
            checked: false,
        }
    }

    /// Until the next attempt to take the popout away, or a look at the signals.
    pub fn wait(&self) -> Duration {
        let now = (self.now)();
        let due = self.bars.iter().filter_map(|bar| bar.pause);
        let left = due.map(|due| due.saturating_duration_since(now));
        left.fold(Duration::from_secs(1), Duration::min)
    }

    /// Takes everything that came and does what it allows. False once Session
    /// has closed the connection.
    pub fn step(&mut self) -> Result<bool, Error> {
        match self.pass() {
            Ok(()) => Ok(true),
            Err(error) => match error.downcast_ref() {
                Some(ShellClientError::PeerClosed) => Ok(false),
                _ => Err(error),
            },
        }
    }

    fn pass(&mut self) -> Result<(), Error> {
        self.connection.poll_io()?;
        // A picture is accepted before it is returned.
        while let Some(loan) = self.connection.take_ended_loan()? {
            self.loan(loan.allocation, loan.resource, loan.end);
        }
        while let Some((_, record)) = self.connection.take_content()? {
            self.content(record)?;
        }
        // Before the frames: a click that came ahead of a cancellation must not
        // shorten the pause after it.
        while let Some(input) = self.connection.take_pointer()? {
            if let PointerInput::Action(_, action) = input
                && matches!(action.kind, 1 | 2)
            {
                self.hurry(&action);
                self.actions.push_back(action);
            }
        }
        while let Some(frame) = self.connection.take_frame()? {
            self.frame(&frame);
        }
        while self.connection.take_indicators()?.is_some() {}
        while let Some(bindings) = self.connection.take_output_bindings()? {
            self.rows = bindings.rows;
            self.keep_bound()?;
        }
        self.check()?;
        self.answer()?;
        self.ask_for_bars()?;
        self.show_bars()?;
        self.show_popout()
    }

    fn bar(&mut self, binding: u64) -> Option<&mut Bar> {
        self.bars.iter_mut().find(|bar| bar.binding == binding)
    }

    fn output(&self, binding: u64) -> u64 {
        let bar = self.bars.iter().find(|bar| bar.binding == binding);
        bar.map_or(0, |bar| bar.output.id)
    }

    fn is_bound(&self, binding: u64) -> bool {
        let of = |row: &OutputBinding| matches!(row.state, BindingState::Bound { generation, .. } if generation == binding);
        self.rows.iter().any(of)
    }

    /// Session ends and returns whatever belongs to a binding that is over.
    fn keep_bound(&mut self) -> Result<(), Error> {
        let bars = std::mem::take(&mut self.bars);
        for mut bar in bars {
            if self.is_bound(bar.binding) {
                self.bars.push(bar);
                continue;
            }
            bar.surface.give_up(&mut self.connection)?;
            let on = |popout: &&mut Popout| popout.binding == bar.binding;
            if let Some(popout) = self.popout.as_mut().filter(on) {
                popout.closing = true;
                if matches!(popout.surface.stage, Stage::Flight | Stage::Shown) {
                    popout.surface.stage = Stage::Gone;
                }
            }
        }
        self.wish = self.wish.filter(|binding| self.is_bound(*binding));
        Ok(())
    }

    fn content(&mut self, record: ShellContentRecord) -> Result<(), Error> {
        match record {
            ShellContentRecord::OutputFacts(facts) => self.facts = Some(facts),
            ShellContentRecord::AllocationResult(result) => self.allocation(result)?,
            ShellContentRecord::ResourceReleased(released) => {
                let of = |popout: &&mut Popout| popout.picture == Some(released.resource);
                if let Some(popout) = self.popout.as_mut().filter(of) {
                    popout.picture = None;
                    popout.surface.stage = Stage::Gone;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn allocation(&mut self, result: ContentAllocationResult) -> Result<(), Error> {
        let (id, status) = (result.allocation_request_id, result.status);
        if let Some(popout) = &mut self.popout {
            if status == 4 && popout.surface.is(result.allocation) {
                popout.surface.grant = None;
                popout.closing = true;
                return Ok(());
            }
            if id != 0 && popout.request == Some(id) {
                popout.request = None;
                match status {
                    1 => popout.surface.grant = Some(result),
                    3 => popout.surface.grant = None,
                    // The release crossed the end of the allocation.
                    _ if popout.closing && popout.surface.grant.is_none() => {}
                    _ => {
                        let text = format!("popout refused, reason {}", result.reason);
                        self.trouble.push((popout.binding, text));
                        popout.closing = true;
                    }
                }
                return Ok(());
            }
        }
        for bar in &mut self.bars {
            if status == 1 && id == bar.request {
                bar.surface.grant = Some(result);
                return Ok(());
            }
            if status == 4 && bar.surface.is(result.allocation) || id != 0 && id == bar.request {
                let text = format!("no bar, status {status}, reason {}", result.reason);
                self.trouble.push((bar.binding, text));
                return Ok(());
            }
        }
        Ok(())
    }

    fn loan(&mut self, allocation: ContentAllocationId, resource: ContentResourceId, end: LoanEnd) {
        let accepted = end == LoanEnd::Accepted;
        let of = |popout: &&mut Popout| popout.surface.stage == Stage::Lent;
        let bar = self.bars.iter_mut().find(|bar| bar.surface.is(allocation));
        if let Some(bar) = bar {
            bar.surface.stage = match end {
                // Session ends the allocation. That news can come after this.
                LoanEnd::Stale => Stage::Gone,
                // Session had no room. The same picture is still wanted.
                LoanEnd::Cancelled => Stage::Want,
                _ => Stage::Ready,
            };
            bar.cancelled = match end {
                LoanEnd::Cancelled => bar.cancelled + 1,
                _ => 0,
            };
            if end == LoanEnd::Refused {
                let text = format!("the picture of a bar was not taken: {end:?}");
                self.trouble.push((bar.binding, text));
            }
        // A bar that was dropped can still get the end of its last loan.
        } else if let Some(popout) = self.popout.as_mut().filter(of)
            && (popout.surface.is(allocation) || popout.surface.grant.is_none())
        {
            popout.surface.stage = if accepted { Stage::Ready } else { Stage::Gone };
            popout.picture = accepted.then_some(resource);
            if end == LoanEnd::Refused && !popout.closing {
                let text = "the picture of the popout was refused".into();
                self.trouble.push((popout.binding, text));
            }
            popout.closing |= !accepted;
        }
    }

    fn frame(&mut self, record: &ShellFrameRecord) {
        match record {
            ShellFrameRecord::Outcome {
                outcome,
                facts_generation,
                ..
            } if outcome.kind != 1 => {
                let (binding, reason) = (*facts_generation, outcome.reason);
                if outcome.kind == 2 {
                    return self.presented(binding, outcome.presentation_epoch);
                }
                let change = self.not_shown(binding);
                let on = |popout: &&mut Popout| popout.binding == binding;
                let popout = self.popout.as_mut().filter(on);
                let popout = popout.filter(|popout| {
                    change == Some(Change::Popout)
                        || popout.surface.stage == Stage::Shown
                            && change != Some(Change::PopoutLeaves)
                });
                match popout {
                    // The scene still had a popout that Session takes away.
                    Some(popout) if reason == CANCELLED => popout.closing = true,
                    None if (outcome.kind, reason, change) == (3, CANCELLED, Some(Change::Bar)) => {
                        if let Some(bar) = self.bar(binding) {
                            bar.waits = true;
                        }
                    }
                    // The rule of revision 20, "Retrying a cancelled cleanup".
                    None if (outcome.kind, reason, change)
                        == (3, CANCELLED, Some(Change::PopoutLeaves)) =>
                    {
                        let due = (self.now)() + RETRY;
                        if let Some(bar) = self.bar(binding) {
                            bar.pause = Some(due);
                        }
                    }
                    _ => {
                        let text = format!("a scene was refused, reason {reason}");
                        self.trouble.push((binding, text));
                    }
                }
            }
            ShellFrameRecord::Refused {
                output,
                request_kind,
                reason,
                ..
            } => {
                let bar = self.bars.iter().find(|bar| bar.output == *output);
                let Some(binding) = bar.map(|bar| bar.binding) else {
                    return;
                };
                if *request_kind == ShellFileKind::FrameCommit {
                    // The credit was over. A new stream shows the same picture.
                    self.not_shown(binding);
                } else {
                    let text = format!("a stream was refused, reason {reason}");
                    self.trouble.push((binding, text));
                }
            }
            _ => {}
        }
    }

    /// The first click on a bar that pauses brings the next attempt forward.
    fn hurry(&mut self, action: &ContentAction) {
        let of = |bar: &&mut Bar| bar.surface.is(action.allocation) && !bar.early;
        if let Some(bar) = self.bars.iter_mut().find(of)
            && action.kind == 1
            && matches!(action.target_id, 1 | 2)
            && bar.pause.take().is_some()
        {
            bar.early = true;
        }
    }

    fn presented(&mut self, binding: u64, epoch: u64) {
        let (say, output) = (self.say, self.output(binding));
        let Some(bar) = self.bar(binding) else { return };
        let first = bar.epoch == 0;
        bar.epoch = epoch;
        bar.early = false;
        match bar.flight.take() {
            Some(Change::Bar) => {
                bar.surface.stage = Stage::Shown;
                if first {
                    say(&format!("r22 ready {output} {binding} {}", bar.source));
                }
            }
            Some(Change::Popout) => {
                if let Some(popout) = &mut self.popout {
                    popout.settle(Stage::Shown);
                    say(&format!("r22 popout {output}"));
                }
            }
            Some(Change::PopoutLeaves) => {
                if let Some(popout) = &mut self.popout {
                    popout.surface.stage = Stage::Gone;
                }
            }
            _ => {}
        }
    }

    /// The commit in flight changed nothing, and its picture can be used again.
    fn not_shown(&mut self, binding: u64) -> Option<Change> {
        let bar = self.bar(binding)?;
        let change = bar.flight.take()?;
        if change == Change::Bar {
            bar.surface.stage = Stage::Ready;
        } else if let Some(popout) = &mut self.popout {
            popout.settle(match change {
                Change::Popout => Stage::Ready,
                _ => Stage::Shown,
            });
        }
        Some(change)
    }

    /// Ends the program for a refusal on a binding that is still Bound.
    fn check(&mut self) -> Result<(), Error> {
        let (connection, trouble) = (&self.connection, &mut self.trouble);
        self.tickets
            .retain(|(ticket, binding)| match connection.custody(*ticket) {
                Some(Custody::Queued | Custody::InFlight) => true,
                Some(Custody::Submitted | Custody::Stored) => false,
                other => {
                    trouble.push((*binding, format!("a record was not taken: {other:?}")));
                    false
                }
            });
        // Only the newest bindings can tell.
        let Some(targets) = self.connection.pixel_targets() else {
            return Ok(());
        };
        if !self.checked {
            self.checked = true;
            if targets != 0 {
                return Err("Session names pictures before any was asked for".into());
            }
        }
        let trouble = std::mem::take(&mut self.trouble);
        let mut real = trouble
            .iter()
            .filter(|(binding, _)| self.is_bound(*binding));
        real.next().map_or(Ok(()), |(binding, text)| {
            Err(format!("binding {binding}: {text}").into())
        })
    }

    /// Before any painting, so that a loan that is held cannot delay it.
    fn answer(&mut self) -> Result<(), Error> {
        while let Some(action) = self.actions.front() {
            let bar = self.bars.iter().position(|bar| {
                action.kind == 1 && bar.surface.is(action.allocation) && bar.epoch != 0
            });
            let bar = bar.filter(|_| matches!(action.target_id, 1 | 2));
            let on = |popout: &&mut Popout| popout.surface.is(action.allocation);
            let dismissed = action.kind == 2 && self.popout.as_mut().filter(on).is_some();
            let known = bar.is_some() || dismissed;
            let disposition = if known { CONSUMED } else { STALE };
            let answer = match self.connection.answer_input(action.event_id, disposition) {
                Err(ShellClientError::QueueSaturated) => return Ok(()),
                answer => answer?,
            };
            let (output, target) = (action.output.id, action.target_id);
            self.actions.pop_front();
            // None if Session has cancelled it.
            if answer.is_none() || !known {
                continue;
            }
            if let Some(bar) = bar.map(|at| &mut self.bars[at]) {
                (self.say)(&format!("r22 action {output} {target}"));
                if target == 1 {
                    bar.clicks += 1;
                    // One more attempt for the picture that is owed.
                    bar.cancelled = bar.cancelled.min(1);
                    bar.waits = false;
                } else if self.popout.as_ref().is_none_or(|popout| popout.closing) {
                    self.wish = Some(bar.binding);
                }
            } else if let Some(popout) = &mut self.popout {
                (self.say)(&format!("r22 dismiss {output}"));
                popout.closing = true;
            }
        }
        while later(self.connection.acknowledge_pointer())?
            .flatten()
            .is_some()
        {}
        Ok(())
    }

    fn ask(&mut self, want: Want, size: (u32, u32), from: Option<(ContentPixelRect, u64)>) -> Ask {
        self.requests += 1;
        let (anchor, parent_presentation_epoch) = from.unwrap_or_default();
        Ask {
            transaction: TransactionId::from_raw(self.requests),
            want,
            edge: 1,
            margins: ContentMargins::default(),
            width: size.0,
            height: size.1,
            anchor,
            parent_presentation_epoch,
        }
    }

    fn ask_for_bars(&mut self) -> Result<(), Error> {
        for row in self.rows.clone() {
            let BindingState::Bound { generation, source } = row.state else {
                continue;
            };
            if self.bar(generation).is_some() || !self.connection.may_ask_for_bar(generation) {
                continue;
            }
            let facts = self.facts.iter().flat_map(|facts| &facts.outputs);
            let found = facts.clone().find(|facts| facts.output == row.output);
            let Some(width) = found.map(|facts| facts.local_width) else {
                continue;
            };
            let ask = self.ask(Want::Bar(generation), (width, BAR_HEIGHT), None);
            if let Some((request, ticket)) = later(self.connection.ask_for_allocation(&ask))? {
                self.tickets.push((ticket, generation));
                self.bars.push(Bar {
                    output: row.output,
                    binding: generation,
                    source,
                    request,
                    surface: Surface::new(),
                    repaints: 0,
                    clicks: 0,
                    flight: None,
                    cancelled: 0,
                    waits: false,
                    pause: None,
                    early: false,
                    epoch: 0,
                });
            }
        }
        Ok(())
    }

    fn show_bars(&mut self) -> Result<(), Error> {
        for at in 0..self.bars.len() {
            let bar = &mut self.bars[at];
            if let Some(due) = bar.pause {
                if (self.now)() < due {
                    continue;
                }
                bar.pause = None;
                bar.early = false;
            }
            if bar.surface.stage == Stage::Shown && bar.clicks > 0 {
                bar.clicks -= 1;
                bar.repaints += 1;
                bar.surface.stage = Stage::Want;
            }
            // One more offer, once nothing announced is unread: the binding may
            // be over. After that only a click on this bar starts another.
            let again = match bar.cancelled {
                0 => true,
                1 => self.connection.pixel_targets().is_some(),
                _ => false,
            };
            if again {
                let repaints = Some(bar.repaints);
                bar.surface
                    .lend(&mut self.connection, bar.source, repaints)?;
            }
            let on = |popout: &&Popout| popout.binding == bar.binding;
            let popout = self.popout.as_ref().filter(on);
            let change = match popout.map(|popout| (popout.surface.stage, popout.closing)) {
                _ if bar.flight.is_some() => continue,
                Some((Stage::Shown, true)) => Change::PopoutLeaves,
                _ if bar.surface.stage == Stage::Ready && !bar.waits => Change::Bar,
                Some((Stage::Ready, false)) if bar.epoch != 0 => Change::Popout,
                _ => continue,
            };
            self.commit(at, change)?;
        }
        Ok(())
    }

    fn commit(&mut self, at: usize, change: Change) -> Result<(), Error> {
        let bar = &mut self.bars[at];
        let Some(grant) = &bar.surface.grant else {
            return Ok(());
        };
        let (width, height) = (grant.pixel.width, grant.pixel.height);
        let target = |id: u64, x: u32, width: u32| {
            let target = ContentTarget {
                surface_index: 0,
                action_kind: 1,
                target_id: id,
                target_generation: 1,
                action_id: id,
                bounds_px: ContentPixelRect {
                    x: x as i32,
                    y: 0,
                    width,
                    height,
                },
            };
            (target, 0)
        };
        let half = width / 2;
        let scene = Scene {
            binding_generation: bar.binding,
            change,
            reservation_extent: height.min(grant.allowed_reservation_extent),
            targets: vec![target(1, 0, half), target(2, half, width - half)],
        };
        let binding = bar.binding;
        let ticket = match later(self.connection.commit_scene(&scene))? {
            Some(ticket) => {
                bar.flight = Some(change);
                if change == Change::Bar {
                    bar.surface.stage = Stage::Flight;
                } else if let Some(popout) = &mut self.popout {
                    popout.surface.stage = Stage::Flight;
                }
                Some(ticket)
            }
            // There is no stream yet, or the last one is over.
            None => later(self.connection.open_stream(binding))?,
        };
        self.tickets.extend(ticket.map(|ticket| (ticket, binding)));
        Ok(())
    }

    fn show_popout(&mut self) -> Result<(), Error> {
        if self.popout.is_none() {
            return self.open_popout();
        }
        let Some(popout) = &mut self.popout else {
            return Ok(());
        };
        if !popout.closing {
            let bar = self.bars.iter().find(|bar| bar.binding == popout.binding);
            let source = bar.map_or(1, |bar| bar.source);
            return popout.surface.lend(&mut self.connection, source, None);
        }
        popout.surface.give_up(&mut self.connection)?;
        let ticket = match (popout.surface.stage, popout.picture) {
            (Stage::Lent | Stage::Flight | Stage::Shown, _) | (Stage::Gone, Some(_)) => {
                return Ok(());
            }
            (_, Some(picture)) => {
                let ticket = later(self.connection.retire_picture(picture.id))?;
                if ticket.is_some() {
                    popout.surface.stage = Stage::Gone;
                }
                ticket
            }
            _ if popout.request.is_some() => return Ok(()),
            _ => {
                // Session may have ended the allocation itself.
                let Some(id) = popout
                    .surface
                    .grant
                    .as_ref()
                    .map(|grant| grant.allocation.id)
                else {
                    self.popout = None;
                    return self.open_popout();
                };
                let binding = popout.binding;
                let ask = self.ask(Want::Release(id), (0, 0), None);
                let asked = later(self.connection.ask_for_allocation(&ask))?;
                if let (Some(popout), Some((request, ticket))) = (&mut self.popout, asked) {
                    popout.request = Some(request);
                    self.tickets.push((ticket, binding));
                }
                return Ok(());
            }
        };
        let binding = popout.binding;
        self.tickets.extend(ticket.map(|ticket| (ticket, binding)));
        Ok(())
    }

    fn open_popout(&mut self) -> Result<(), Error> {
        let Some(binding) = self.wish else {
            return Ok(());
        };
        let Some(bar) = self.bars.iter().find(|bar| bar.binding == binding) else {
            return Ok(());
        };
        let Some(grant) = bar.surface.grant.as_ref().filter(|_| bar.flight.is_none()) else {
            return Ok(());
        };
        let whole = ContentPixelRect {
            x: 0,
            y: 0,
            width: grant.pixel.width,
            height: grant.pixel.height,
        };
        let (want, from) = (Want::Popout(grant.allocation.id), (whole, bar.epoch));
        let ask = self.ask(want, POPOUT, Some(from));
        if let Some((request, ticket)) = later(self.connection.ask_for_allocation(&ask))? {
            self.wish = None;
            self.tickets.push((ticket, binding));
            self.popout = Some(Popout {
                binding,
                request: Some(request),
                surface: Surface::new(),
                picture: None,
                closing: false,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod picture {
    /// The C program draws the same pictures. The sums are FNV-1a.
    #[test]
    fn every_picture_is_as_listed() {
        let table = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../crates/sophia-shell-protocol/tests/fixtures/shell_r22_bars.tsv"
        ));
        let rows = table.lines().filter(|line| !line.starts_with('#'));
        for row in rows.clone() {
            let cells: Vec<_> = row.split('\t').collect();
            let number = |at: usize| cells[at].parse::<u32>().unwrap_or(0);
            let (source, width, height) = (number(1), number(3), number(4));
            let repaints = (cells[0] == "bar").then(|| number(2));
            let mut pixels = vec![0; (width * height * 4) as usize];
            super::draw(&mut pixels, width, source, repaints);
            let add = |sum: u64, byte: &u8| (sum ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3);
            let sum = pixels.iter().fold(0xcbf2_9ce4_8422_2325, add);
            assert_eq!(format!("{sum:016x}"), cells[5], "{row}");
        }
        assert!(rows.count() > 12);
    }
}
