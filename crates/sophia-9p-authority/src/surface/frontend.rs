//! The private native role owns the mapping from application slots to
//! surfaces. Session supplies fresh identities and routes the resulting batches.
use super::{ClientAdmissionContext, LAST, SurfaceService, UnixStream, io};
use crate::driver::{DriverService, Outcome, Presented, Target, Window};
use sophia_protocol::{
    AuthorityClientControlAck, AuthorityClientControlCommand, AuthorityClientId,
    AuthorityControlAck, AuthorityControlCommand, AuthorityControlOutcome,
    AuthorityCpuBufferSnapshot, AuthorityCpuBufferUpdate, AuthorityKind, AuthorityLocalId,
    AuthorityObservedTransactionBatch, AuthoritySurfacePresentationObservation,
    AuthoritySurfaceRouteObservation, BufferSource, LayoutNodeKind, Rect, Region, Size,
    SurfaceConstraints, SurfaceContentSet, SurfaceId, SurfacePlacementPreference,
    SurfacePresentationIntent, SurfacePresentationIntentKind, SurfacePresentationRole,
    SurfaceTransaction, SurfaceTransactionReadiness,
};
use std::sync::Arc;

struct Fill {
    slot: u8,
    surface: SurfaceId,
    handle: u64,
    color: u32,
    generation: u64,
    geometry: Rect,
}

pub struct SurfaceFrontend {
    service: SurfaceService,
    client: AuthorityClientId,
    fills: Vec<Fill>,
    focus: Option<SurfaceId>,
    window: Option<Window>,
    lost_focus: bool,
}

fn refused() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

impl SurfaceFrontend {
    pub fn new(
        stream: UnixStream,
        client: AuthorityClientId,
        admission: ClientAdmissionContext,
    ) -> io::Result<Self> {
        if client.raw() == 0 {
            return Err(refused());
        }
        Ok(Self {
            service: SurfaceService::new(stream, admission)?,
            client,
            fills: Vec::with_capacity(usize::from(LAST)),
            focus: None,
            window: None,
            lost_focus: false,
        })
    }

    /// Return the next requested slot. Only the owner allocates its surface and buffer.
    pub fn turn(&mut self) -> io::Result<Option<u8>> {
        self.service.turn()?;
        Ok(self.service.0.export().create.map(|(slot, _)| slot))
    }

    pub fn finished(&self) -> bool {
        self.service.finished()
    }

    fn check(&self, batch: &AuthorityObservedTransactionBatch) -> io::Result<()> {
        if batch.client != Some(self.client)
            || batch.admission != Some(self.service.admission()?)
            || self.service.finished()
        {
            return Err(refused());
        }
        Ok(())
    }

    pub fn create(
        &mut self,
        batch: &mut AuthorityObservedTransactionBatch,
        surface: SurfaceId,
        handle: u64,
        geometry: Rect,
    ) -> io::Result<()> {
        self.check(batch)?;
        let (slot, color) = self.service.0.export().create.ok_or_else(refused)?;
        if usize::from(slot) != self.fills.len() + 1
            || !surface.is_valid()
            || handle == 0
            || self
                .fills
                .iter()
                .any(|w| w.surface == surface || w.handle == handle)
        {
            return Err(refused());
        }
        let mut fill = Fill {
            slot,
            surface,
            handle,
            color,
            generation: 0,
            geometry,
        };
        Self::paint(batch, &mut fill, geometry)?;
        self.service.take_create();
        self.fills.push(fill);
        Ok(())
    }

