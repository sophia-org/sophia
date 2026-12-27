//! The input of all native applications of one seat, as Session's loop holds it:
//! which surface is which window, and the link to each application.
use std::collections::BTreeMap;

use sophia_protocol::application_files::{WindowModifiers, WindowName};
use sophia_protocol::{AuthorityRoutedInputMode, InputEventKind, RoutedInputRequest, SurfaceId};

use super::{WindowLink, WindowNotice, WindowSeat};

/// One connection of an application. Never reused.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ApplicationId(u64);

type Window = (ApplicationId, WindowName);

#[derive(Default)]
pub struct WindowInputs {
    seat: WindowSeat<Window>,
    links: BTreeMap<ApplicationId, WindowLink>,
    surfaces: BTreeMap<SurfaceId, Window>,
    /// Placed no longer, and not yet told by `poll`.
    gone: Vec<SurfaceId>,
    last: u64,
}

impl WindowInputs {
    pub fn connect(&mut self, link: WindowLink) -> ApplicationId {
        self.last += 1;
        let id = ApplicationId(self.last);
        self.links.insert(id, link);
        id
    }

    /// The window is on the screen as `surface`. False if its application has
    /// gone or one of the two is placed already.
    pub fn place(&mut self, surface: SurfaceId, id: ApplicationId, name: WindowName) -> bool {
        let window = (id, name);
        let taken = self.surfaces.contains_key(&surface)
            || self.surfaces.values().any(|placed| *placed == window);
        let watched = !taken
            && self
                .links
                .get(&id)
                .is_some_and(|link| link.watch(name).is_ok());
        if watched {
            self.surfaces.insert(surface, window);
        }
        watched
    }

    /// The seat's state after each key, also of one that no window hears.
    pub fn keyboard(&mut self, modifiers: WindowModifiers, group: u32) {
        self.seat.keyboard(modifiers, group);
        self.send();
    }

    /// The surface that Session gave the focus, of whatever kind it is.
    pub fn focus(&mut self, surface: Option<SurfaceId>) {
        let window = surface.and_then(|surface| self.surfaces.get(&surface));
        self.seat.focus(window.copied());
        self.send();
    }

    /// `WindowSeat::accepts` for a placed window. False for any other surface.
    pub fn accepts(&self, surface: SurfaceId) -> bool {
        let window = self.surfaces.get(&surface);
        window.is_some_and(|window| self.seat.accepts(*window))
    }

    /// Takes an event that is for a native window. False for any other, which
    /// still tells that the pointer has left the native ones.
    pub fn route(&mut self, request: &RoutedInputRequest, mode: AuthorityRoutedInputMode) -> bool {
        let window = self.surfaces.get(&request.target_surface).copied();
        if let Some(window) = window {
            self.seat.route(window, request, mode);
        } else if mode == AuthorityRoutedInputMode::Deliver
            && !matches!(request.kind, InputEventKind::Key { .. })
        {
            self.seat.leave();
        }
        self.send();
        window.is_some()
    }

    /// The pointer is over no surface.
    pub fn leave(&mut self) {
        self.seat.leave();
        self.send();
    }

    /// Hears what the applications answered. Returns the surfaces whose window
    /// has gone since the last call; they are placed no longer.
    pub fn poll(&mut self) -> Vec<SurfaceId> {
        let mut ended = Vec::new();
        for (&id, link) in &mut self.links {
            loop {
                match link.notice() {
                    Ok(None) => break,
                    Ok(Some((name, notice))) => {
                        let window = (id, name);
                        match notice {
                            WindowNotice::Settled => self.seat.settled(window),
                            WindowNotice::Stalled => self.seat.stalled(window),
                            WindowNotice::Ready => self.seat.ready(window),
                            WindowNotice::Gone => {
                                self.seat.gone(window);
                                remove(&mut self.surfaces, &mut self.gone, |placed| {
                                    placed == window
                                });
                            }
                        }
                    }
                    Err(_) => {
                        ended.push(id);
                        break;
                    }
                }
            }
        }
        for id in ended {
            self.disconnect(id);
        }
        self.send();
        std::mem::take(&mut self.gone)
    }

    /// Gives out what is due. The end of one application can make more due for
    /// another, and each round without an end is the last.
    fn send(&mut self) {
        loop {
            let mut ended = None;
            for ((id, name), command) in self.seat.take() {
                let sent = self
                    .links
                    .get(&id)
                    .is_some_and(|link| link.send(name, command).is_ok());
                if !sent {
                    ended = Some(id);
                }
            }
            let Some(id) = ended else { return };
            self.disconnect(id);
        }
    }

    fn disconnect(&mut self, id: ApplicationId) {
        self.links.remove(&id);
        for window in self.surfaces.values().filter(|window| window.0 == id) {
            self.seat.gone(*window);
        }
        remove(&mut self.surfaces, &mut self.gone, |window| window.0 == id);
    }
}

fn remove(
    surfaces: &mut BTreeMap<SurfaceId, Window>,
    gone: &mut Vec<SurfaceId>,
    ended: impl Fn(Window) -> bool,
) {
    surfaces.retain(|surface, window| {
        let ended = ended(*window);
        if ended {
            gone.push(*surface);
        }
        !ended
    });
}
