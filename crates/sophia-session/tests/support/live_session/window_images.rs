//! Window images between an application and the layout, with the owner loop's
//! order of steps. What the renderer did with an image is supplied.
#![cfg(test)]
use super::*;
use crate::namespace_launch::ApplicationLink;
use crate::namespace_launch::image_service::{ImageCommand, ImageLink};
use crate::namespace_launch::images::ImageEvent;
use sophia_9p::{
    ConnectionId, Errno, Fid, ReadOutcome, authentication::Attempt, export::AttachContext,
};
use sophia_9p_authority::windows::{ImagePath, WindowConnection};
use sophia_protocol::application_files::WindowName;
use sophia_protocol::{
    ClientAdmissionContext, ClientAdmissionId, ClientAuthProvenance, ClientAuthenticationMethod,
    NamespaceCapabilities, NamespaceContext, NamespaceProfile, OutputId,
};
use sophia_runtime::authenticated_files::{FileAuthentication, FileAuthenticationFactory};
use sophia_runtime::{
    EngineInstance, WindowImageCustody, WindowImageDamage, WindowImageLayout, WindowImages,
};
use std::sync::mpsc::Sender;

const WINDOW: SurfaceId = SurfaceId::new(71, 1);
const PLACE: Rect = rect(10, 20, 64, 48);
const SMALLER: Rect = rect(30, 40, 32, 24);
const LARGER: Rect = rect(5, 10, 96, 72);
const SCREEN: Rect = rect(0, 0, 200, 100);

const fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn size(place: Rect) -> Size {
    Size {
        width: place.width,
        height: place.height,
    }
}

fn admission() -> ClientAdmissionContext {
    let namespace = NamespaceContext::new(
        NamespaceId::from_raw(3),
        NamespaceProfile::Confined,
        NamespaceCapabilities::NONE,
    );
    let provenance = ClientAuthProvenance::new(ClientAuthenticationMethod::PeerCredentials, 1);
    let id = ClientAdmissionId::from_raw(1);
    ClientAdmissionContext::new(id, namespace.unwrap(), provenance.unwrap()).unwrap()
}

struct Desk {
    layout: PersistentLiveLayout,
    native: NativeWindows,
    flow: WindowImageFlow,
    batches: VecDeque<AuthorityObservedTransactionBatch>,
    controls: SessionControlQueue,
    screens: Screens,
    now: Instant,
    may_be_shown: bool,
    transactions: u64,
    // The application's side.
    name: WindowName,
    events: Sender<(ClientAdmissionContext, ImageEvent)>,
    told: Receiver<ImageCommand>,
    engine: EngineInstance,
    images: WindowImages,
    kept: Vec<WindowImageCustody>,
}

impl Desk {
    /// A window that is open and has no place yet.
    fn new() -> Self {
        let engine = EngineInstance::next().unwrap();
        let mut native = NativeWindows::default();
        let (stream, _application) = std::os::unix::net::UnixStream::pair().unwrap();
        let notify = Box::new(|| {});
        let (connection, input) = WindowConnection::adopt(
            stream,
            ImagePath::Unproved,
            Arc::from(&b"map"[..]),
            Box::new(NoLogin),
            notify,
        )
        .unwrap();
        let (images, events, told) = ImageLink::pair(connection.wake());
        native.connect(ApplicationLink {
            recipe: "demo".into(),
            input,
            images: Some(images),
        });
        let mut desk = Self {
            layout: PersistentLiveLayout::default(),
            native,
            flow: WindowImageFlow::new(engine),
            batches: VecDeque::new(),
            controls: SessionControlQueue::default(),
            screens: Screens {
                viewports: vec![(OutputId::from_raw(1), SCREEN)],
                retirements: 0,
            },
            now: Instant::now(),
            may_be_shown: true,
            transactions: 0,
            name: WindowName::from_raw(1).unwrap(),
            events,
            told,
            engine,
            images: WindowImages::new(WINDOW, || {}),
            kept: Vec::new(),
        };
        desk.tell(ImageEvent::Opened(desk.name, WINDOW));
        desk.turn();
        assert!(desk.run().is_empty());
        desk
    }

    /// A window whose first image is on the screen.
    fn shown() -> Self {
        let mut desk = Self::new();
        desk.place(PLACE);
        desk.draw(1, PLACE);
        desk.turn();
        assert!(desk.run().is_empty());
        desk.place(PLACE);
        let group = desk.one();
        desk.show(&group);
        desk.told();
        desk
    }

    fn tell(&self, event: ImageEvent) {
        self.events.send((admission(), event)).unwrap();
    }

