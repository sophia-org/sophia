//! What one window's `events` file delivers, in order, and the two leases that
//! input needs. Session's own bookkeeping: nothing here is the application's.
use std::collections::{BTreeSet, VecDeque};

use sophia_protocol::application_files::{
    ApplicationRecordBytes, CancelScope, LeaseLoss, WindowEvent, WindowInput, WindowModifiers,
};

use super::configures::{Configures, Sized, pixels};
use super::{ACK_DEADLINE_MICROS, InputRefusal, MAX_WAITING_INPUT};

/// A transition that the application has read and not acknowledged.
#[derive(Clone, Copy)]
struct Sent {
    serial: u64,
    record: ApplicationRecordBytes,
    deadline: u64,
    ends_focus: bool,
}

struct Lease {
    number: u64,
    /// Codes pressed under this lease and not released.
    held: BTreeSet<u32>,
}

#[derive(Default)]
pub(super) struct EventQueue {
    serial: u64,
    sent: Option<Sent>,
    /// Not sent yet, so with serial zero. Between two transitions stand at most
    /// one motion and then one scroll.
    waiting: VecDeque<WindowEvent>,
    /// True as soon as a size is queued, even before its first read.
    pub(super) sized: bool,
    leases: u64,
    keyboard: Option<Lease>,
    pointer: Option<Lease>,
    /// The leases whose start was sent and whose end was not. For the keyboard
    /// also the cause of a Cancel that was sent before its Unfocus.
    seen_keyboard: Option<(u64, Option<LeaseLoss>)>,
    seen_pointer: Option<u64>,
    /// Input was dropped, and none is taken until the application has
    /// acknowledged what it is owed, or reads.
    stalled: bool,
    pub(super) configures: Configures,
}

/// The lease of an input record. The window's own records have none.
fn lease_of(event: &WindowEvent) -> Option<u64> {
    match *event {
        WindowEvent::Focus { lease, .. }
        | WindowEvent::Unfocus { lease, .. }
        | WindowEvent::Input { lease, .. }
        | WindowEvent::Cancel { lease, .. }
        | WindowEvent::Layout { lease, .. } => Some(lease),
        WindowEvent::Configure { .. }
        | WindowEvent::CloseRequested { .. }
        | WindowEvent::End { .. } => None,
    }
}

/// Motion and scroll report state. They are not acknowledged and not counted.
fn is_report(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::Input {
            input: WindowInput::Motion { .. } | WindowInput::Scroll { .. },
            ..
        }
    )
}

impl EventQueue {
    #[cfg(feature = "native-pixel-pull")]
    pub(super) fn first_configure_acknowledged(&self) -> bool {
        // Configure is always first. No later serial can be delivered
        // until the client has acknowledged that first transition.
        self.serial > 1 || (self.serial == 1 && self.sent.is_none())
    }

    pub(super) fn last_serial(&self) -> u64 {
        self.serial
    }

    pub(super) fn overdue(&self, now: u64) -> bool {
        self.sent.is_some_and(|sent| now >= sent.deadline)
    }

    pub(super) fn takes_input(&self) -> bool {
        !self.stalled
    }

    /// Without a keyboard lease, and with the end of the last acknowledged.
    pub(super) fn unfocused(&self) -> bool {
        self.keyboard.is_none()
            && self.seen_keyboard.is_none()
            && !self.sent.is_some_and(|sent| sent.ends_focus)
    }

    /// A size that was not sent is replaced where it stands. The first one goes
    /// before all else: Session sends sizes and input on separate ways, so
    /// input may be here already.
    pub(super) fn configure(&mut self, size: WindowEvent) {
        let unsent = self
            .waiting
            .iter_mut()
            .find(|event| matches!(event, WindowEvent::Configure { .. }));
        match unsent {
            Some(unsent) => *unsent = size,
            None if !self.sized => self.waiting.push_front(size),
            None => self.waiting.push_back(size),
        }
        self.sized = true;
    }

