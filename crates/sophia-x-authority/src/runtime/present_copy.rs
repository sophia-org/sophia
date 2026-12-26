// The pixels of a large Present, made by a worker while nobody waits for the
// runtime, and swapped in under the lock (t437).
//
// The Present stays in the prepared queue meanwhile, so its order, its bounds
// and every way it can be cancelled are the queue's own.

/// A Present that changes no more than this, one 1080p image, is copied under
/// the lock. Making images aside costs a copy of all of each one.
const PRESENT_COPY_UNDER_LOCK_MAX_BYTES: u64 = 8 << 20;

/// How often the images are made again because the window or pixmap changed
/// meanwhile. Copying under the lock after that would let a client hold up
/// everybody by drawing all the time.
const PRESENT_COPY_TRIES: u8 = 3;

/// Everything the copied pixels depend on, apart from the client's file. Equal
/// before and after the copy, they are what a copy under the lock would give.
#[derive(Clone, Debug, PartialEq)]
struct XPresentCopyBasis {
    target: crate::XResourceId,
    target_size: Size,
    offset: (i32, i32),
    shape: Option<Vec<Rect>>,
    /// Handle and generation of the pixmap's and the window's image.
    backing: Option<(u64, u64)>,
    presentation: Option<(u64, u64)>,
}

/// The one copy the worker has, from its start until its images are used or
/// dropped, so no more than one set of them exists.
#[derive(Debug)]
struct XPresentCopyInFlight {
    preparation: TransactionId,
    tries: u8,
    basis: XPresentCopyBasis,
    result: std::sync::mpsc::Receiver<Option<XPresentCopied>>,
}

#[derive(Debug)]
pub(crate) struct XPresentCopied {
    images: crate::software::XSoftwareBufferStore,
    update: AuthorityCpuBufferUpdate,
    /// Back to the worker, which waits to free what is no longer used. Large
    /// images take milliseconds to free, and the service has none to spare.
    spent: std::sync::mpsc::SyncSender<XPresentCopySpent>,
}

type XPresentCopySpent = (
    crate::software::XSoftwareBufferStore,
    Option<AuthorityCpuBufferUpdate>,
);

impl XPresentCopied {
    fn discard(self) {
        let _ = self.spent.try_send((self.images, Some(self.update)));
    }

    /// Puts the images in place and hands back the ones they replace.
    fn swap_into(
        mut self,
        images: &mut crate::software::XSoftwareBufferStore,
        pixmap: crate::XResourceId,
        window: crate::XResourceId,
    ) -> AuthorityCpuBufferUpdate {
        images.swap_present_images(pixmap, window, &mut self.images);
        let _ = self.spent.try_send((self.images, None));
        self.update
    }
}

#[derive(Debug)]
pub(crate) enum XPresentCopyStep {
    /// Carry the Present out now, with these images if a worker made them.
    Execute(Option<XPresentCopied>),
    /// The worker is busy, with this Present or another. It rings when done.
    Wait,
    /// The client's file was too short, or the window never held still.
    GiveUp,
}

/// Rings however the worker ends, after its answer is there to read.
struct XPresentCopyBell(sophia_wake::WakeSlot);

impl Drop for XPresentCopyBell {
    fn drop(&mut self) {
        self.0.notify();
    }
}

/// Brings a shared pixmap's image up to date and copies it into the window's.
fn copy_present_pixels(
    images: &mut crate::software::XSoftwareBufferStore,
    pixmap: crate::XResourceId,
    binding: Option<&XShmPixmapBinding>,
    areas: &[Rect],
    basis: &XPresentCopyBasis,
) -> Option<AuthorityCpuBufferUpdate> {
    if let Some(binding) = binding {
        let stride = usize::try_from(binding.size.width).ok()?.checked_mul(4)?;
        images.update_image_backing(pixmap, binding.size, areas, |rows, columns| {
            let start = usize::try_from(binding.offset)
                .ok()?
                .checked_add(rows.start.checked_mul(stride)?)?;
            binding
                .mapping
                .copy_rows(start, stride, columns.start * 4, columns.len() * 4, rows.len())
                .ok()
        })?;
    }
    images.present_window_damage(
        basis.target,
        basis.target_size,
        pixmap,
        basis.offset.0,
        basis.offset.1,
        areas,
        basis.shape.as_deref(),
        &crate::XPresentStacking::default(),
    )
}

impl XAuthorityRuntime {
    fn present_shm_binding(&self, pixmap: crate::XResourceId) -> Option<&XShmPixmapBinding> {
        self.shm_pixmaps.get(&pixmap).or_else(|| {
            self.retained_pixmap_backings
                .get(&pixmap)
                .and_then(|record| record._shm.as_ref())
        })
    }

