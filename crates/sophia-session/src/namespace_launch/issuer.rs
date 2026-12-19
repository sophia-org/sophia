//! The publisher, role dispatch and Factotum waits live entirely on a
//! protected issuer worker. Only that worker can administer these grants.
use super::*;
use crate::launch_authentication::grants::{Context, Conversation, Life, Reservation};
use sophia_config::namespace_policy::IssuerPolicy;
use sophia_portal::recipient_object::PortalObjectRecipient;
use sophia_protocol::provision::{ListedGrant, Request};
use sophia_runtime::provision::{Issuer, Recipient, Settlement};
use std::{num::NonZeroU64, time::Duration};

pub(crate) struct Assignment {
    pub policy: IssuerPolicy,
    pub recipes: BTreeMap<String, (Arc<LoadedNamespaceRecipe>, RecipeLaunchTarget)>,
    pub prompts: Option<Arc<PolicyProvider>>,
}

/// The issuer never owns the presentation lifetime. Each grant captures
/// the particular live edge it was issued against, even across reconnects.
pub(crate) struct PolicyProvider {
    recipe: String,
    pub desk: Arc<sophia_portal::coordinator::PortalPrompts>,
    edge: Mutex<std::sync::Weak<()>>,
}

impl PolicyProvider {
    pub fn new(recipe: String) -> Self {
        Self {
            recipe,
            desk: Arc::new(
                sophia_portal::coordinator::PortalPrompts::new(Duration::from_secs(30))
                    .expect("trial prompt budget"),
            ),
            edge: Mutex::default(),
        }
    }

    pub fn presented(&self, edge: &Arc<()>) -> bool {
        self.edge.try_lock().is_ok_and(|mut binding| {
            *binding = Arc::downgrade(edge);
            true
        })
    }

    pub fn current_edge(&self) -> Option<std::sync::Weak<()>> {
        let edge = self.edge.lock().ok()?.clone();
        (edge.strong_count() != 0).then_some(edge)
    }
}

pub(super) struct Handoff {
    pub recipe: String,
    pub approval: sophia_portal::handoff::Approval,
    pub policy: Arc<dyn sophia_portal::coordinator::PortalPolicy>,
    pub fence: sophia_portal::execution_fence::PortalExecutionFence,
    pub revision: u64,
}

pub(super) struct Office {
    pub handoff: Option<Handoff>,
    pub assignment: Assignment,
    pub context: Context,
    pub registry: Arc<Mutex<NamespaceRegistry>>,
    pub parent: NamespaceViewLease,
    pub wake: sophia_wake::Notifier,
    pub issued: Vec<Grant>,
    pub launch: u64,
}

pub(super) struct Grant {
    name: String,
    life: Arc<Life>,
    duration: Duration,
    _names: NamespaceRecipeOwner,
    workers: Vec<dispatch::DispatchWorker>,
    registration: Reservation,
    issuer: u64,
    reason: Option<&'static str>,
}
impl Drop for Grant {
    fn drop(&mut self) {
        self.life.revoke();
        for worker in &self.workers {
            worker.stop();
        }
        tracing::info!(issuer=self.issuer, grant=self.registration.id.get(), recipe=%self.name,reason=self.reason.unwrap_or("issuer stopped"),"independent grant ended");
    }
}
impl Office {
    pub fn expire(&mut self) {
        self.issued.retain_mut(|item| {
            item.reason = item.reason.or_else(|| item.life.end_reason()).or_else(|| {
                item.workers
                    .iter()
                    .any(dispatch::DispatchWorker::failed)
                    .then_some("worker failed")
            });
            item.reason.is_none()
        });
    }

