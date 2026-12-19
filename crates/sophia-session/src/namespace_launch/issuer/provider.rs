//! A portal provider belongs to one declared edge role and one issuer.
//! The issuer can observe a presented edge but cannot prolong its lifetime.
use super::*;
use sophia_portal::{
    coordinator::{PortalPolicy, PortalPrompts},
    execution_fence::PortalExecutionFence,
    notices::{Desk, Role},
};
use sophia_protocol::{
    NamespaceCapabilities, NamespaceContext, NamespaceProfile, PortalRequest, PortalTransferKind,
};
use std::sync::Weak;

enum Service {
    Prompts {
        recipe: String,
        desk: Arc<PortalPrompts>,
    },
    Notifications {
        sender: String,
        presenter: String,
        desk: Arc<Desk>,
    },
}

pub(crate) struct PortalProvider {
    service: Service,
    edge: Mutex<Weak<()>>,
}

// The explicit notification rule grants these two rights only on this
// registration. It leaves the ambient recipes and the inspection role alone.
struct Direction {
    source: NamespaceContext,
    target: NamespaceContext,
}
impl PortalPolicy for Direction {
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        [self.source, self.target].into_iter().find(|n| n.id == id)
    }
    fn allow(&self, req: &PortalRequest) -> bool {
        let t = &req.transfer;
        t.kind == PortalTransferKind::Notification
            && t.source_namespace == self.source.id
            && t.target_namespace == self.target.id
    }
}

impl PortalProvider {
    pub fn policy(recipe: String) -> Self {
        Self {
            service: Service::Prompts {
                recipe,
                desk: Arc::new(
                    PortalPrompts::new(Duration::from_secs(30)).expect("trial prompt budget"),
                ),
            },
            edge: Mutex::default(),
        }
    }

    pub fn notifications(
        sender: (&str, NamespaceId),
        presenter: (&str, NamespaceId),
        fence: PortalExecutionFence,
        epoch: NonZeroU64,
    ) -> std::io::Result<Self> {
        use std::io::ErrorKind::InvalidInput;
        if sender.0 == presenter.0
            || sender.1 == presenter.1
            || sender.0.is_empty()
            || presenter.0.is_empty()
        {
            return Err(InvalidInput.into());
        }
        let cap = PortalTransferKind::Notification.capability();
        let direction = Direction {
            source: NamespaceContext::new(
                sender.1,
                NamespaceProfile::Confined,
                NamespaceCapabilities::NONE.with_publish(cap),
            )
            .ok_or(InvalidInput)?,
            target: NamespaceContext::new(
                presenter.1,
                NamespaceProfile::Confined,
                NamespaceCapabilities::NONE.with_request(cap),
            )
            .ok_or(InvalidInput)?,
        };
        let desk = Desk::new(presenter.1, Arc::new(direction), fence, epoch)?;
        Ok(Self {
            service: Service::Notifications {
                sender: sender.0.into(),
                presenter: presenter.0.into(),
                desk,
            },
            edge: Mutex::default(),
        })
    }

    pub fn prompts(&self) -> Option<&Arc<PortalPrompts>> {
        match &self.service {
            Service::Prompts { desk, .. } => Some(desk),
            _ => None,
        }
    }

    pub fn notices(&self) -> Option<&Arc<Desk>> {
        match &self.service {
            Service::Notifications { desk, .. } => Some(desk),
            _ => None,
        }
    }

    pub(super) fn owns(&self, name: &str) -> bool {
        match &self.service {
            Service::Prompts { recipe, .. } => recipe == name,
            Service::Notifications {
                sender, presenter, ..
            } => sender == name || presenter == name,
        }
    }

    pub(super) fn bind(
        &self,
        name: &str,
        namespace: NamespaceId,
        grant: NonZeroU64,
        life: Arc<Life>,
    ) -> Option<PortalObjectRecipient> {
        let edge = self.current_edge()?;
        let live = move || edge.strong_count() != 0 && life.live();
        match &self.service {
            Service::Prompts { recipe, desk } if recipe == name => Some(
                PortalObjectRecipient::policy_provider(namespace, grant, desk.clone(), live),
            ),
            Service::Notifications {
                sender,
                presenter,
                desk,
            } => {
                let role = if sender == name {
                    Role::Sender
                } else if presenter == name {
                    Role::Presenter
                } else {
                    return None;
                };
                desk.bind(role, namespace, grant, live).ok()
            }
            _ => None,
        }
    }

    pub fn presented(&self, edge: &Arc<()>) -> bool {
        self.edge.try_lock().is_ok_and(|mut binding| {
            *binding = Arc::downgrade(edge);
            true
        })
    }

    pub fn current_edge(&self) -> Option<Weak<()>> {
        let edge = self.edge.lock().ok()?.clone();
        (edge.strong_count() != 0).then_some(edge)
    }
}