    pub(super) fn request_close(&mut self) {
        let asked = |event: &WindowEvent| matches!(event, WindowEvent::CloseRequested { .. });
        if !self.waiting.iter().any(asked) {
            self.waiting
                .push_back(WindowEvent::CloseRequested { serial: 0, time: 0 });
        }
    }

    pub(super) fn focus(
        &mut self,
        time: u64,
        keymap: u32,
        modifiers: WindowModifiers,
        group: u32,
    ) -> Result<(), InputRefusal> {
        self.ready()?;
        if self.keyboard.is_some() {
            return Err(InputRefusal::Invalid);
        }
        let lease = self.leases + 1;
        self.transition(
            time,
            WindowEvent::Focus {
                serial: 0,
                lease,
                time,
                keymap,
                modifiers,
                group,
            },
        )?;
        self.leases = lease;
        self.keyboard = Some(Lease {
            number: lease,
            held: BTreeSet::new(),
        });
        Ok(())
    }

    /// Ends the keyboard lease. The application forgets what was held.
    pub(super) fn unfocus(&mut self, time: u64, cause: LeaseLoss) -> Result<(), InputRefusal> {
        self.ready()?;
        let lease = self.keyboard.take().ok_or(InputRefusal::Invalid)?.number;
        if self.drop_unsent(lease) {
            return Ok(());
        }
        // If only the first finds room, the stall ends the lease instead.
        self.transition(
            time,
            WindowEvent::Cancel {
                serial: 0,
                lease,
                time,
                scope: CancelScope::Keys,
                cause,
            },
        )?;
        self.transition(
            time,
            WindowEvent::Unfocus {
                serial: 0,
                lease,
                time,
                cause,
            },
        )
    }

    pub(super) fn layout(&mut self, time: u64, group: u32) -> Result<(), InputRefusal> {
        self.ready()?;
        let lease = self.keyboard.as_ref().ok_or(InputRefusal::Invalid)?.number;
        self.transition(
            time,
            WindowEvent::Layout {
                serial: 0,
                lease,
                time,
                group,
            },
        )
    }

    /// Ends the pointer lease without a Leave.
    pub(super) fn cancel_pointer(&mut self, time: u64) -> Result<(), InputRefusal> {
        self.ready()?;
        let lease = self.pointer.take().ok_or(InputRefusal::Invalid)?.number;
        if self.drop_unsent(lease) {
            return Ok(());
        }
        self.transition(
            time,
            WindowEvent::Cancel {
                serial: 0,
                lease,
                time,
                scope: CancelScope::Pointer,
                cause: LeaseLoss::Ended,
            },
        )
    }

    pub(super) fn input(&mut self, time: u64, input: WindowInput) -> Result<(), InputRefusal> {
        self.ready()?;
        if !input.is_valid() {
            return Err(InputRefusal::Invalid);
        }
        let owner = match input {
            WindowInput::Key { .. } => &self.keyboard,
            _ => &self.pointer,
        };
        // A release or a repeat needs its press in this lease, and a drag
        // keeps the pointer until it ends.
        let lease = match (owner, input) {
            (None, WindowInput::Enter { .. }) => self.leases + 1,
            (None, _) | (Some(_), WindowInput::Enter { .. }) => {
                return Err(InputRefusal::Invalid);
            }
            (Some(lease), input) => {
                let allowed = match input {
                    WindowInput::Key {
                        code,
                        pressed,
                        repeat,
                        ..
                    } => pressed && !repeat || lease.held.contains(&code),
                    WindowInput::Button { code, pressed, .. } => {
                        pressed || lease.held.contains(&code)
                    }
                    WindowInput::Leave => lease.held.is_empty(),
                    _ => true,
                };
                if !allowed {
                    return Err(InputRefusal::Invalid);
                }
                lease.number
            }
        };
        let event = WindowEvent::Input {
            serial: 0,
            lease,
            time,
            input,
        };
        if is_report(&event) {
            self.report(event);
            return Ok(());
        }
        self.transition(time, event)?;
        match input {
            WindowInput::Enter { .. } => {
                self.leases = lease;
                self.pointer = Some(Lease {
                    number: lease,
                    held: BTreeSet::new(),
                });
            }
            WindowInput::Leave => self.pointer = None,
            WindowInput::Key { code, pressed, .. } => hold(&mut self.keyboard, code, pressed),
            WindowInput::Button { code, pressed, .. } => hold(&mut self.pointer, code, pressed),
            WindowInput::Motion { .. } | WindowInput::Scroll { .. } => {}
        }
        Ok(())
    }