    /// The application has an image accepted.
    fn draw(&mut self, frame: u64, place: Rect) -> WindowImageId {
        let bytes = usize::try_from(place.width * place.height * 4).unwrap();
        let mut storage = self.images.reserve(bytes, Box::new(())).ok().unwrap();
        storage.bytes_mut().fill(frame as u8);
        let layout = WindowImageLayout {
            frame,
            size: size(place),
            stride: place.width as u32 * 4,
            format: 2,
        };
        let mut custody = storage.accept(layout).ok().unwrap();
        let damage = WindowImageDamage {
            rect: rect(0, 0, place.width, place.height),
            since: frame.checked_sub(1).filter(|frame| *frame > 0),
        };
        let image = custody.reference(self.engine, damage).unwrap();
        self.kept.push(custody);
        let id = image.id();
        self.tell(ImageEvent::Accepted(self.name, image));
        id
    }

    /// The native applications' turn in the owner loop. Gives the images that
    /// were submitted in it.
    fn turn(&mut self) -> usize {
        let before = self.batches.len();
        let mut turn = self.native.turn(PLACE);
        self.flow.take(&mut turn, &self.native);
        self.batches.extend(turn.batches);
        self.flow.settle(None, &mut self.layout, &self.native);
        let shown = self.may_be_shown;
        self.flow.submit(
            &mut self.native,
            &mut self.layout,
            &mut self.batches,
            &self.screens,
            self.now,
            |_, _| shown,
        );
        let new = self.batches.iter().skip(before);
        new.map(|batch| batch.software_present_submissions.len())
            .sum()
    }

    /// The authority's part of the owner loop, for all that waits and for what
    /// the layout has let go since. Gives the groups with an image.
    fn run(&mut self) -> Vec<LiveProductionAuthorityGroup> {
        self.transactions += 1;
        let last = TransactionId::from_raw(self.transactions);
        self.batches.push_back(wm_update_coordinator_batch(last));
        let mut submitted = Vec::new();
        while let Some(batch) = self.batches.pop_front() {
            self.layout.begin_authority_run();
            self.layout.observe_authority_batch(&batch);
            self.layout.resolve_pending();
            let (batch, released) = self.layout.projected_batch(&batch);
            let mut production =
                production_authority_batch(&batch, &released, &self.layout).unwrap();
            self.flow.join(&mut production.groups);
            submitted.extend(production.groups);
        }
        submitted.retain(|group| submits(group).is_some());
        for group in &submitted {
            // Without these it would go to X, or to the renderer with no pixels.
            assert!(group.software_present_submissions[0].window_image.is_some());
            assert_eq!(group.cpu_buffer_updates.len(), 1);
            assert_eq!(group.transactions.len(), 1);
        }
        submitted
    }

    fn one(&mut self) -> LiveProductionAuthorityGroup {
        let mut groups = self.run();
        assert_eq!(groups.len(), 1);
        groups.pop().unwrap()
    }

    /// The policy gives the window a place, and the application hears of it.
    fn place(&mut self, geometry: Rect) {
        self.transactions += 1;
        let transaction = TransactionId::from_raw(self.transactions);
        let mut layer = self.layout.layers.get(&WINDOW).cloned();
        let layer = layer.get_or_insert_with(|| LayerSnapshot {
            input_region: None,
            translation: None,
            output: None,
            surface: WINDOW,
            authority_local_id: None,
            namespace: None,
            stack_rank: 0,
            geometry,
            source: BufferSource::None,
            source_size: size(geometry),
            damage: Region::empty(),
            opacity: 1.0,
            crop: None,
            transform: Transform::IDENTITY,
            generation: 1,
            resize_sync: ResizeSyncCapability::ImplicitOnly,
        });
        layer.geometry = geometry;
        let proposal = LiveWmProposal {
            transaction,
            layers: vec![layer.clone()],
            requested_sizes: BTreeMap::from([(WINDOW, size(geometry))]),
            presentation_states: BTreeMap::new(),
            configure_deliveries: 0,
            focus: None,
            timeout: Duration::from_secs(60),
            update: WmTransactionUpdate {
                commit: TransactionCommit {
                    transaction,
                    outcome: TransactionOutcome::Committed,
                    applied_surfaces: vec![WINDOW],
                },
            },
            moved_surfaces: 0,
            source: None,
            policy_settlement: None,
        };
        let admitting = matches!(
            self.layout.admissions.state(WINDOW),
            sophia_engine::SurfacePresentationAdmissionState::PolicyPending
        );
        self.layout.stage(proposal, &mut self.controls).unwrap();
        let command = if admitting {
            assert!(
                self.layout
                    .acknowledge_admission_control(transaction, WINDOW)
            );
            AuthorityControlCommand::AdmitSurface {
                transaction,
                surface: WINDOW,
                geometry,
            }
        } else {
            AuthorityControlCommand::ConfigureSurface {
                transaction,
                surface: WINDOW,
                geometry,
            }
        };
        let client = self.layout.client_routes.client_for_surface(WINDOW);
        let route = AuthorityClientControlCommand {
            client: client.unwrap(),
            command,
        };
        let outcome = self.native.control(route).acknowledgement.outcome;
        assert_eq!(outcome, sophia_protocol::AuthorityControlOutcome::Delivered);
        self.layout.resolve_pending();
        // Policy has answered for the window.
        self.layout.unmanaged_surfaces.remove(&WINDOW);
    }