    fn present_copy_basis(
        &self,
        namespace: NamespaceId,
        window: crate::XResourceId,
        pixmap: crate::XResourceId,
        offset: (i16, i16),
    ) -> Result<XPresentCopyBasis, XAuthorityRuntimeError> {
        let (target, _, child_x, child_y) =
            self.window_presentation_root_and_offset(namespace, window)?;
        let geometry = self
            .windows
            .get(target)
            .ok_or(XAuthorityRuntimeError::UnknownResource)?
            .geometry;
        let (shaped, rects) = self.effective_shape(target, crate::X_SHAPE_KIND_BOUNDING);
        Ok(XPresentCopyBasis {
            target,
            target_size: Size { width: geometry.width, height: geometry.height },
            offset: (
                child_x.saturating_add(i32::from(offset.0)),
                child_y.saturating_add(i32::from(offset.1)),
            ),
            shape: shaped.then_some(rects),
            backing: self.software_buffers.image_version(pixmap),
            presentation: self
                .software_buffers
                .presentation_snapshot(target)
                .map(|image| (image.handle, image.generation)),
        })
    }

    /// What this Present is copied from, when it is too much for the lock.
    fn large_present_copy(&self, preparation: TransactionId) -> Option<XPresentCopyBasis> {
        let request = &self.prepared_presents.get(&preparation)?.request;
        let on_the_gpu = self.dri3_pixmaps.contains_key(&request.pixmap)
            || self
                .retained_pixmap_backings
                .get(&request.pixmap)
                .is_some_and(|record| record._dri3.is_some());
        if on_the_gpu {
            return None;
        }
        let offset = (request.x_offset, request.y_offset);
        let basis = self
            .present_copy_basis(request.namespace, request.window, request.pixmap, offset)
            .ok()?;
        let bytes = self.software_buffers.present_copy_bytes(
            basis.target,
            basis.target_size,
            request.pixmap_size,
            basis.offset,
            &request.source_damage,
        );
        (bytes > PRESENT_COPY_UNDER_LOCK_MAX_BYTES).then_some(basis)
    }

    /// One step towards carrying out a ready Present. Called with the runtime
    /// locked; an `Execute` must follow in the same hold.
    pub(crate) fn advance_present_copy(
        &mut self,
        preparation: TransactionId,
        wake: &sophia_wake::WakeSlot,
    ) -> XPresentCopyStep {
        let step = self.next_present_copy_step(preparation, wake);
        if !matches!(step, XPresentCopyStep::Wait) {
            let window = self.prepared_presents[&preparation].request.window;
            self.present_copy_waiting.remove(&window);
        }
        step
    }