    fn paint(
        batch: &mut AuthorityObservedTransactionBatch,
        window: &mut Fill,
        geometry: Rect,
    ) -> io::Result<()> {
        if !(1..=1280).contains(&geometry.width) || !(1..=720).contains(&geometry.height) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let surface = window.surface;
        let handle = window.handle;
        let create = window.generation == 0;
        if create {
            batch.surface_routes.push(AuthoritySurfaceRouteObservation {
                surface,
                client: batch.client.ok_or_else(refused)?,
                admission: batch.admission,
            });
            let role = SurfacePresentationRole::PolicyManaged;
            let kind = LayoutNodeKind::Toplevel;
            let placement_preference = SurfacePlacementPreference::Default;
            let constraints = SurfaceConstraints {
                min_size: None,
                max_size: None,
            };
            let stack_rank = u32::from(window.slot);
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
                    generation: 1,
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
                generation: 1,
            });
        }
        let size = Size {
            width: geometry.width,
            height: geometry.height,
        };
        let previous = window.generation;
        window.generation = previous.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
        batch
            .cpu_buffer_updates
            .push(AuthorityCpuBufferUpdate::Replace(
                AuthorityCpuBufferSnapshot {
                    handle,
                    drawable: AuthorityLocalId::new(u64::from(surface.index()), 1),
                    size,
                    stride: size.width as u32 * 4,
                    format: u32::from_le_bytes(*b"XR24"),
                    generation: window.generation,
                    bytes: Arc::new(
                        window
                            .color
                            .to_le_bytes()
                            .repeat((size.width * size.height) as usize),
                    ),
                },
            ));
        batch.transactions.push(SurfaceTransaction {
            transaction: batch.transaction,
            authority: AuthorityKind::SophiaNative,
            surface,
            namespace: Some(batch.admission.ok_or_else(refused)?.namespace.id),
            target_geometry: geometry,
            input_region: None,
            content: SurfaceContentSet::singleton(BufferSource::CpuBuffer { handle }, size),
            presentation_extent: size,
            damage: Region::single(Rect {
                x: 0,
                y: 0,
                ..geometry
            }),
            readiness: SurfaceTransactionReadiness::Ready,
            timeout_msec: 250,
            previous_committed_generation: previous,
        });

        window.geometry = geometry;
        Ok(())
    }

    pub fn control(
        &mut self,
        batch: &mut AuthorityObservedTransactionBatch,
        route: AuthorityClientControlCommand,
    ) -> io::Result<AuthorityClientControlAck> {
        use AuthorityControlCommand::*;
        self.check(batch)?;
        let cmd = route.command;
        let target = cmd.surface();
        if route.client != self.client || !self.fills.iter().any(|w| w.surface == target) {
            return Err(refused());
        }
        let update = match cmd {
            AdmitSurface { geometry, .. } | ConfigureSurface { geometry, .. } => {
                Some((target, Some(geometry)))
            }
            FocusSurface { .. } => {
                // Repaint the losing window after the new placement commits.
                self.focus
                    .replace(target)
                    .filter(|old| *old != target)
                    .map(|old| (old, None))
            }
            ClearFocus { .. } => {
                self.focus = None;
                None
            }
            PublishMetadataRule { .. } => None,
            SetPresentationState { state, .. } | RestorePresentationState { state, .. }
                if !state.minimized =>
            {
                None
            }
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        if self.window.is_some() && self.focus != self.fills.last().map(|w| w.surface) {
            self.lost_focus = true;
        }
        if let Some((surface, geometry)) = update {
            let window = self
                .fills
                .iter_mut()
                .find(|w| w.surface == surface)
                .ok_or_else(refused)?;
            let geometry = geometry.unwrap_or(window.geometry);
            Self::paint(batch, window, geometry)?;
        }
        Ok(AuthorityClientControlAck {
            client: self.client,
            acknowledgement: AuthorityControlAck {
                kind: cmd.kind(),
                transaction: cmd.transaction(),
                surface: target,
                outcome: AuthorityControlOutcome::Delivered,
            },
        })
    }

    fn target(&self) -> io::Result<Target> {
        let w = self.fills.get(usize::from(LAST - 1)).ok_or_else(refused)?;
        Ok(Target {
            application: self.service.admission()?,
            surface: w.surface,
        })
    }

    /// Report only completed presentations, in the role's creation order.
    pub fn presented(&mut self, target: Target, geometry: Rect) -> io::Result<bool> {
        if target.application != self.service.admission()? || self.lost_focus {
            return Err(refused());
        }
        if self.focus != Some(target.surface) {
            return if self.window.is_some() {
                Err(refused())
            } else {
                Ok(false)
            };
        }
        let files = self.service.0.export();
        if files.event.is_none()
            && files.created > files.focused
            && self
                .fills
                .get(usize::from(files.focused))
                .is_some_and(|w| w.surface == target.surface)
        {
            self.service.focused(
                files.focused + 1,
                geometry.width.try_into().map_err(|_| refused())?,
                geometry.height.try_into().map_err(|_| refused())?,
            )?;
        }
        Ok(self.service.ready() && self.target()? == target)
    }

    fn resolve(&self, driver: &DriverService, scene: &impl Presented) -> io::Result<Target> {
        let target = self.target()?;
        if self.lost_focus
            || self.focus != Some(target.surface)
            || scene.keyboard(driver.seat()) != Some(target)
            || self.service.0.export().ended
        {
            return Err(refused());
        }
        Ok(target)
    }

    pub fn bind(
        &mut self,
        driver: &mut DriverService,
        scene: &impl Presented,
    ) -> io::Result<Window> {
        if self.window.is_some() || !self.service.ready() {
            return Err(refused());
        }
        let window = driver
            .register_native(self.resolve(driver, scene)?)
            .map_err(|_| refused())?;
        self.window = Some(window);
        Ok(window)
    }

    pub fn commit(
        &mut self,
        driver: &mut DriverService,
        scene: &impl Presented,
    ) -> io::Result<Option<Outcome>> {
        let window = self.window.ok_or_else(refused)?;
        let target = self.resolve(driver, scene)?;
        Ok(driver.commit_native(scene, window, target, |event| self.service.input(event)))
    }

    /// Releases stay with the original surface even after its grant ends.
    pub fn drain(&mut self, driver: &mut DriverService, ending: bool) -> io::Result<()> {
        let window = self.window.ok_or_else(refused)?;
        if self.service.ready() {
            if let Some(event) = driver.next_event(window) {
                self.service.input(event)?;
            } else if ending {
                self.service.end()?;
            }
        }
        Ok(())
    }

    pub fn surfaces(&self) -> impl DoubleEndedIterator<Item = SurfaceId> + '_ {
        self.fills.iter().map(|w| w.surface)
    }
}