    /// Every output of the group's frame has flipped, and one drew the window.
    fn show(&mut self, group: &LiveProductionAuthorityGroup) {
        let submission = &group.software_present_submissions[0];
        self.screens.retirements += 1;
        // As `record_native_software_present_retirement` does.
        self.layout
            .complete_visual_commit(submission.candidate, submission.source_size);
        self.layout
            .complete_admission_retirement(submission.candidate);
        self.flow.outcomes.push(WindowImageOutcome::Shown {
            image: submission.window_image.unwrap(),
            time_usec: 5,
            refresh_count: 7,
        });
        self.turn();
    }

    fn discard(&mut self, group: &LiveProductionAuthorityGroup) {
        let image = group.software_present_submissions[0].window_image.unwrap();
        self.flow
            .outcomes
            .push(WindowImageOutcome::Discarded(image));
    }

    /// What the application was told of its frames since the last call.
    fn told(&mut self) -> Vec<(u64, PresentedResult)> {
        let told = self.told.try_iter();
        told.filter_map(|command| match command {
            ImageCommand::Presented { frame, result, .. } => Some((frame, result)),
            _ => None,
        })
        .collect()
    }

    fn is_managed(&self) -> bool {
        !self.layout.surface_requires_admission(WINDOW)
    }
}

const SHOWN: PresentedResult = PresentedResult::Shown {
    time_usec: 5,
    refresh_count: 7,
};

/// The frame that a group shows, read from its pixels.
fn frame(group: &LiveProductionAuthorityGroup) -> u64 {
    let sophia_backend_live::LiveCpuBufferUpdate::Replace(buffer) =
        &group.cpu_buffer_updates[0].update
    else {
        panic!("a whole image");
    };
    buffer.bytes[0].into()
}

fn transaction(group: &LiveProductionAuthorityGroup) -> TransactionId {
    group.transaction
}

#[test]
fn the_first_image_waits_for_the_layout_and_ends_the_admission_when_it_is_shown() {
    let mut desk = Desk::new();
    desk.draw(1, PLACE);
    assert_eq!(desk.turn(), 0, "it has no place yet");
    desk.place(PLACE);
    assert_eq!(desk.turn(), 1);
    assert!(desk.run().is_empty(), "the layout holds it");
    for _ in 0..3 {
        assert_eq!(desk.turn(), 0, "a held image is not submitted again");
        assert!(desk.run().is_empty());
    }
    desk.place(PLACE);
    let group = desk.one();
    assert_eq!(frame(&group), 1);
    assert_eq!(group.transactions[0].target_geometry, PLACE);
    assert!(!group.software_present_submissions[0].superseded);
    assert!(desk.flow.held.is_empty());
    assert!(!desk.is_managed(), "until it is on the screen");
    assert_eq!(desk.told(), []);
    desk.show(&group);
    assert!(desk.is_managed());
    assert_eq!(desk.told(), [(1, SHOWN)]);
    // From now on an image passes the layout in one run.
    desk.draw(2, PLACE);
    assert_eq!(desk.turn(), 1);
    assert_eq!(frame(&desk.one()), 2);
}

/// The serving thread ends its whole copies by this, and by nothing earlier.
#[test]
fn a_shown_image_tells_whether_all_of_the_window_was_drawn() {
    let mut desk = Desk::shown();
    let mut whole = Vec::new();
    for (frame, place) in [(2, PLACE), (3, SMALLER), (4, SMALLER)] {
        desk.place(place);
        desk.draw(frame, place);
        desk.turn();
        let group = desk.one();
        assert!(
            desk.told
                .try_iter()
                .all(|told| !matches!(told, ImageCommand::Presented { .. }))
        );
        desk.show(&group);
        whole.extend(desk.told.try_iter().filter_map(|told| match told {
            ImageCommand::Presented {
                frame, full_damage, ..
            } => Some((frame, full_damage)),
            _ => None,
        }));
    }
    assert_eq!(whole, [(2, false), (3, true), (4, false)]);
}