    /// Stalls the input if the application is late and there is input to lose.
    /// Once: what is owed then keeps its time and its place. The next window
    /// waits for the end of a focus, so that is late unread as well.
    pub(super) fn expire(&mut self, now: u64) {
        let leased = self.keyboard.is_some()
            || self.pointer.is_some()
            || self.sent.is_some_and(|sent| sent.ends_focus)
            || self.waiting.iter().any(|event| lease_of(event).is_some());
        let unread = self.waiting.iter().any(|event| {
            matches!(event, WindowEvent::Unfocus { time, .. }
                if now >= time.saturating_add(ACK_DEADLINE_MICROS))
        });
        if (self.overdue(now) && leased || unread) && !self.stalled {
            self.stall(now);
        }
    }

    /// The record that a read answers with now.
    pub(super) fn read(&mut self, now: u64) -> Option<ApplicationRecordBytes> {
        if let Some(sent) = &self.sent {
            return Some(sent.record);
        }
        // Nothing is outstanding: with nothing owed, reading is enough.
        self.recover();
        if !self.sized {
            return None;
        }
        let mut event = self.waiting.pop_front()?;
        let next = self.serial + 1;
        match &mut event {
            WindowEvent::Configure { serial, time, .. }
            | WindowEvent::CloseRequested { serial, time } => (*serial, *time) = (next, now),
            WindowEvent::Focus { serial, .. }
            | WindowEvent::Unfocus { serial, .. }
            | WindowEvent::Input { serial, .. }
            | WindowEvent::Cancel { serial, .. }
            | WindowEvent::Layout { serial, .. }
            | WindowEvent::End { serial, .. } => *serial = next,
        }
        let record = event
            .encode()
            .expect("only values that fit a record are queued");
        self.serial = next;
        match event {
            WindowEvent::Configure {
                width,
                height,
                scale,
                ..
            } => self.configures.sent(Sized {
                serial: next,
                width: pixels(width, scale),
                height: pixels(height, scale),
            }),
            WindowEvent::Focus { lease, .. } => self.seen_keyboard = Some((lease, None)),
            WindowEvent::Cancel {
                scope: CancelScope::Keys,
                lease,
                cause,
                ..
            } => self.seen_keyboard = Some((lease, Some(cause))),
            WindowEvent::Unfocus { .. } => self.seen_keyboard = None,
            WindowEvent::Input {
                lease,
                input: WindowInput::Enter { .. },
                ..
            } => self.seen_pointer = Some(lease),
            WindowEvent::Input {
                input: WindowInput::Leave,
                ..
            }
            | WindowEvent::Cancel {
                scope: CancelScope::Pointer,
                ..
            } => self.seen_pointer = None,
            _ => {}
        }
        if !is_report(&event) {
            self.sent = Some(Sent {
                serial: next,
                record,
                deadline: now.saturating_add(ACK_DEADLINE_MICROS),
                ends_focus: matches!(event, WindowEvent::Unfocus { .. }),
            });
        }
        Some(record)
    }

    /// False, and nothing changes, unless `serial` is the outstanding one.
    pub(super) fn acknowledge(&mut self, serial: u64) -> bool {
        let known = self.sent.take_if(|sent| sent.serial == serial).is_some();
        if known {
            self.recover();
        }
        known
    }

    fn ready(&self) -> Result<(), InputRefusal> {
        if self.stalled {
            return Err(InputRefusal::Stalled);
        }
        Ok(())
    }

