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

/// What the service copies for the worker in one hold of the lock. The worker
/// must not hold an image itself: whoever draws in it then copies all of it,
/// under the lock.
const PRESENT_COPY_SLICE_BYTES: usize = 4 << 20;

/// How long the lock is left alone after a slice if somebody waits for it. It is
/// not fair: without a pause the service takes it again before anybody it woke
/// is there.
const PRESENT_COPY_SLICE_PAUSE: std::time::Duration = std::time::Duration::from_micros(500);

/// Everything the copied pixels depend on, apart from the client's file. Equal
/// before and after the copy, they are what a copy under the lock would give.
/// What others draw in the window is not here: it is carried over.
#[derive(Clone, Debug, PartialEq)]
struct XPresentCopyBasis {
    target: crate::XResourceId,
    target_size: Size,
    offset: (i32, i32),
    /// What its ancestors leave of the presented window, and what covers it.
    visible: crate::XPresentStacking,
    shape: Option<Vec<Rect>>,
    /// Handle and generation of the pixmap's image.
    backing: Option<(u64, u64)>,
    /// Handle and size of the window's image.
    presentation: Option<(u64, Size)>,
}

/// The one copy the worker has, from its start until its images are used or
/// dropped, so no more than one set of them waits to be used.
#[derive(Debug)]
struct XPresentCopyInFlight {
    preparation: TransactionId,
    client: u64,
    tries: u8,
    basis: XPresentCopyBasis,
    cancelled: Arc<std::sync::atomic::AtomicBool>,
    /// What it was begun from changed before the worker had its images.
    out_of_date: bool,
    /// The images, while the service copies into them, and when it goes on.
    slices: Option<(Box<crate::software::XPresentAside>, std::time::Instant)>,
    result: std::sync::mpsc::Receiver<XPresentCopyMessage>,
    /// Gives the worker its images back.
    returned: std::sync::mpsc::SyncSender<Box<crate::software::XPresentAside>>,
}

/// What the worker has to say.
#[derive(Debug)]
enum XPresentCopyMessage {
    /// Its images need pixels the service has to copy.
    Slices(Box<crate::software::XPresentAside>),
    /// It is done, or could not make them.
    Made(Option<Box<XPresentCopied>>),
}

impl XPresentCopyInFlight {
    /// The worker's last word, if it was said. One that died made nothing.
    fn answer(&mut self) -> Option<Option<Box<XPresentCopied>>> {
        match self.result.try_recv() {
            Ok(XPresentCopyMessage::Slices(aside)) => {
                self.slices = Some((aside, std::time::Instant::now()));
                None
            }
            Ok(XPresentCopyMessage::Made(copied)) => Some(copied),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(None),
        }
    }

    /// Lets the worker go on with its images. A cancelled one frees them.
    fn hand_back(&mut self) {
        if let Some((aside, _)) = self.slices.take() {
            let _ = self.returned.try_send(aside);
        }
    }