impl Desk {
    fn unwanted(&self, image: WindowImageId, outdated: bool) {
        self.tell(ImageEvent::Unwanted(UnwantedImage { image, outdated }));
    }

    /// The storage of images that nobody holds is free again.
    fn reclaim(&mut self) {
        let kept = std::mem::take(&mut self.kept);
        let held = kept.into_iter().filter_map(|image| image.reclaim().err());
        self.kept = held.collect();
    }
}

/// Three newer images for each refresh, and the refresh is pending all the time
/// between. Each asks for the one that waits. Its replacement is copied only
/// after the answer, so it comes a turn later.
#[test]
fn an_application_faster_than_the_display_shows_a_picture_at_every_refresh() {
    let mut desk = Desk::shown();
    desk.draw(2, PLACE);
    desk.turn();
    let mut group = desk.one();
    let mut next = 3;
    let mut waits = Some(desk.draw(next, PLACE));
    let mut shown = Vec::new();
    for refresh in 0..20 {
        for _ in 0..3 {
            let image = waits.unwrap_or_else(|| {
                next += 1;
                desk.draw(next, PLACE)
            });
            desk.unwanted(image, false);
            assert_eq!(desk.turn(), 0, "the refresh is pending");
            let told = desk.told();
            assert!(told.iter().all(|told| *told == (image.frame, WITHDRAWN)));
            waits = told.is_empty().then_some(image);
            desk.reclaim();
        }
        shown.push(frame(&group));
        desk.show(&group);
        group = desk.run().pop().unwrap_or_else(|| {
            panic!("refresh {refresh} has no picture");
        });
        assert_eq!(desk.told().len(), 1);
        desk.reclaim();
        next += 1;
        waits = Some(desk.draw(next, PLACE));
    }
    assert_eq!(shown, (2..22).collect::<Vec<_>>());
    // Only the questions about one image are still open.
    assert!(desk.flow.unwanted.len() <= 3);
}

/// Nothing new comes from the application. The question that was held back is
/// asked when Engine cannot draw the window any more, whatever the reason.
#[test]
fn an_unwanted_image_goes_back_once_the_window_cannot_be_drawn() {
    type Stop = fn(&mut Desk, &LiveProductionAuthorityGroup);
    let ways: [(&str, Stop); 4] = [
        ("hidden, locked or paused", |desk, _| {
            desk.may_be_shown = false
        }),
        ("off the screens", |desk, _| desk.screens.viewports.clear()),
        ("in no frame", |desk, group| desk.discard(group)),
        ("no refresh comes", |desk, _| desk.now += STILL_SCREEN),
    ];
    for (name, stop) in ways {
        let mut desk = Desk::shown();
        desk.draw(2, PLACE);
        desk.turn();
        let group = desk.one();
        let image = desk.draw(3, PLACE);
        desk.unwanted(image, false);
        for _ in 0..3 {
            desk.turn();
            assert_eq!(desk.told(), [], "{name}: Engine will use it");
        }
        stop(&mut desk, &group);
        desk.turn();
        assert_eq!(desk.told(), [(3, WITHDRAWN)], "{name}");
        desk.turn();
        assert_eq!(desk.told(), [], "{name}: once");
        assert!(desk.flow.unwanted.is_empty());
    }
}

/// A frame that missed the window counts only until the window is shown.
#[test]
fn an_idle_window_that_draws_again_keeps_the_image_for_its_next_refresh() {
    for missed in [false, true] {
        let mut desk = Desk::shown();
        desk.draw(2, PLACE);
        desk.turn();
        let mut group = desk.one();
        if missed {
            desk.discard(&group);
            desk.turn();
            desk.screens.retirements += 1;
            assert_eq!(desk.turn(), 1);
            group = desk.one();
        }
        desk.show(&group);
        desk.told();
        desk.now += 10 * STILL_SCREEN;
        assert_eq!(desk.turn(), 0);
        desk.draw(3, PLACE);
        assert_eq!(desk.turn(), 1);
        let image = desk.draw(4, PLACE);
        desk.unwanted(image, false);
        desk.turn();
        assert_eq!(desk.told(), [], "missed before: {missed}");
    }
}

