// Keys and buttons that a program sent and that are still down in a client.
// When synthetic input ends, the broker brings them up itself: the program
// is shut out by then, and the client would keep them for ever.

/// Releases that a sender leaves to the broker, however full the queue is.
#[cfg(unix)]
type LeftReleases = Arc<Mutex<Vec<AuthorityRoutedInput>>>;

/// A control that went down in a client, as the event that brings it up.
#[cfg(unix)]
struct SyntheticDown {
    release: AuthorityRoutedInput,
    on_root: Option<NamespaceId>,
}

#[cfg(unix)]
fn release_of(route: &AuthorityRoutedInput) -> Option<AuthorityRoutedInput> {
    let mut release = route.clone();
    match &mut release.request.kind {
        InputEventKind::Key { pressed, .. } | InputEventKind::PointerButton { pressed, .. } => {
            *pressed = false;
        }
        _ => return None,
    }
    Some(release)
}

/// The same key or button of the same device, wherever it went down.
#[cfg(unix)]
fn same_control(one: &AuthorityRoutedInput, other: &AuthorityRoutedInput) -> bool {
    let (one, other) = (&one.request, &other.request);
    let control = |kind| match kind {
        InputEventKind::Key { keycode, .. } => Some((true, keycode)),
        InputEventKind::PointerButton { button, .. } => Some((false, button)),
        _ => None,
    };
    (one.seat, one.device) == (other.seat, other.device)
        && control(one.kind).is_some()
        && control(one.kind) == control(other.kind)
}

#[cfg(unix)]
impl XAuthorityRoutedInputSender {
    /// Brings up a key or a button that this sender's synthetic input holds. It
    /// is never lost to a full queue, comes after what was sent before, and does
    /// nothing if the control is up already. Works also once synthetic input is
    /// closed, since it can only end what was let in.
    pub fn release_synthetic(&self, event: &AuthorityRoutedInput) {
        if event.origin == AuthorityRoutedInputOrigin::Synthetic
            && let Some(release) = release_of(event)
        {
            let mut left = self.left_releases.lock().unwrap_or_else(|e| e.into_inner());
            left.push(release);
            drop(left);
            self.sender.notify();
        }
    }
}

#[cfg(unix)]
impl XServerFrontendRouteBroker {
    /// After the registry has taken `route` and told whoever it is for.
    fn follow_synthetic(&mut self, route: &AuthorityRoutedInput, on_root: Option<NamespaceId>) {
        let Some(release) = release_of(route) else {
            return;
        };
        // A press that overtook an owed release has taken its place.
        for downs in [&mut self.synthetic_down, &mut self.synthetic_owed] {
            downs.retain(|down| !same_control(&down.release, &release));
        }
        if *route != release {
            self.synthetic_down.push(SyntheticDown { release, on_root });
        }
    }

    /// Everything that is down, around the change of the epoch. A client's grab
    /// ends with the change, so its releases go out before. What a grab holds
    /// back is dropped by the change, and goes out after.
    fn end_synthetic_epoch(&mut self, epoch: u64) -> Result<(), XServerFrontendRouteError> {
        let mut after = self.held_back_releases()?;
        let down = std::mem::take(&mut self.synthetic_down).into_iter();
        let (waiting, before): (Vec<_>, Vec<_>) = down.partition(|down| self.synthetic_waits(down));
        after.extend(waiting);
        self.synthetic_owed.extend(before);
        let sent = self.send_owed_releases(epoch);
        // Whatever became of those, nothing of the old epoch stays.
        self.registry.advance_input_control_epoch()?;
        sent?;
        self.synthetic_owed.extend(after);
        self.send_owed_releases(epoch)
    }

    /// Of the controls that a grab holds back, those that their client still has
    /// down: it heard the press, and the release is the first that waits. If the
    /// press is the first, the client has heard nothing.
    fn held_back_releases(&mut self) -> Result<Vec<SyntheticDown>, XServerFrontendRouteError> {
        let mut first: Vec<(SyntheticDown, bool)> = Vec::new();
        let frozen = self.registry.frozen_input.lock();
        for held in frozen.map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?.iter() {
            if held.route.origin == AuthorityRoutedInputOrigin::Synthetic
                && let Some(release) = release_of(&held.route)
                && !first.iter().any(|(down, _)| same_control(&down.release, &release))
            {
                let heard = held.route == release;
                first.push((SyntheticDown { release, on_root: held.on_root }, heard));
            }
        }
        for (held, _) in &first {
            self.synthetic_down.retain(|down| !same_control(&down.release, &held.release));
        }
        Ok(first.into_iter().filter(|(_, heard)| *heard).map(|(down, _)| down).collect())
    }

    fn synthetic_waits(&self, down: &SyntheticDown) -> bool {
        let surface = down.release.request.target_surface;
        let namespace = down.on_root.or_else(|| {
            let surfaces = self.registry.surfaces.lock().ok()?;
            surfaces.get(&surface).map(|route| route.namespace)
        });
        namespace.is_some_and(|namespace| {
            self.registry.route_is_frozen(&down.release, namespace).unwrap_or(true)
        })
    }

    /// Those that senders left, once nothing of theirs waits any more.
    fn take_left_releases(&mut self) {
        let left = std::mem::take(&mut *self.left_releases.lock().unwrap_or_else(|e| e.into_inner()));
        for release in left {
            self.owe_synthetic(&release);
        }
    }

    /// Nothing, if the control is up already.
    fn owe_synthetic(&mut self, release: &AuthorityRoutedInput) {
        let mut down = self.synthetic_down.iter();
        if let Some(at) = down.position(|down| same_control(&down.release, release)) {
            self.synthetic_owed.push(self.synthetic_down.remove(at));
        }
    }

    /// One that finds no room behind a grab stays for the next turn. A client
    /// whose own queue is full is disconnected, and holds nothing any more.
    fn send_owed_releases(&mut self, epoch: u64) -> Result<(), XServerFrontendRouteError> {
        let stamp = crate::ControlStamp { control_epoch: epoch, publication: 0 };
        for owed in std::mem::take(&mut self.synthetic_owed) {
            match self.registry.route_input_or_root(owed.release.clone(), owed.on_root, stamp, true) {
                Err(XServerFrontendRouteError::ClientQueueFull { .. }) => self.synthetic_owed.push(owed),
                // The window or its client has gone, and what was down with it.
                Ok(())
                | Err(
                    XServerFrontendRouteError::UnknownSurface { .. }
                    | XServerFrontendRouteError::ClientQueueDisconnected { .. }
                    | XServerFrontendRouteError::UnknownClient { .. },
                ) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}
