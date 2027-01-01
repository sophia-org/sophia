//! Private test join of the shared byte receiver and the shell's existing
//! resource store. The caller is the role owner. It checks the live output,
//! allocation, topology, journal credits and exact scope before each visit.
//! This layer never negotiates a role or opens a channel.
use super::*;
use crate::EngineInstance;
use crate::private_transfer::{
    Failure, Input, Offer, Receiver, Request, Reuse, Scope, Step, Target,
};
use std::time::Instant;

#[cfg(all(
    feature = "experimental-panel-transfer",
    feature = "experimental-native-frame-transaction"
))]
pub(super) mod frames;

#[cfg(feature = "experimental-output-bindings")]
pub(super) mod output;

struct Pending {
    resource: ContentResourceId,
    owner: Arc<()>,
}

/// One component output, two Session destinations and at most one issued
/// request. A resource may outlive this owner through an ordinary CPU lease.
pub struct PanelReceiver<I> {
    pub(crate) input: Receiver<I>,
    scope: Scope,
    engine: EngineInstance,
    pending: Option<Pending>,
    #[cfg(feature = "experimental-output-bindings")]
    waiting: Option<output::OutputPanelReservation>,
    #[cfg(feature = "experimental-panel-transfer")]
    pub(crate) work: Option<sophia_wake::Notifier>,
}

/// The description comes from the live allocation owner. The byte stream
/// cannot select either the allocation or the resource generation.
#[derive(Clone)]
pub struct PanelUpload {
    pub description: ContentResourceBegin,
    pub transaction: TransactionId,
    pub transfer: u64,
    pub offer: Offer,
}

impl<I: Input> PanelReceiver<I> {
    pub fn new(input: Receiver<I>, scope: Scope, engine: EngineInstance) -> Result<Self, Failure> {
        if !matches!(scope.target, Target::Component(_)) {
            return Err(Failure::Invalid);
        }
        Ok(Self {
            input,
            scope,
            engine,
            pending: None,
            #[cfg(feature = "experimental-output-bindings")]
            waiting: None,
            #[cfg(feature = "experimental-panel-transfer")]
            work: None,
        })
    }

    /// Do not spend an offer if an old reader has both places tied up or
    /// the store lacks credit. Issue no byte request on either refusal.
    pub fn start(
        &mut self,
        store: &mut ContentResourceStore,
        upload: PanelUpload,
        now: Instant,
        now_msec: u64,
    ) -> Result<Request, Failure> {
        self.validate_upload(store, &upload)?;
        self.start_validated(
            store,
            upload,
            now,
            now_msec,
            ContentResourceStore::begin_isb,
        )
    }

    fn validate_upload(
        &self,
        store: &ContentResourceStore,
        upload: &PanelUpload,
    ) -> Result<(), Failure> {
        #[cfg(feature = "experimental-output-bindings")]
        if self.waiting.is_some() {
            return Err(Failure::Busy);
        }
        if self.pending.is_some() {
            return Err(Failure::Busy);
        }
        let description = &upload.description;
        let offer = upload.offer;
        if description.grant != store.grant()
            || description.grant.connection_epoch != self.scope.connection
            || description.grant.content_grant_epoch != self.scope.grant
        {
            return Err(Failure::Stale);
        }
        let layout = offer.layout;
        if layout.format != 1
            || description.pixel_format != 1
            || layout.size.width.try_into().ok() != Some(description.width_px)
            || layout.size.height.try_into().ok() != Some(description.height_px)
            || layout.bytes().map(|n| n as u64) != Some(description.total_bytes)
        {
            return Err(Failure::Invalid);
        }
        Ok(())
    }

    fn start_validated(
        &mut self,
        store: &mut ContentResourceStore,
        upload: PanelUpload,
        now: Instant,
        now_msec: u64,
        begin: impl FnOnce(
            &mut ContentResourceStore,
            TransactionId,
            ContentResourceBegin,
            u64,
        ) -> Result<(), ContentStoreError>,
    ) -> Result<Request, Failure> {
        let PanelUpload {
            description,
            transaction,
            transfer,
            offer,
        } = upload;
        let resource = description.resource;
        let owner = Arc::new(());
        let request = self.input.reserve_request(
            self.scope,
            offer,
            transfer,
            now,
            Reuse::ReleasedPanel,
            || {
                // Same generation, aggregate bytes, resident places and response
                // credits as the other CPU paths. The binding is private to this
                // particular reservation, even between identical test grants.
                begin(store, transaction, description, now_msec).map_err(|e| match e {
                    ContentStoreError::Budget => Failure::Budget,
                    ContentStoreError::Stale | ContentStoreError::Revoked => Failure::Stale,
                    _ => Failure::Invalid,
                })?;
                store.transfers.get_mut(&resource).expect("reserved").panel =
                    Some(Arc::downgrade(&owner));
                Ok(())
            },
        )?;
        self.pending = Some(Pending { resource, owner });
        Ok(request)
    }

    /// One bounded receive. Complete means that bytes are ready for the
    /// owner's final authority check. No renderer can lease them yet.
    pub fn read(
        &mut self,
        store: &mut ContentResourceStore,
        scope: Scope,
        now: Instant,
    ) -> Result<Step, Failure> {
        self.advance(store, scope, Some(now))
    }

    /// After a fresh custody and topology check. No second copy or scan.
    /// Only the store emits ResourceStatus. Journal it before producer release.
    pub fn publish(
        &mut self,
        store: &mut ContentResourceStore,
        scope: Scope,
    ) -> Result<Step, Failure> {
        self.advance(store, scope, None)
    }

