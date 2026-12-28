//! X windows for an agent with the whole desktop. They come through the X groups
//! that are not kept from agents, and only while the config also gives gpg-agent
//! a prompt that is kept: without it the everyday prompt is an X window like
//! any other.
use super::*;
use std::sync::mpsc::TrySendError;

/// What an agent is told of an X window. All that the program says of itself,
/// such as a class or a title, is its own claim.
pub(super) const NAME: &str = "x11";

/// The X windows of this turn, whether a scene shows them or not.
pub(in crate::live_session) struct XWindows<'a> {
    pub routes: &'a AuthorityClientSurfaceRoutes,
    /// Whether the window manager manages it, unlike a menu or a tooltip.
    pub managed: &'a dyn Fn(SurfaceId) -> bool,
}

impl XWindows<'_> {
    /// `groups` are those that an agent may reach. A window whose group is not
    /// known, and a native one, is in none of them.
    pub(super) fn targets<'a>(
        &'a self,
        groups: &'a std::collections::BTreeSet<sophia_protocol::NamespaceId>,
    ) -> impl Iterator<Item = Target> + 'a {
        let routes = self.routes.admissions();
        routes.filter_map(|(surface, application)| {
            let application = application?;
            let reached = groups.contains(&application.namespace.id) && (self.managed)(surface);
            reached.then_some(Target {
                surface,
                application,
            })
        })
    }
}

/// Into the X server's queue. If that is full a press waits, and a release goes
/// past it, so that nothing stays down meanwhile.
pub(super) fn send(
    input: &impl RoutedInputIngress,
    route: AuthorityRoutedInput,
) -> std::io::Result<()> {
    let release = matches!(
        route.request.kind,
        InputEventKind::Key { pressed: false, .. }
            | InputEventKind::PointerButton { pressed: false, .. }
    );
    match input.try_send(route) {
        Ok(()) => Ok(()),
        Err(TrySendError::Full(route)) if release => {
            input.release_synthetic(&route);
            Ok(())
        }
        Err(TrySendError::Full(_)) => Err(std::io::ErrorKind::WouldBlock.into()),
        Err(TrySendError::Disconnected(_)) => Err(std::io::ErrorKind::BrokenPipe.into()),
    }
}