#[test]
fn an_image_that_was_used_first_is_shown_and_not_asked_for_again() {
    for outdated in [false, true] {
        let mut desk = Desk::shown();
        let image = desk.draw(2, PLACE);
        desk.unwanted(image, outdated);
        assert_eq!(desk.turn(), 1, "the use comes first");
        let group = desk.one();
        desk.may_be_shown = false;
        desk.turn();
        assert_eq!(desk.told(), []);
        assert!(desk.flow.unwanted.is_empty());
        desk.show(&group);
        assert_eq!(desk.told(), [(2, SHOWN)]);
    }
}

/// The newer answer waits already, so the next refresh has a picture. Engine
/// draws it whole, because the one before it was never shown.
#[test]
fn an_outdated_answer_goes_back_at_once_from_a_visible_window() {
    let mut desk = Desk::shown();
    desk.draw(2, PLACE);
    desk.turn();
    let group = desk.one();
    let outdated = desk.draw(3, PLACE);
    desk.draw(4, PLACE);
    desk.unwanted(outdated, true);
    assert_eq!(desk.turn(), 0);
    assert_eq!(desk.told(), [(3, WITHDRAWN)]);
    desk.show(&group);
    let group = desk.one();
    assert_eq!(frame(&group), 4);
    desk.told();
    desk.show(&group);
    let told = desk.told.try_iter().any(|told| {
        matches!(
            told,
            ImageCommand::Presented {
                frame: 4,
                full_damage: true,
                ..
            }
        )
    });
    assert!(told);
}

#[test]
fn a_first_image_that_no_frame_showed_comes_again_and_ends_the_admission() {
    let mut desk = Desk::new();
    desk.place(PLACE);
    desk.draw(1, PLACE);
    desk.turn();
    desk.run();
    desk.place(PLACE);
    let first = desk.one();
    desk.screens.retirements += 1;
    desk.discard(&first);
    assert_eq!(desk.turn(), 1);
    assert!(desk.run().is_empty(), "a new candidate for the layout");
    desk.place(PLACE);
    let second = desk.one();
    assert_eq!(frame(&second), 1);
    assert_ne!(transaction(&second), transaction(&first));
    desk.show(&second);
    assert!(desk.is_managed());
    assert_eq!(desk.told(), [(1, SHOWN)], "told once");
}

#[test]
fn a_superseded_image_keeps_its_name_and_comes_again() {
    let mut desk = Desk::new();
    desk.place(PLACE);
    desk.draw(1, PLACE);
    desk.turn();
    assert!(desk.run().is_empty());
    // What the layout does with an image that a later Present covers.
    let mut group = desk.layout.pre_admission_groups.pop_front().unwrap();
    group.superseded = true;
    desk.layout.released_admission_groups.push_back(group);
    let group = desk.one();
    assert!(group.software_present_submissions[0].superseded);
    assert_eq!(frame(&group), 1);
    desk.discard(&group);
    assert_eq!(desk.turn(), 0, "no frame has left an output since");
    desk.screens.retirements += 1;
    assert_eq!(desk.turn(), 1);
    assert_eq!(desk.turn(), 0);
    assert_eq!(desk.told(), []);
}

#[test]
fn an_image_that_the_layout_drops_is_submitted_again() {
    let mut desk = Desk::new();
    desk.place(PLACE);
    desk.draw(1, PLACE);
    desk.turn();
    assert!(desk.run().is_empty());
    desk.layout.pre_admission_groups.clear();
    // Nothing on the screen changes, so no frame may be waited for.
    assert_eq!(desk.turn(), 1);
    assert_eq!(desk.turn(), 0);
    assert!(desk.run().is_empty());
    desk.place(PLACE);
    let group = desk.one();
    assert_eq!(frame(&group), 1);
    desk.show(&group);
    assert_eq!(desk.told(), [(1, SHOWN)]);
}

#[test]
fn a_window_that_is_resized_while_an_image_is_on_its_way_gets_its_new_size() {
    let mut desk = Desk::shown();
    desk.draw(2, PLACE);
    assert_eq!(desk.turn(), 1);
    desk.place(SMALLER);
    desk.draw(3, SMALLER);
    assert_eq!(desk.turn(), 0, "one image at a time");
    let old = desk.one();
    assert_eq!(
        (frame(&old), old.transactions[0].target_geometry),
        (2, PLACE)
    );
    desk.show(&old);
    let new = desk.one();
    assert_eq!(frame(&new), 3);
    assert_eq!(new.transactions[0].target_geometry, SMALLER);
    let committed = |desk: &Desk| desk.layout.layout_epochs.committed_size(WINDOW);
    assert_eq!(committed(&desk), Some(size(PLACE)));
    // Its first use reaches no screen, the second one does.
    desk.screens.retirements += 1;
    desk.discard(&new);
    assert_eq!(desk.turn(), 1);
    let again = desk.one();
    assert_eq!(again.transactions[0].target_geometry, SMALLER);
    desk.show(&again);
    assert_eq!(committed(&desk), Some(size(SMALLER)));
    assert!(!desk.layout.awaiting_visual_commits.surface_awaiting(WINDOW));
    assert_eq!(desk.told(), [(2, SHOWN), (3, SHOWN)]);
}