    fn cancel(&self) {
        self.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Who waits for the worker and who had it.
#[derive(Debug, Default)]
struct XPresentCopyTurns {
    /// By window, the first Present that needs the worker, and its tries.
    waiting: BTreeMap<crate::XResourceId, (TransactionId, u8)>,
    /// By client, when its last copy ended, or when it began to wait if it had
    /// none. The lowest goes next: a client that comes back under a new number
    /// is behind everybody who waits already.
    since: BTreeMap<u64, u64>,
    now: u64,
}

impl XPresentCopyTurns {
    fn tick(&mut self) -> u64 {
        self.now += 1;
        self.now
    }

    fn wait(&mut self, client: u64, window: crate::XResourceId, preparation: TransactionId, tries: u8) {
        self.waiting.insert(window, (preparation, tries));
        let now = self.tick();
        self.since.entry(client).or_insert(now);
    }

    fn ended(&mut self, client: u64) {
        let now = self.tick();
        self.since.insert(client, now);
    }
}

#[derive(Debug)]
pub(crate) struct XPresentCopied {
    aside: crate::software::XPresentAside,
    update: AuthorityCpuBufferUpdate,
    /// Back to the worker, which waits to free what is no longer used. Large
    /// images take milliseconds to free, and the service has none to spare.
    spent: std::sync::mpsc::SyncSender<Vec<Arc<Vec<u8>>>>,
}

impl XPresentCopied {
    fn into_pixels(self) -> Vec<Arc<Vec<u8>>> {
        let mut pixels = crate::software::update_pixels(self.update);
        pixels.extend(self.aside.images.into_pixels());
        pixels
    }

    fn discard(self) {
        let spent = self.spent.clone();
        let _ = spent.try_send(self.into_pixels());
    }
}

#[derive(Debug)]
pub(crate) enum XPresentCopyStep {
    /// Carry the Present out now, with these images if a worker made them.
    Execute(Option<Box<XPresentCopied>>),
    /// The worker is busy, with this Present or another. It rings when done.
    Wait,
    /// The client's file was too short, or what is shown never held still.
    GiveUp,
}

/// The worker's end. However it goes away, the answer or its absence is there
/// before the service is rung: fields are dropped in this order.
struct XPresentCopyAnswer {
    result: std::sync::mpsc::SyncSender<XPresentCopyMessage>,
    bell: XPresentCopyBell,
}

struct XPresentCopyBell(sophia_wake::WakeSlot);

impl Drop for XPresentCopyBell {
    fn drop(&mut self) {
        self.0.notify();
    }
}

type XPresentCopyWork = Box<dyn FnOnce() + Send>;

/// At most one works, and it ends with its copy, so nothing has to stop it.
fn spawn_present_copy(work: XPresentCopyWork) -> std::io::Result<()> {
    std::thread::Builder::new().name("sophia-x-present".into()).spawn(work).map(drop)
}

/// Brings a shared pixmap's image up to date and copies it into the window's.
fn copy_present_pixels(
    images: &mut crate::software::XSoftwareBufferStore,
    pixmap: crate::XResourceId,
    binding: Option<&XShmPixmapBinding>,
    areas: &[Rect],
    basis: &XPresentCopyBasis,
    wanted: impl Fn() -> bool,
) -> Option<AuthorityCpuBufferUpdate> {
    if let Some(binding) = binding {
        let stride = usize::try_from(binding.size.width).ok()?.checked_mul(4)?;
        images.update_image_backing(pixmap, binding.size, areas, |rows, columns| {
            if !wanted() {
                return None;
            }
            let start = usize::try_from(binding.offset)
                .ok()?
                .checked_add(rows.start.checked_mul(stride)?)?;
            binding
                .mapping
                .copy_rows(start, stride, columns.start * 4, columns.len() * 4, rows.len())
                .ok()
        })?;
    }
    if !wanted() {
        return None;
    }
    images.present_window_damage(
        basis.target,
        basis.target_size,
        pixmap,
        basis.offset.0,
        basis.offset.1,
        areas,
        basis.shape.as_deref(),
        &basis.visible,
    )
}

/// The Present's areas in the window's image, but for what covers them.
fn present_areas(basis: &XPresentCopyBasis, pixmap_size: Size, areas: &[Rect]) -> Vec<Rect> {
    let pixmap = Rect { x: 0, y: 0, width: pixmap_size.width, height: pixmap_size.height };
    areas
        .iter()
        .filter_map(|area| {
            let area = crate::software::intersect_rects(*area, pixmap)?;
            let area = crate::software::translate_rect(area, basis.offset.0, basis.offset.1);
            basis
                .visible
                .source_clip
                .map_or(Some(area), |clip| crate::software::intersect_rects(area, clip))
        })
        .collect()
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
            visible: self.present_visibility(target, window),
            shape: shaped.then_some(rects),
            backing: self.software_buffers.image_version(pixmap),
            presentation: self
                .software_buffers
                .presentation_snapshot(target)
                .map(|image| (image.handle, image.size)),
        })
    }

    /// Whether nothing of the Present can be seen.
    fn present_is_hidden(basis: &XPresentCopyBasis, pixmap_size: Size, areas: &[Rect]) -> bool {
        let areas = present_areas(basis, pixmap_size, areas);
        crate::software::XSoftwareBufferStore::hides_all(
            basis.target_size,
            &areas,
            &basis.visible.covers,
        )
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
        if Self::present_is_hidden(&basis, request.pixmap_size, &request.source_damage) {
            return None;
        }
        let bytes = self.software_buffers.present_copy_bytes(
            basis.target,
            basis.target_size,
            self.present_shm_binding(request.pixmap).map(|_| request.pixmap),
            request.pixmap_size,
            basis.offset,
            &request.source_damage,
        );
        (bytes > PRESENT_COPY_UNDER_LOCK_MAX_BYTES).then_some(basis)
    }

    /// One step towards carrying out a ready Present. Called with the runtime
    /// locked; an `Execute` must follow in the same hold. `waited_for` tells whether
    /// somebody else wants the lock.
    pub(crate) fn advance_present_copy(
        &mut self,
        preparation: TransactionId,
        wake: &sophia_wake::WakeSlot,
        waited_for: &dyn Fn() -> bool,
    ) -> XPresentCopyStep {
        let step = self.next_present_copy_step(preparation, wake, waited_for);
        if !matches!(step, XPresentCopyStep::Wait) {
            let window = self.prepared_presents[&preparation].request.window;
            self.present_copy_turns.waiting.remove(&window);
        }
        step
    }

    fn next_present_copy_step(
        &mut self,
        preparation: TransactionId,
        wake: &sophia_wake::WakeSlot,
        waited_for: &dyn Fn() -> bool,
    ) -> XPresentCopyStep {
        let request = &self.prepared_presents[&preparation].request;
        let window = request.window;
        let client = self.prepared_presents[&preparation].client;
        let mut tries = match self.present_copy_turns.waiting.get(&window) {
            Some((waiting, tries)) if *waiting == preparation => *tries,
            _ => 0,
        };
        if let Some(copy) = self.present_copy.as_mut().filter(|copy| copy.preparation == preparation) {
            let Some(copied) = copy.answer() else {
                self.copy_next_slice(preparation, waited_for);
                return XPresentCopyStep::Wait;
            };
            let offset = (request.x_offset, request.y_offset);
            let basis = self.present_copy_basis(request.namespace, window, request.pixmap, offset);
            let copy = self.present_copy.take().expect("the copy was just read");
            self.present_copy_turns.ended(client);
            if copied.is_none() && !copy.out_of_date {
                return self.give_up_present_copy(preparation, "not_copied");
            }
            if let Some(copied) = copied {
                if basis == Ok(copy.basis)
                    && self.software_buffers.changed_meanwhile() <= PRESENT_COPY_UNDER_LOCK_MAX_BYTES
                {
                    return XPresentCopyStep::Execute(Some(copied));
                }
                copied.discard();
            }
            let retried = &mut self.present_timing_statistics.copies_out_of_date;
            *retried = retried.saturating_add(1);
            tries = copy.tries;
        }
        let Some(basis) = self.large_present_copy(preparation) else {
            return XPresentCopyStep::Execute(None);
        };
        if tries == PRESENT_COPY_TRIES {
            return self.give_up_present_copy(preparation, "changed_meanwhile");
        }
        self.present_copy_turns.wait(client, window, preparation, tries);
        if self.present_copy.is_some() || self.another_client_is_next(client) {
            return XPresentCopyStep::Wait;
        }
        let request = &self.prepared_presents[&preparation].request;
        let pixmap = request.pixmap;
        let pixmap_size = request.pixmap_size;
        let areas = request.source_damage.clone();
        let binding = self.present_shm_binding(pixmap).cloned();
        let mut aside = Box::new(self.software_buffers.images_for_present(pixmap, basis.target));
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (sender, result) = std::sync::mpsc::sync_channel(1);
        let (returned, filled) = std::sync::mpsc::sync_channel(1);
        let answer = XPresentCopyAnswer { result: sender, bell: XPresentCopyBell(wake.clone()) };
        let work = {
            let (basis, cancelled) = (basis.clone(), cancelled.clone());
            move || {
                let answer = answer;
                let wanted = || !cancelled.load(std::sync::atomic::Ordering::Relaxed);
                let in_window = present_areas(&basis, pixmap_size, &areas);
                if aside.prepare(binding.is_some(), &areas, &in_window, &basis.visible.covers) {
                    // Neither fails but when the service is gone.
                    let _ = answer.result.send(XPresentCopyMessage::Slices(aside));
                    answer.bell.0.notify();
                    let Ok(images) = filled.recv() else { return };
                    aside = images;
                }
                let update =
                    copy_present_pixels(&mut aside.images, pixmap, binding.as_ref(), &areas, &basis, wanted);
                let (spent, returned) = std::sync::mpsc::sync_channel(1);
                // Refused only when nobody wants it any more; dropped here then.
                let _ = answer.result.send(XPresentCopyMessage::Made(
                    update.map(|update| Box::new(XPresentCopied { aside: *aside, update, spent })),
                ));
                drop(answer);
                // Ends too when the answer is dropped unread.
                let _ = returned.recv();
            }
        };
        if (self.present_copy_spawn)(Box::new(work)).is_err() {
            return self.give_up_present_copy(preparation, "no_thread");
        }
        self.present_copy = Some(XPresentCopyInFlight {
            preparation, client, tries: tries + 1, basis, cancelled, out_of_date: false, slices: None, result, returned,
        });
        XPresentCopyStep::Wait
    }

    /// Copies a slice of what the worker waits for, if it is time to.
    fn copy_next_slice(&mut self, preparation: TransactionId, waited_for: &dyn Fn() -> bool) {
        let request = &self.prepared_presents[&preparation].request;
        let pixmap = request.pixmap;
        let offset = (request.x_offset, request.y_offset);
        let basis = self.present_copy_basis(request.namespace, request.window, pixmap, offset);
        let Some(copy) = self.present_copy.as_mut() else { return };
        let Some((aside, next)) = &mut copy.slices else { return };
        if std::time::Instant::now() < *next {
            return;
        }
        if basis.as_ref() != Ok(&copy.basis) {
            copy.out_of_date = true;
            copy.cancel();
            copy.hand_back();
        } else if self.software_buffers.copy_present_slice(aside, pixmap, PRESENT_COPY_SLICE_BYTES) {
            copy.hand_back();
        } else {
            let pause = if waited_for() { PRESENT_COPY_SLICE_PAUSE } else { std::time::Duration::ZERO };
            *next = std::time::Instant::now() + pause;
        }
    }

    /// When the service has to come back for the next slice, if there is one.
    pub(crate) fn next_present_slice_usec(&self, now_usec: u64) -> Option<u64> {
        let (_, next) = self.present_copy.as_ref()?.slices.as_ref()?;
        let left = next.saturating_duration_since(std::time::Instant::now());
        Some(now_usec.saturating_add(left.as_micros() as u64))
    }

    /// Says which client lost a frame, once a second for each at most, with how
    /// many it lost unsaid before.
    fn give_up_present_copy(&mut self, preparation: TransactionId, cause: &str) -> XPresentCopyStep {
        let skipped = &mut self.present_timing_statistics.copies_given_up;
        *skipped = skipped.saturating_add(1);
        let prepared = &self.prepared_presents[&preparation];
        let client = prepared.client;
        let now = std::time::Instant::now();
        let recent = |said: std::time::Instant| now.duration_since(said) < std::time::Duration::from_secs(1);
        if let Some((said, unsaid)) = self.present_copies_given_up.get_mut(&client)
            && recent(*said)
        {
            *unsaid += 1;
            return XPresentCopyStep::GiveUp;
        }
        let unsaid = self.present_copies_given_up.get(&client).map_or(0, |(_, unsaid)| *unsaid);
        tracing::warn!(
            "sophia_x_present_copy schema=1 status=skipped cause={cause} client={client} window_token={} unreported={unsaid}",
            crate::evidence::token(prepared.request.window),
        );
        self.present_copies_given_up.insert(client, (now, 0));
        XPresentCopyStep::GiveUp
    }

    /// Tells the worker that nobody wants its copy any more. It stops at its
    /// next step; a read of the client's file has to return first.
    pub(crate) fn cancel_present_copy(&self, preparation: TransactionId) {
        if let Some(copy) = self.present_copy.as_ref().filter(|copy| copy.preparation == preparation) {
            copy.cancel();
        }
    }

    /// Lets go of what cancelled Presents wait for, and of their copy.
    pub(crate) fn forget_cancelled_present_copies(&mut self) {
        let mut turns = std::mem::take(&mut self.present_copy_turns);
        turns.waiting.retain(|_, (preparation, _)| self.prepared_present_is_ready(*preparation));
        let gone = |copy: &XPresentCopyInFlight| !self.prepared_present_is_ready(copy.preparation);
        if self.present_copy.as_ref().is_some_and(gone)
            && let Some(copy) = self.present_copy.as_mut()
        {
            copy.cancel();
            let answer = copy.answer();
            copy.hand_back();
            if let Some(copied) = answer {
                turns.ended(copy.client);
                self.present_copy = None;
                if let Some(copied) = copied {
                    copied.discard();
                }
            }
        }
        // Whoever neither waits nor is served has no place to keep.
        turns.since.retain(|client, _| {
            self.present_copy.as_ref().is_some_and(|copy| copy.client == *client)
                || turns.waiting.values().any(|(preparation, _)| {
                    self.prepared_presents.get(preparation).is_some_and(|p| p.client == *client)
                })
        });
        self.present_copy_turns = turns;
    }

    /// Whether this window's next Present needs the worker, which is busy.
    fn window_waits_for_present_copy(&self, window: crate::XResourceId) -> bool {
        self.present_copy.is_some() && self.present_copy_turns.waiting.contains_key(&window)
    }

    /// Whether an earlier Present to the window waits for the worker. Asked
    /// before anything is worked out, so waiting costs a visit next to nothing.
    pub(crate) fn present_waits_behind_a_copy(
        &self,
        preparation: TransactionId,
        window: crate::XResourceId,
    ) -> bool {
        self.present_copy_turns.waiting.get(&window).is_some_and(|(first, _)| *first != preparation)
    }

    /// Whether the worker has this Present. Its fence let it start, and what
    /// the client does to the fence since must not keep the worker from others.
    pub(crate) fn present_copy_started(&self, preparation: TransactionId) -> bool {
        self.present_copy.as_ref().is_some_and(|copy| copy.preparation == preparation)
            && self.prepared_present_is_ready(preparation)
    }

    /// Gives up the turn of a Present that waits for its fence again.
    pub(crate) fn present_copy_has_to_wait_for_a_fence(&mut self, preparation: TransactionId) {
        self.present_copy_turns.waiting.retain(|_, (waiting, _)| *waiting != preparation);
    }

    fn another_client_is_next(&self, client: u64) -> bool {
        let turns = &self.present_copy_turns;
        turns
            .waiting
            .values()
            .filter_map(|(id, _)| self.prepared_presents.get(id))
            .any(|waiting| turns.since.get(&waiting.client) < turns.since.get(&client))
    }
}
