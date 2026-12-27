//! Which frontend client owns each surface the Engine can see.
use std::collections::BTreeMap;

use super::{AuthorityClientId, AuthorityObservedTransactionBatch};
use crate::SurfaceId;

/// Maps Engine-visible surfaces back to the frontend client that created
/// or last updated them.
///
/// The Engine owns focus and hit testing; this table gives it the connection
/// identity required to turn that surface decision into an input or
/// control route. A direct authority batch has no client identity and cannot
/// establish a route. Surface removals always clear a prior route.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AuthorityClientSurfaceRoutes {
    clients: BTreeMap<SurfaceId, (AuthorityClientId, Option<crate::ClientAdmissionContext>)>,
    retired: std::collections::BTreeSet<SurfaceId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityClientSurfaceRouteError {
    ConflictingObservation { surface: SurfaceId },
}

impl core::fmt::Display for AuthorityClientSurfaceRouteError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ConflictingObservation { surface } => write!(
                formatter,
                "surface {:?} changed its frontend owner route without retirement",
                surface
            ),
        }
    }
}

impl std::error::Error for AuthorityClientSurfaceRouteError {}

impl AuthorityClientSurfaceRoutes {
    pub fn observe(
        &mut self,
        batch: &AuthorityObservedTransactionBatch,
    ) -> Result<(), AuthorityClientSurfaceRouteError> {
        let removed = batch
            .removed_surfaces
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        let mut updates = BTreeMap::new();
        for route in &batch.surface_routes {
            if removed.contains(&route.surface) || self.retired.contains(&route.surface) {
                continue;
            }
            let observed = (route.client, route.admission);
            if updates
                .insert(route.surface, observed)
                .is_some_and(|previous| previous != observed)
                || self
                    .clients
                    .get(&route.surface)
                    .filter(|_| !removed.contains(&route.surface))
                    .is_some_and(|current| *current != observed)
            {
                return Err(AuthorityClientSurfaceRouteError::ConflictingObservation {
                    surface: route.surface,
                });
            }
        }
        for surface in &batch.removed_surfaces {
            self.clients.remove(surface);
            self.retired.insert(*surface);
        }
        for (surface, route) in updates {
            self.clients.insert(surface, route);
        }
        Ok(())
    }

    pub fn client_for_surface(&self, surface: SurfaceId) -> Option<AuthorityClientId> {
        self.clients.get(&surface).map(|(client, _)| *client)
    }

    pub fn surfaces_for_client(&self, client: AuthorityClientId) -> Vec<SurfaceId> {
        self.clients
            .iter()
            .filter_map(|(surface, (owner, _))| (*owner == client).then_some(*surface))
            .collect()
    }

    pub fn admission_for_surface(
        &self,
        surface: SurfaceId,
    ) -> Option<crate::ClientAdmissionContext> {
        self.clients
            .get(&surface)
            .and_then(|(_, admission)| *admission)
    }

    /// Every surface with a route, and the admission of its client.
    pub fn admissions(
        &self,
    ) -> impl Iterator<Item = (SurfaceId, Option<crate::ClientAdmissionContext>)> + '_ {
        let routes = self.clients.iter();
        routes.map(|(surface, (_, admission))| (*surface, *admission))
    }

    pub fn surfaces_for_admission(
        &self,
        admission: crate::ClientAdmissionContext,
    ) -> Vec<SurfaceId> {
        self.clients
            .iter()
            .filter_map(|(surface, (_, candidate))| {
                (*candidate == Some(admission)).then_some(*surface)
            })
            .collect()
    }

    pub fn len(&self) -> usize {
        self.clients.len()
    }

    pub fn is_empty(&self) -> bool {
        self.clients.is_empty()
    }
}