    #[cfg(all(
        any(test, feature = "experimental-panel-transfer"),
        target_os = "linux"
    ))]
    pub(crate) fn validate_panel_offer(
        &self,
        layout: crate::WindowImageLayout,
        damage: Rect,
        transfer: u64,
    ) -> Result<(), Failure> {
        self.input
            .validate_offer(layout, damage, transfer)
            .map(|_| ())
    }
    #[cfg(all(
        any(test, feature = "experimental-panel-transfer"),
        target_os = "linux"
    ))]
    pub(crate) fn skip_panel_offer(&mut self) {
        self.input.invalidate_baseline();
    }

    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn discard_panel_copy(
        &mut self,
        store: &mut ContentResourceStore,
    ) -> Result<(), Failure> {
        let (resource, transfer) = self.reservation(store)?;
        if transfer.stopped.is_some() {
            return Err(Failure::Stale);
        }
        self.input.discard_complete(self.scope)?;
        self.pending = None;
        store.abort_finished(resource, ContentReason::Cancelled, None);
        Ok(())
    }

    fn reservation<'a>(
        &self,
        store: &'a ContentResourceStore,
    ) -> Result<(ContentResourceId, &'a Transfer), Failure> {
        let pending = self.pending.as_ref().ok_or(Failure::Incomplete)?;
        let resource = pending.resource;
        let transfer = store
            .transfers
            .get(&resource)
            .filter(|t| {
                t.panel
                    .as_ref()
                    .is_some_and(|p| p.ptr_eq(&Arc::downgrade(&pending.owner)))
            })
            .ok_or(Failure::Stale)?;
        Ok((resource, transfer))
    }

    fn advance(
        &mut self,
        store: &mut ContentResourceStore,
        scope: Scope,
        read_at: Option<Instant>,
    ) -> Result<Step, Failure> {
        let (resource, transfer) = self.reservation(store)?;
        if let Some((reason, transaction)) = transfer.stopped {
            self.input.close();
            self.pending = None;
            store.abort_finished(resource, reason, Some(transaction));
            return Err(Failure::Stale);
        }
        let arrived = match read_at {
            Some(now) => self.input.turn(scope, now),
            None => self.input.publish(scope).and_then(|_| {
                let image = self
                    .input
                    .reference(scope, self.engine)
                    .ok_or(Failure::Incomplete)?;
                store.accept_cpu(resource, |description| {
                    ContentResourceLease::panel(
                        description,
                        image,
                        self.input.opaque(),
                        #[cfg(feature = "experimental-panel-transfer")]
                        self.work.clone(),
                    )
                });
                Ok(Step::Complete)
            }),
        };
        match arrived {
            Err(failure) => {
                self.input.close();
                let reason = match failure {
                    Failure::Deadline => ContentReason::Timeout,
                    Failure::Stale => ContentReason::Revoked,
                    Failure::Format | Failure::WrongTransfer => ContentReason::Malformed,
                    _ => ContentReason::Incomplete,
                };
                store.abort_finished(resource, reason, None);
                self.pending = None;
            }
            Ok(Step::Complete) if read_at.is_none() => self.pending = None,
            _ => {}
        }
        arrived
    }
}

impl ContentResourceStore {
    /// Only the offer's own status has prepaid space in the transfer
    /// journal. Older releases belong to the ordinary outbox, even if
    /// they have the same transaction number on the control stream.
    #[cfg(all(
        any(test, feature = "experimental-panel-transfer"),
        target_os = "linux"
    ))]
    pub(crate) fn claim_panel_status(
        &mut self,
        transaction: TransactionId,
        status: &ShellContentRecord,
    ) -> bool {
        if !matches!(status, ShellContentRecord::ResourceStatus(_)) {
            return false;
        }
        let Some(index) = self
            .events
            .iter()
            .rposition(|event| event.transaction == transaction && &event.record == status)
        else {
            return false;
        };
        self.events.remove(index);
        true
    }

    /// The peer spent this generation on an offer that was cancelled before
    /// any copy began. Spend it here too, or its next one could never begin.
    #[cfg(all(
        any(test, feature = "experimental-panel-transfer"),
        any(
            target_os = "linux",
            all(target_os = "macos", feature = "experimental-private-wm-test")
        )
    ))]
    pub(crate) fn skip_panel_generation(&mut self, key: ContentResourceId) {
        #[cfg(feature = "experimental-output-bindings")]
        if self.output.bar_names.is_some() {
            return;
        }
        if self.is_next_generation(key) {
            self.record_generation(key);
        }
    }

    // There is no outstanding worker in this path. Once the owner goes away
    // it cannot complete again, even if its file and all callbacks vanished.
    pub(super) fn collect_lost_panel_uploads(&mut self) {
        let abandoned: Vec<_> = self
            .transfers
            .iter()
            .filter_map(|(&id, transfer)| {
                (transfer.panel.as_ref()?.strong_count() == 0).then_some((id, transfer.stopped))
            })
            .collect();
        for (id, stopped) in abandoned {
            match stopped {
                Some((reason, tx)) => self.abort_finished(id, reason, Some(tx)),
                None => self.abort_finished(id, ContentReason::Incomplete, None),
            }
        }
    }
}

#[path = "../../../tests/support/panel_receiver.rs"]
mod fixture;