/// The application draws on at the size that it has, because it was refused the
/// memory for the new one or has not come to it. The picture is shown at the
/// old place, and only a frame of the new size ends the wait for it.
#[test]
fn a_frame_of_the_old_size_is_shown_and_does_not_end_a_resize() {
    for new_place in [SMALLER, LARGER] {
        let mut desk = Desk::shown();
        desk.place(new_place);
        let committed = |desk: &Desk| desk.layout.layout_epochs.committed_size(WINDOW);
        for number in [2, 3] {
            desk.draw(number, PLACE);
            assert_eq!(desk.turn(), 1);
            let old = desk.one();
            assert!(desk.layout.pending.is_some(), "the resize is settled");
            assert_eq!(
                (frame(&old), old.transactions[0].target_geometry),
                (number, PLACE)
            );
            // Submitted again, it is still of the old size.
            desk.screens.retirements += 1;
            desk.discard(&old);
            assert_eq!(desk.turn(), 1);
            let again = desk.one();
            assert!(desk.layout.pending.is_some(), "the resize is settled");
            assert_eq!(again.transactions[0].target_geometry, PLACE);
            desk.show(&again);
            assert_eq!(committed(&desk), Some(size(PLACE)));
            assert_eq!(desk.told(), [(number, SHOWN)]);
        }

        desk.draw(4, new_place);
        assert_eq!(desk.turn(), 1);
        let new = desk.one();
        assert!(desk.layout.pending.is_none(), "the resize still waits");
        assert_eq!(
            (frame(&new), new.transactions[0].target_geometry),
            (4, new_place)
        );
        desk.show(&new);
        assert_eq!(committed(&desk), Some(size(new_place)));
        assert_eq!(desk.told(), [(4, SHOWN)]);
    }
}

/// No frame of the new size came in time. The old size is the window's again,
/// and its frames are shown and end the return to it.
#[test]
fn a_resize_that_no_frame_answers_gives_the_old_size_back() {
    let mut desk = Desk::shown();
    desk.place(SMALLER);
    desk.draw(2, PLACE);
    assert_eq!(desk.turn(), 1);
    let old = desk.one();
    desk.show(&old);
    // Only what the end of the wait asks for is delivered here.
    desk.controls = SessionControlQueue::default();
    assert!(desk.layout.force_pending_timeout());
    let expired = desk.layout.expire_pending(&mut desk.controls).unwrap();
    let outcome = expired.unwrap().update.commit.outcome;
    assert_eq!(outcome, TransactionOutcome::TimedOut);
    let (sender, commands) = std::sync::mpsc::sync_channel(1);
    let (_acknowledgements, receiver) = std::sync::mpsc::sync_channel(1);
    let now = Instant::now();
    desk.controls
        .service(&sender, &receiver, now, &mut Vec::new())
        .unwrap();
    let back = commands.try_recv().unwrap();
    let transaction = back.command.transaction();
    desk.native.control(back);
    assert_eq!(desk.native.placement(WINDOW).unwrap().0, PLACE);
    assert!(
        desk.layout
            .layout_epochs
            .acknowledge_recovery_configure(transaction, WINDOW)
    );
    desk.draw(3, PLACE);
    assert_eq!(desk.turn(), 1);
    let kept = desk.one();
    assert_eq!(
        (frame(&kept), kept.transactions[0].target_geometry),
        (3, PLACE)
    );
    desk.show(&kept);
    let committed = desk.layout.layout_epochs.committed_size(WINDOW);
    assert_eq!(committed, Some(size(PLACE)));
    assert_eq!(desk.told(), [(2, SHOWN), (3, SHOWN)]);
    // The window can be resized once more.
    desk.place(SMALLER);
    desk.draw(4, SMALLER);
    assert_eq!(desk.turn(), 1);
    let new = desk.one();
    assert!(desk.layout.pending.is_none());
    assert_eq!(new.transactions[0].target_geometry, SMALLER);
}

