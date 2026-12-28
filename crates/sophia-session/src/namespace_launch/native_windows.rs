//! Native applications as one more authority of windows beside the X frontend:
//! each window enters the layout like any other, and what the layout decides
//! reaches the application as its size, its focus or a request to close.
use super::ApplicationLink;
use super::image_service::{ImageCommand, ImageLink};
use super::images::{ImageEvent, UnwantedImage};
use sophia_9p_authority::driver::Target;
use sophia_9p_authority::windows::{ApplicationId, WindowInputs};
use sophia_protocol::application_files::WindowName;
use sophia_protocol::pixel_ring::PresentedResult;
use sophia_protocol::{
    AuthorityClientControlAck, AuthorityClientControlCommand, AuthorityClientId,
    AuthorityControlAck, AuthorityControlCommand, AuthorityControlOutcome,
    AuthorityObservedTransactionBatch, AuthoritySurfacePresentationObservation,
    AuthoritySurfaceRouteObservation, ClientAdmissionContext, LayoutNodeKind, NamespaceId, Rect,
    SurfaceConstraints, SurfaceId, SurfacePlacementPreference, SurfacePresentationIntent,
    SurfacePresentationIntentKind, SurfacePresentationRole, TransactionId,
};
use sophia_runtime::WindowImageRef;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError};

/// The X frontend counts its clients from 1 and never gets here.
const FIRST_CLIENT: u64 = 1 << 62;
/// Below are the numbers of window images, above those of layout epochs.
const FIRST_TRANSACTION: u64 = (1 << 62) + (1 << 61);
/// shortcut: every window is drawn at scale 1. Take the output's scale when an
/// output has another.
const SCALE: u32 = 120;

/// What an application's windows have done since the last turn.
#[derive(Default)]
pub struct NativeTurn {
    /// For the layout, in order.
    pub batches: Vec<AuthorityObservedTransactionBatch>,
    /// For Engine's queues, after the batches.
    pub accepted: Vec<(SurfaceId, WindowImageRef)>,
    /// Behind those.
    pub unwanted: Vec<UnwantedImage>,
}

struct Client {
    recipe: Arc<str>,
    input: ApplicationId,
    images: ImageLink,
    windows: BTreeMap<SurfaceId, Window>,
}

struct Window {
    name: WindowName,
    admission: ClientAdmissionContext,
    /// Where the layout put it last. None until it did.
    place: Option<Rect>,
}

/// The layout's commands and the way back for what became of each.
pub struct NativeControls {
    pub commands: Receiver<AuthorityClientControlCommand>,
    pub acknowledgements: SyncSender<AuthorityClientControlAck>,
    /// Rings the owner, who reads the acknowledgements.
    pub wake: sophia_wake::Notifier,
    /// The one that found the way back full.
    pub held: Option<AuthorityClientControlAck>,
}

#[derive(Default)]
pub struct NativeWindows {
    clients: BTreeMap<AuthorityClientId, Client>,
    /// Which window hears what. It also serves applications without images.
    /// Shared with the one place that routed input goes through.
    pub inputs: Rc<RefCell<WindowInputs>>,
    connected: u64,
    transactions: u64,
    closed: bool,
}

impl NativeWindows {
    /// Stands for whichever application took an input event.
    pub const ANY_CLIENT: AuthorityClientId = AuthorityClientId::from_raw(FIRST_CLIENT);

    pub fn is_native(client: AuthorityClientId) -> bool {
        client.raw() >= FIRST_CLIENT
    }

    /// Session is ending. As the X frontend does with its clients, the next turn
    /// disconnects every application and removes its windows, so that the layout
    /// waits for none of them. None connects again.
    pub fn close(&mut self) {
        self.closed = true;
    }

    pub fn connect(&mut self, link: ApplicationLink) {
        if self.closed {
            return;
        }
        let input = self.inputs.borrow_mut().connect(link.input);
        // Without images it can open no window.
        let Some(images) = link.images else {
            return;
        };
        let client = AuthorityClientId::from_raw(FIRST_CLIENT + self.connected);
        self.connected += 1;
        self.clients.insert(
            client,
            Client {
                recipe: link.recipe,
                input,
                images,
                windows: BTreeMap::new(),
            },
        );
    }

    pub fn connected(&self, client: AuthorityClientId) -> bool {
        self.clients.contains_key(&client)
    }

    /// The recipe under which this Session launched the application of a window
    /// that is open now. None for any other, such as one of an X client.
    pub fn recipe(&self, target: Target) -> Option<&str> {
        self.clients.values().find_map(|client| {
            let window = client.windows.get(&target.surface)?;
            (window.admission == target.application).then_some(&*client.recipe)
        })
    }