    /// Takes input again if nothing is owed. Nothing sent is outstanding here.
    fn recover(&mut self) {
        if !self.waiting.iter().any(|event| lease_of(event).is_some()) {
            self.stalled = false;
        }
    }

    /// Queues one input transition, or stalls the input when there is no room.
    fn transition(&mut self, time: u64, event: WindowEvent) -> Result<(), InputRefusal> {
        let counted = |event: &&WindowEvent| lease_of(event).is_some() && !is_report(event);
        if self.waiting.iter().filter(counted).count() >= MAX_WAITING_INPUT {
            self.stall(time);
            return Err(InputRefusal::Stalled);
        }
        self.waiting.push_back(event);
        Ok(())
    }

    /// Joins a motion or a scroll with the one that waits after the last
    /// transition: the newest position, and the sum of the scroll.
    fn report(&mut self, event: WindowEvent) {
        let start = self
            .waiting
            .iter()
            .rposition(|event| !is_report(event))
            .map_or(0, |last| last + 1);
        let WindowEvent::Input { input, .. } = event else {
            return;
        };
        for unsent in self.waiting.range_mut(start..) {
            let WindowEvent::Input {
                input: old,
                time: at,
                ..
            } = unsent
            else {
                continue;
            };
            match (&mut *old, input) {
                (WindowInput::Motion { .. }, WindowInput::Motion { .. }) => {
                    *unsent = event;
                    return;
                }
                (WindowInput::Scroll { x, y }, WindowInput::Scroll { x: dx, y: dy }) => {
                    (*x, *y) = (x.saturating_add(dx), y.saturating_add(dy));
                    if let WindowEvent::Input { time, .. } = event {
                        *at = time;
                    }
                    return;
                }
                _ => {}
            }
        }
        if matches!(input, WindowInput::Motion { .. }) {
            self.waiting.insert(start, event);
        } else {
            self.waiting.push_back(event);
        }
    }

    /// Drops a whole lease whose start was not sent. The application never
    /// learns of it.
    fn drop_unsent(&mut self, lease: u64) -> bool {
        let starts = |event: &WindowEvent| {
            matches!(event, WindowEvent::Focus { lease: number, .. }
                | WindowEvent::Input { lease: number, input: WindowInput::Enter { .. }, .. }
                if *number == lease)
        };
        if !self.waiting.iter().any(starts) {
            return false;
        }
        // What stood on both sides of a dropped transition is joined.
        for event in std::mem::take(&mut self.waiting) {
            if lease_of(&event) == Some(lease) {
                continue;
            }
            if is_report(&event) {
                self.report(event);
            } else {
                self.waiting.push_back(event);
            }
        }
        true
    }

    /// Drops all input that waits. What the application has seen begin and not
    /// end is ended once, in places of its own beside the bound.
    fn stall(&mut self, time: u64) {
        self.stalled = true;
        self.keyboard = None;
        self.pointer = None;
        self.waiting.retain(|event| lease_of(event).is_none());
        if let Some((lease, cancelled)) = self.seen_keyboard {
            // An Unfocus carries the cause of the Cancel that was sent for it.
            let cause = cancelled.unwrap_or(LeaseLoss::Stalled);
            if cancelled.is_none() {
                self.waiting.push_back(WindowEvent::Cancel {
                    serial: 0,
                    lease,
                    time,
                    scope: CancelScope::Keys,
                    cause,
                });
            }
            self.waiting.push_back(WindowEvent::Unfocus {
                serial: 0,
                lease,
                time,
                cause,
            });
        }
        if let Some(lease) = self.seen_pointer {
            self.waiting.push_back(WindowEvent::Cancel {
                serial: 0,
                lease,
                time,
                scope: CancelScope::Pointer,
                cause: LeaseLoss::Stalled,
            });
        }
    }
}

fn hold(lease: &mut Option<Lease>, code: u32, pressed: bool) {
    if let Some(lease) = lease {
        if pressed {
            lease.held.insert(code);
        } else {
            lease.held.remove(&code);
        }
    }
}