/// The place changed while the first image was drawn. The window opens at the
/// size that it has, and takes the new one after that.
#[test]
fn a_first_image_of_an_older_size_opens_the_window_at_that_size() {
    let mut desk = Desk::new();
    desk.place(PLACE);
    desk.place(SMALLER);
    desk.draw(1, PLACE);
    assert_eq!(desk.turn(), 1);
    assert!(desk.run().is_empty(), "the layout holds it");
    let opens_at = desk.layout.layout_epochs.recovery_extent(WINDOW);
    assert_eq!(opens_at, Some(size(PLACE)));
    assert!(desk.layout.constraint_relayout_required());
    // What the policy answers to that.
    desk.place(PLACE);
    let first = desk.one();
    assert_eq!(first.transactions[0].target_geometry, PLACE);
    desk.show(&first);
    assert!(desk.is_managed());
    desk.place(SMALLER);
    desk.draw(2, SMALLER);
    assert_eq!(desk.turn(), 1);
    let new = desk.one();
    assert!(desk.layout.pending.is_none());
    assert_eq!(new.transactions[0].target_geometry, SMALLER);
    desk.show(&new);
    assert_eq!(desk.told(), [(1, SHOWN), (2, SHOWN)]);
}

#[test]
fn a_closed_window_lets_no_image_go_on_without_its_pixels() {
    // Its image waits in the owner loop, before the news of its end.
    let mut desk = Desk::shown();
    desk.draw(2, PLACE);
    assert_eq!(desk.turn(), 1);
    desk.tell(ImageEvent::Closed(desk.name, WINDOW));
    assert_eq!(desk.turn(), 0);
    let group = desk.one();
    desk.discard(&group);
    desk.screens.retirements += 1;
    assert_eq!(desk.turn(), 0);
    assert!(desk.flow.held.is_empty() && desk.flow.again.is_empty());
    assert!(desk.flow.submitted.is_empty());
    assert!(desk.run().is_empty());

    // The layout holds its image.
    let mut desk = Desk::new();
    desk.place(PLACE);
    desk.draw(1, PLACE);
    desk.turn();
    assert!(desk.run().is_empty());
    desk.tell(ImageEvent::Closed(desk.name, WINDOW));
    desk.turn();
    assert!(desk.run().is_empty());
    assert_eq!(desk.turn(), 0);
    assert!(desk.flow.held.is_empty() && desk.flow.again.is_empty());
    assert_eq!(desk.told(), [], "a closed window hears nothing");
}

#[test]
fn a_hidden_window_submits_nothing_until_it_may_be_seen() {
    let mut desk = Desk::shown();
    desk.draw(2, PLACE);
    assert_eq!(desk.turn(), 1);
    let group = desk.one();
    desk.discard(&group);
    desk.may_be_shown = false;
    for _ in 0..5 {
        desk.screens.retirements += 1;
        assert_eq!(desk.turn(), 0);
    }
    desk.may_be_shown = true;
    assert_eq!(desk.turn(), 1);
    assert_eq!(frame(&desk.one()), 2);
}

#[test]
fn a_window_outside_every_output_submits_nothing_until_it_is_back() {
    let mut desk = Desk::shown();
    let place = |desk: &mut Desk, x| {
        desk.layout.layers.get_mut(&WINDOW).unwrap().geometry.x = x;
    };
    desk.draw(2, PLACE);
    for outside in [SCREEN.width, -PLACE.width] {
        place(&mut desk, outside);
        desk.screens.retirements += 1;
        assert_eq!(desk.turn(), 0);
    }
    // One column of it is enough.
    place(&mut desk, 1 - PLACE.width);
    assert_eq!(desk.turn(), 1);
}

#[test]
fn a_discarded_image_is_submitted_once_for_each_frame_that_leaves_an_output() {
    let mut desk = Desk::shown();
    desk.draw(2, PLACE);
    desk.turn();
    for _ in 0..4 {
        let group = desk.one();
        assert_eq!(frame(&group), 2);
        desk.discard(&group);
        for _ in 0..5 {
            assert_eq!(desk.turn(), 0);
        }
        desk.screens.retirements += 1;
        assert_eq!(desk.turn(), 1);
    }
    assert_eq!(desk.told(), []);
}

/// It was discarded without a flip, and nothing else moves: only time is left.
#[test]
fn a_discarded_image_on_a_still_screen_does_not_wait_for_ever() {
    let mut desk = Desk::shown();
    desk.draw(2, PLACE);
    desk.turn();
    for _ in 0..3 {
        let group = desk.one();
        desk.discard(&group);
        assert_eq!(desk.turn(), 0);
        desk.now += STILL_SCREEN - Duration::from_millis(1);
        assert_eq!(desk.turn(), 0);
        desk.now += Duration::from_millis(1);
        assert_eq!(desk.turn(), 1);
        assert_eq!(desk.turn(), 0, "once");
    }
    let group = desk.one();
    assert_eq!(frame(&group), 2);
    desk.show(&group);
    assert_eq!(desk.told(), [(2, SHOWN)]);
}