    /// Every open window, with the recipe under which this Session launched its
    /// application.
    pub fn targets(&self) -> impl Iterator<Item = (&str, Target)> {
        self.clients.values().flat_map(|client| {
            client.windows.iter().map(|(&surface, window)| {
                let application = window.admission;
                (
                    &*client.recipe,
                    Target {
                        application,
                        surface,
                    },
                )
            })
        })
    }

    /// The only open window of the only application from this recipe. None if
    /// there is another of either, so that nobody has to choose.
    pub fn only(&self, recipe: &str) -> Option<Target> {
        let mut clients = self.clients.values().filter(|c| *c.recipe == *recipe);
        let (client, None) = (clients.next()?, clients.next()) else {
            return None;
        };
        let mut windows = client.windows.iter();
        let ((&surface, window), None) = (windows.next()?, windows.next()) else {
            return None;
        };
        Some(Target {
            application: window.admission,
            surface,
        })
    }

    /// `preferred` is where a new window asks to be. The policy decides.
    pub fn turn(&mut self, preferred: Rect) -> NativeTurn {
        let mut turn = NativeTurn::default();
        let _ = self.inputs.borrow_mut().poll();
        let mut ended = Vec::new();
        for (&id, client) in &mut self.clients {
            if self.closed {
                ended.push(id);
                continue;
            }
            loop {
                match client.images.events.try_recv() {
                    Ok((admission, ImageEvent::Opened(name, surface))) => {
                        // One that has gone already is told by Closed.
                        self.inputs.borrow_mut().place(surface, client.input, name);
                        let place = None;
                        let window = Window {
                            name,
                            admission,
                            place,
                        };
                        client.windows.insert(surface, window);
                        let mut batch = batch(&mut self.transactions, id, admission);
                        open(&mut batch, surface, preferred);
                        turn.batches.push(batch);
                    }
                    Ok((_, ImageEvent::Accepted(name, image))) => {
                        let mut windows = client.windows.iter();
                        if let Some((&surface, _)) = windows.find(|(_, window)| window.name == name)
                        {
                            turn.accepted.push((surface, image));
                        }
                    }
                    Ok((_, ImageEvent::Unwanted(image))) => turn.unwanted.push(image),
                    Ok((admission, ImageEvent::Closed(_, surface))) => {
                        if client.windows.remove(&surface).is_some() {
                            let mut batch = batch(&mut self.transactions, id, admission);
                            batch.removed_surfaces.push(surface);
                            turn.batches.push(batch);
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        ended.push(id);
                        break;
                    }
                }
            }
        }
        for id in ended {
            let windows = self.clients.remove(&id).into_iter();
            for (surface, window) in windows.flat_map(|client| client.windows) {
                let mut batch = batch(&mut self.transactions, id, window.admission);
                batch.removed_surfaces.push(surface);
                turn.batches.push(batch);
            }
        }
        turn
    }

    /// Carries out the waiting commands, as many as can be acknowledged.
    pub fn service(&mut self, controls: &mut NativeControls) {
        loop {
            if let Some(ack) = controls.held.take() {
                controls.wake.notify();
                if let Err(TrySendError::Full(ack)) = controls.acknowledgements.try_send(ack) {
                    controls.held = Some(ack);
                    return;
                }
            }
            let Ok(route) = controls.commands.try_recv() else {
                return;
            };
            if Self::is_native(route.client) {
                controls.held = Some(self.control(route));
            } else {
                // The X frontend answers for its own. No native window is it.
                self.inputs
                    .borrow_mut()
                    .focus(Some(route.command.surface()));
            }
        }
    }

    /// Carries out what the layout decided for a window of `route.client`.
    pub fn control(&mut self, route: AuthorityClientControlCommand) -> AuthorityClientControlAck {
        let command = route.command;
        AuthorityClientControlAck {
            client: route.client,
            acknowledgement: AuthorityControlAck {
                kind: command.kind(),
                transaction: command.transaction(),
                surface: command.surface(),
                outcome: self.carry_out(route.client, command),
            },
        }
    }

    fn carry_out(
        &mut self,
        client: AuthorityClientId,
        command: AuthorityControlCommand,
    ) -> AuthorityControlOutcome {
        use AuthorityControlCommand::*;
        let Some(client) = self.clients.get_mut(&client) else {
            return AuthorityControlOutcome::ClientGone;
        };
        let surface = command.surface();
        let Some(placed) = client.windows.get_mut(&surface) else {
            return AuthorityControlOutcome::UnknownSurface;
        };
        let window = placed.name;
        let sent = match command {
            AdmitSurface { geometry, .. } | ConfigureSurface { geometry, .. } => {
                let sides = (
                    u32::try_from(geometry.width),
                    u32::try_from(geometry.height),
                );
                let (Ok(width @ 1..), Ok(height @ 1..)) = sides else {
                    return AuthorityControlOutcome::InvalidSize;
                };
                placed.place = Some(geometry);
                client.images.send(ImageCommand::Configure {
                    window,
                    size: (width, height),
                    scale: SCALE,
                })
            }
            CloseSurface { .. } | AskToClose { .. } => {
                client.images.send(ImageCommand::Close { window })
            }
            FocusSurface { .. } => {
                self.inputs.borrow_mut().focus(Some(surface));
                true
            }
            ClearFocus { .. } => {
                self.inputs.borrow_mut().focus(None);
                true
            }
            // The application hears of none of these.
            PublishMetadataRule { .. }
            | SetPresentationState { .. }
            | RestorePresentationState { .. }
            | WithdrawSurface { .. } => true,
        };
        if sent {
            AuthorityControlOutcome::Delivered
        } else {
            AuthorityControlOutcome::ClientGone
        }
    }

    /// Where the layout put a window, and whose it is.
    pub fn placement(&self, surface: SurfaceId) -> Option<(Rect, NamespaceId)> {
        let mut clients = self.clients.values();
        let window = clients.find_map(|client| client.windows.get(&surface))?;
        Some((window.place?, window.admission.namespace.id))
    }

    /// An empty batch of a window's client for a transaction from elsewhere.
    pub fn batch(
        &self,
        surface: SurfaceId,
        transaction: TransactionId,
    ) -> Option<AuthorityObservedTransactionBatch> {
        self.clients.iter().find_map(|(&id, client)| {
            let window = client.windows.get(&surface)?;
            Some(empty_batch(transaction, id, window.admission))
        })
    }

    /// What became of an accepted frame, and whether all of the window was drawn
    /// for it. Nothing for a window that has gone.
    pub fn presented(
        &self,
        surface: SurfaceId,
        frame: u64,
        result: PresentedResult,
        full_damage: bool,
    ) {
        for client in self.clients.values() {
            if let Some(window) = client.windows.get(&surface) {
                client.images.send(ImageCommand::Presented {
                    window: window.name,
                    frame,
                    result,
                    full_damage,
                });
            }
        }
    }
}

fn open(batch: &mut AuthorityObservedTransactionBatch, surface: SurfaceId, geometry: Rect) {
    let role = SurfacePresentationRole::PolicyManaged;
    let kind = LayoutNodeKind::Toplevel;
    let placement_preference = SurfacePlacementPreference::Default;
    let constraints = SurfaceConstraints {
        min_size: None,
        max_size: None,
    };
    let (stack_rank, generation) = (0, 1);
    batch.surface_routes.push(AuthoritySurfaceRouteObservation {
        surface,
        client: batch.client.expect("a native batch names its client"),
        admission: batch.admission,
    });
    batch
        .surface_presentations
        .push(AuthoritySurfacePresentationObservation {
            surface,
            role,
            kind,
            placement_preference,
            owner: None,
            stack_rank,
            mapped: false,
            geometry,
            constraints,
            generation,
        });
    batch.presentation_intents.push(SurfacePresentationIntent {
        surface,
        kind: SurfacePresentationIntentKind::Request,
        role,
        surface_kind: kind,
        placement_preference,
        presentation_owner: None,
        stack_rank,
        geometry,
        constraints,
        generation,
    });
}

fn batch(
    transactions: &mut u64,
    client: AuthorityClientId,
    admission: ClientAdmissionContext,
) -> AuthorityObservedTransactionBatch {
    let transaction = TransactionId::from_raw(FIRST_TRANSACTION + *transactions);
    *transactions += 1;
    empty_batch(transaction, client, admission)
}

fn empty_batch(
    transaction: TransactionId,
    client: AuthorityClientId,
    admission: ClientAdmissionContext,
) -> AuthorityObservedTransactionBatch {
    AuthorityObservedTransactionBatch {
        client: Some(client),
        admission: Some(admission),
        surface_routes: Vec::new(),
        transaction,
        transactions: Vec::new(),
        surface_presentations: Vec::new(),
        presentation_intents: Vec::new(),
        removed_surfaces: Vec::new(),
        surface_output_reservations: Vec::new(),
        cpu_buffer_updates: Vec::new(),
        raster_responses: Vec::new(),
        input_regions: Vec::new(),
        dma_buf_registrations: Vec::new(),
        fence_registrations: Vec::new(),
        present_submissions: Vec::new(),
        software_present_submissions: Vec::new(),
        released_dma_bufs: Vec::new(),
        released_fences: Vec::new(),
        protocol_errors: Vec::new(),
        expected_protocol_errors: Vec::new(),
        metadata: Vec::new(),
        selection_owner_change: false,
        selection_conversion: false,
        pointer_cursor: None,
    }
}