    fn issue(&mut self, name: &str, recipient: Recipient, end: Instant) -> Option<Settlement> {
        let (recipe, target) = self.assignment.recipes.get(name)?;
        let duration = *self.assignment.policy.lifetimes.get(name)?;
        let (inspection, acceptor) = target.inspection.as_ref()?;
        let (portal, objects) = &target.portal;
        if !acceptor.is_live()
            || inspection.service.generation != acceptor.generation()
            || objects.namespace() != target.context.id
            || !self.context.active.load(Ordering::Acquire)
        {
            return None;
        }
        let registered = self.context.pool.reserve(
            &self.context.ingress,
            target.principal,
            target.context.id.raw(),
            end,
        )?;
        let grant = registered.id;
        let identity = sophia_9p::authentication::Identity {
            principal: target.principal,
            namespace: target.context.id.raw(),
            launch: grant.get(),
        };
        let mut names = NamespaceRecipeOwner::new(
            self.parent.directory(),
            self.registry.clone(),
            target.context.id,
            target.principal,
            grant.get(),
        )
        .ok()?
        .independent();
        let approved = BTreeMap::from([
            ("inspection".into(), inspection.clone()),
            ("portal".into(), portal.clone()),
        ]);
        let mut published = names.publish_selected(1, recipe, &approved).ok()?;
        let directory = published.namespace.lease.directory().to_str()?.to_owned();
        if !recipient.live() || Instant::now() >= end || !registered.activate(end) {
            return None;
        }
        let life = Arc::new(Life::new(
            recipient.clone(),
            self.context.active.clone(),
            self.context.ingress.clone(),
            Instant::now().checked_add(duration)?,
        ));
        let provider;
        let objects = if self.handoff.as_ref().is_some_and(|h| h.recipe == name) {
            let h = self.handoff.take()?;
            if h.approval.peer() != target.context.id
                || self
                    .assignment
                    .prompts
                    .as_ref()
                    .is_some_and(|role| role.recipe == name)
            {
                return None;
            }
            provider = Arc::new(
                h.approval
                    .bind(grant, life.clone(), h.policy, h.fence, h.revision)
                    .ok()?,
            );
            &provider
        } else if let Some(role) = self
            .assignment
            .prompts
            .as_ref()
            .filter(|role| role.recipe == name)
        {
            let edge = role.current_edge()?;
            let active = life.clone();
            provider = Arc::new(PortalObjectRecipient::policy_provider(
                target.context.id,
                grant,
                role.desk.clone(),
                move || edge.strong_count() != 0 && active.live(),
            ));
            &provider
        } else {
            objects
        };
        let mut endpoints = Vec::new();
        for listener in std::mem::take(&mut published.namespace.listeners) {
            let endpoint = &listener.endpoint.endpoint;
            let lease = published.grant(endpoint)?.clone();
            let audience = approved
                .values()
                .find(|a| a.service == endpoint.service)?
                .audience;
            let worker = self.context.worker(identity, audience, life.clone())?;
            let factory = self
                .context
                .transports
                .endpoint()
                .bind_grant(
                    worker,
                    lease.clone(),
                    endpoint,
                    NAMESPACE_CLIENT_UNAME.to_vec(),
                    endpoint.service.interface.as_bytes().to_vec(),
                )
                .ok()?;
            endpoints.push(ClientEndpoint {
                listener,
                view: published.namespace.lease.clone(),
                grant: lease,
                factory: Box::new(factory),
            });
        }
        let workers = dispatch::serve_grant(
            endpoints,
            inspection,
            acceptor,
            portal,
            objects,
            &self.wake,
            #[cfg(all(
                feature = "observer-transport",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            (life.clone(), self.context.transports.rings()),
        )
        .ok()?;
        if !life.live() || Instant::now() >= end {
            return None;
        }
        let wake = recipient.wake();
        let relay = sophia_factotum::launch::relay::Relay::for_provisioned_channel(
            grant.get(),
            self.context.ingress.clone().with_wake(move || wake.wake()),
        )
        .ok()?;
        self.issued.push(Grant {
            name: name.to_owned(),
            life: life.clone(),
            duration,
            _names: names,
            workers,
            registration: registered,
            issuer: self.launch,
            reason: None,
        });
        tracing::info!(
            issuer = self.launch,
            grant = grant.get(),
            recipe = %name,
            "independent grant issued"
        );
        Some(Settlement::Granted {
            grant,
            directory,
            lifetime: duration.as_secs(),
            relay: Box::new(Conversation {
                life,
                relay,
                handle: None,
            }),
        })
    }
    fn index(&self, id: NonZeroU64) -> Option<usize> {
        self.issued
            .iter()
            .position(|item| item.registration.id == id && item.life.live())
    }
}
impl Issuer for Office {
    fn settle(&mut self, r: &Request, recipient: Recipient, end: Instant) -> Settlement {
        if !self.context.active.load(Ordering::Acquire)
            || !self.context.ingress.is_open()
            || Instant::now() >= end
            || !recipient.live()
        {
            return Settlement::Unavailable;
        }
        match r {
            Request::Issue(name) => {
                if self.issued.len() >= self.assignment.policy.maximum
                    || !self.assignment.policy.lifetimes.contains_key(name)
                {
                    return Settlement::Denied;
                }
                self.issue(name, recipient, end)
                    .unwrap_or(Settlement::Unavailable)
            }
            Request::Renew(id) => {
                let Some(i) = self.index(*id) else {
                    return Settlement::Unknown;
                };
                let g = &self.issued[i];
                if !g.life.renew(g.duration) {
                    return Settlement::Unknown;
                }
                tracing::info!(issuer=self.launch,grant=id.get(),recipe=%g.name,"independent grant renewed");
                Settlement::Done
            }
            Request::Revoke(id) => {
                let Some(i) = self.index(*id) else {
                    return Settlement::Unknown;
                };
                self.issued[i].reason = Some("revoke");
                self.issued[i].life.revoke();
                Settlement::Done
            }
            Request::RevokeAll => {
                for g in &mut self.issued {
                    g.reason = Some("reset");
                    g.life.revoke();
                }
                Settlement::Done
            }
            Request::List => Settlement::List(
                self.issued
                    .iter()
                    .filter_map(|g| {
                        Some(ListedGrant {
                            grant: g.registration.id,
                            recipe: g.name.clone(),
                            lifetime: g.life.remaining()?.as_secs(),
                        })
                    })
                    .collect(),
            ),
        }
    }
    fn refresh(&mut self) -> bool {
        self.expire();
        self.context.active.load(Ordering::Acquire) && self.context.ingress.is_open()
    }
}