/// No application logs in here, and nothing serves its connection.
/// One open window for each application, as after its launch from the recipe.
/// They stay open as long as what comes with them.
pub(in crate::live_session) fn opened(
    applications: &[(&str, ClientAdmissionContext, SurfaceId)],
) -> (NativeWindows, impl Sized + use<>) {
    let mut native = NativeWindows::default();
    let mut kept = Vec::new();
    for (recipe, admission, surface) in applications {
        let (stream, application) = std::os::unix::net::UnixStream::pair().unwrap();
        let (path, keymap) = (ImagePath::Unproved, Arc::from(&b"map"[..]));
        let login = Box::new(NoLogin);
        let (connection, input) =
            WindowConnection::adopt(stream, path, keymap, login, Box::new(|| {})).unwrap();
        let (images, events, told) = ImageLink::pair(connection.wake());
        native.connect(ApplicationLink {
            recipe: (*recipe).into(),
            input,
            images: Some(images),
        });
        let opened = ImageEvent::Opened(WindowName::from_raw(1).unwrap(), *surface);
        events.send((*admission, opened)).unwrap();
        kept.push((application, connection, events, told));
    }
    native.turn(PLACE);
    (native, kept)
}

#[test]
fn an_application_with_two_windows_has_no_only_one() {
    let mut desk = Desk::new();
    let only = desk.native.only("demo").unwrap();
    assert_eq!(only.application, admission());
    assert!(desk.native.only("other").is_none());
    let second = SurfaceId::new(72, 1);
    let opened = ImageEvent::Opened(WindowName::from_raw(2).unwrap(), second);
    desk.events.send((admission(), opened)).unwrap();
    desk.native.turn(PLACE);
    assert!(desk.native.only("demo").is_none());
}

struct NoLogin;

impl FileAuthenticationFactory for NoLogin {
    fn create(
        &mut self,
        _: ConnectionId,
        _: Instant,
        _: sophia_9p::unix::Wake,
    ) -> Result<Box<dyn FileAuthentication>, Errno> {
        Ok(Box::new(Self))
    }
}

impl FileAuthentication for NoLogin {
    fn claims(&self, _: &AttachContext<'_>) -> Result<(), Errno> {
        Err(Errno::EACCES)
    }
    fn begin(&mut self, _: Fid, _: Instant) -> Result<Attempt, Errno> {
        Err(Errno::EACCES)
    }
    fn read(&mut self, _: Attempt, _: u64, _: u32, _: Instant) -> Result<ReadOutcome, Errno> {
        Err(Errno::EACCES)
    }
    fn commit(&mut self, _: Attempt, _: Instant) -> Result<(), Errno> {
        Err(Errno::EACCES)
    }
    fn check(&mut self, _: ConnectionId, _: Instant) -> Result<(), Errno> {
        Err(Errno::EACCES)
    }
    fn release(&mut self, _: Attempt, _: Instant) {}
    fn reset(&mut self, _: Instant) -> Result<(), Errno> {
        Ok(())
    }
    fn close(&mut self, _: Instant) {}
    fn poll(&mut self, _: Instant) -> Result<(), Errno> {
        Ok(())
    }
    fn drained(&self) -> bool {
        true
    }
    fn admitted(&self) -> bool {
        false
    }
    fn admission_context(&self) -> Option<ClientAdmissionContext> {
        None
    }
    fn wait(&self, _: Instant) -> Duration {
        Duration::from_secs(1)
    }
}

#[test]
fn a_closing_session_waits_for_no_native_window_to_take_a_new_size() {
    let mut desk = Desk::shown();
    // The window beside it has gone. Nobody hears of a new size any more.
    desk.place(SMALLER);
    desk.run();
    assert!(
        desk.layout.pending.is_some(),
        "the layout waits for a frame"
    );
    desk.native.close();
    desk.turn();
    assert!(desk.run().is_empty());
    assert!(desk.layout.pending.is_none());
    assert!(!desk.layout.layers.contains_key(&WINDOW));
    assert!(!desk.flow.has_windows());
    // The application has lost its connection, as an X client has.
    assert!(
        desk.events
            .send((admission(), ImageEvent::Closed(desk.name, WINDOW)))
            .is_err()
    );
    desk.turn();
    assert!(desk.batches.is_empty(), "it is removed once");
}
