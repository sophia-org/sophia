//! A native launch inside one reserved cgroup leaf.
use super::{ClientLaunchRequest, NamespaceLaunchService, PendingNamespaceClient};
use crate::launch_authentication::{LaunchCoordinator, WorkerAuthority};
use sophia_config::namespace_policy::NamespaceRecipeProfile;
use sophia_linux_peer::launch_limit::LaunchLimit;
use std::time::Instant;

pub(super) struct LimitedLaunch {
    pub(super) reservation: LaunchLimit,
    pub(super) authority: Option<(u32, WorkerAuthority)>,
}

impl LimitedLaunch {
    pub(super) fn check(&self, pid: u32) -> std::io::Result<()> {
        self.reservation.check_member(pid)?;
        if !self
            .authority
            .as_ref()
            .is_some_and(|(inner, a)| *inner == pid && a.live().unwrap_or(false))
        {
            return Err(std::io::Error::other(
                "limited application lost launch custody",
            ));
        }
        Ok(())
    }
}

impl NamespaceLaunchService {
    /// Session supplies an exclusive, pre-reserved leaf. No recipe or client
    /// selects a group, and failed placement never retries without limits.
    pub fn start_limited(
        &self,
        request: ClientLaunchRequest,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
        now: Instant,
        limit: LaunchLimit,
    ) -> Result<PendingNamespaceClient, String> {
        if request.recipe.policy().profile != NamespaceRecipeProfile::Native {
            return Err("launch limits require a native recipe".into());
        }
        self.begin(request, launches, wake, now, None, Some(limit))
    }
}