    fn next_present_copy_step(
        &mut self,
        preparation: TransactionId,
        wake: &sophia_wake::WakeSlot,
    ) -> XPresentCopyStep {
        let mut tries = 0;
        if let Some(copy) = self.present_copy.as_ref().filter(|copy| copy.preparation == preparation) {
            let copied = match copy.result.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return XPresentCopyStep::Wait,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
                Ok(copied) => copied,
            };
            let copy = self.present_copy.take().expect("the copy was just read");
            let Some(copied) = copied else {
                return self.give_up_present_copy(preparation, "not_copied");
            };
            let request = &self.prepared_presents[&preparation].request;
            let offset = (request.x_offset, request.y_offset);
            if self.present_copy_basis(request.namespace, request.window, request.pixmap, offset)
                == Ok(copy.basis)
            {
                return XPresentCopyStep::Execute(Some(copied));
            }
            copied.discard();
            let retried = &mut self.present_timing_statistics.copies_out_of_date;
            *retried = retried.saturating_add(1);
            tries = copy.tries;
        }
        let Some(basis) = self.large_present_copy(preparation) else {
            return XPresentCopyStep::Execute(None);
        };
        let client = self.prepared_presents[&preparation].client;
        // Made again at once: the window may hold still only for a moment.
        if self.present_copy.is_some() || (tries == 0 && self.another_client_is_next(client)) {
            return self.wait_for_present_copy(preparation);
        }
        if tries == PRESENT_COPY_TRIES {
            return self.give_up_present_copy(preparation, "changed_meanwhile");
        }
        let prepared = &self.prepared_presents[&preparation];
        let pixmap = prepared.request.pixmap;
        let areas = prepared.request.source_damage.clone();
        self.last_present_copy_client = client;
        let binding = self.present_shm_binding(pixmap).cloned();
        let mut images = self.software_buffers.images_for_present(pixmap, basis.target);
        let (sender, result) = std::sync::mpsc::sync_channel(1);
        let bell = XPresentCopyBell(wake.clone());
        let work = {
            let basis = basis.clone();
            move || {
                let bell = bell;
                let sender = sender;
                let update =
                    copy_present_pixels(&mut images, pixmap, binding.as_ref(), &areas, &basis);
                let (spent, returned) = std::sync::mpsc::sync_channel(1);
                // Refused only when nobody wants it any more; dropped here then.
                let _ = sender.send(update.map(|update| XPresentCopied {
                    images,
                    update,
                    spent,
                }));
                drop(bell);
                // Ends too when the answer is dropped unread.
                let _ = returned.recv();
            }
        };
        // At most one lives, and it ends with its copy, so nothing has to stop it.
        if std::thread::Builder::new().name("sophia-x-present".into()).spawn(work).is_err() {
            return self.give_up_present_copy(preparation, "no_thread");
        }
        self.present_copy = Some(XPresentCopyInFlight { preparation, tries: tries + 1, basis, result });
        self.wait_for_present_copy(preparation)
    }

    /// Says which client lost a frame, once a second at most, with how many
    /// were lost unsaid before it.
    fn give_up_present_copy(&mut self, preparation: TransactionId, cause: &str) -> XPresentCopyStep {
        let skipped = &mut self.present_timing_statistics.copies_given_up;
        *skipped = skipped.saturating_add(1);
        let now = std::time::Instant::now();
        let (said, unsaid) = self.present_copies_given_up;
        if said.is_some_and(|said| now.duration_since(said) < std::time::Duration::from_secs(1)) {
            self.present_copies_given_up.1 = unsaid.saturating_add(1);
        } else {
            self.present_copies_given_up = (Some(now), 0);
            let prepared = &self.prepared_presents[&preparation];
            tracing::warn!(
                "sophia_x_present_copy schema=1 status=skipped cause={cause} client={} window_token={} unreported={unsaid}",
                prepared.client,
                crate::evidence::token(prepared.request.window),
            );
        }
        XPresentCopyStep::GiveUp
    }

    /// Lets go of what cancelled Presents wait for, and of their copy. The worker keeps its
    /// place until it is done, whatever became of the Present.
    pub(crate) fn forget_cancelled_present_copies(&mut self) {
        let mut waiting = std::mem::take(&mut self.present_copy_waiting);
        waiting.retain(|_, preparation| self.prepared_present_is_ready(*preparation));
        self.present_copy_waiting = waiting;
        let Some(copy) = &self.present_copy else {
            return;
        };
        if self.prepared_present_is_ready(copy.preparation) {
            return;
        }
        let answer = copy.result.try_recv();
        if !matches!(answer, Err(std::sync::mpsc::TryRecvError::Empty)) {
            self.present_copy = None;
            if let Ok(Some(copied)) = answer {
                copied.discard();
            }
        }
    }

    /// Whether this window's next Present needs the worker, which is busy.
    fn window_waits_for_present_copy(&self, window: crate::XResourceId) -> bool {
        self.present_copy.is_some() && self.present_copy_waiting.contains_key(&window)
    }

    /// Whether an earlier Present to the window waits for the worker. Asked
    /// before anything is worked out, so waiting costs a visit next to nothing.
    pub(crate) fn present_waits_behind_a_copy(
        &self,
        preparation: TransactionId,
        window: crate::XResourceId,
    ) -> bool {
        self.present_copy_waiting.get(&window).is_some_and(|first| *first != preparation)
    }

    /// Whether the worker has this Present. Its fence let it start, and what
    /// the client does to the fence since must not keep the worker from others.
    pub(crate) fn present_copy_started(&self, preparation: TransactionId) -> bool {
        self.present_copy.as_ref().is_some_and(|copy| copy.preparation == preparation)
            && self.prepared_present_is_ready(preparation)
    }

    /// Gives up the turn of a Present that waits for its fence again.
    pub(crate) fn present_copy_has_to_wait_for_a_fence(&mut self, preparation: TransactionId) {
        self.present_copy_waiting.retain(|_, waiting| *waiting != preparation);
    }

    fn wait_for_present_copy(&mut self, preparation: TransactionId) -> XPresentCopyStep {
        let window = self.prepared_presents[&preparation].request.window;
        self.present_copy_waiting.insert(window, preparation);
        XPresentCopyStep::Wait
    }

    /// Clients take turns by their number, each going on from the last one
    /// served, so none gets the worker twice while another waits.
    fn another_client_is_next(&self, client: u64) -> bool {
        let turn = |client: u64| (client <= self.last_present_copy_client, client);
        self.present_copy_waiting
            .values()
            .filter_map(|id| self.prepared_presents.get(id))
            .any(|waiting| turn(waiting.client) < turn(client))
    }
}
