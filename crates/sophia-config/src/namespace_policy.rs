//! Trusted launch policy. Application identity and metadata select policy;
//! neither executable paths nor recipe names supplied by a client grant it.
use std::collections::BTreeMap;

mod source;
pub use source::LoadedNamespaceRecipe;

pub const MAX_NAMESPACE_RECIPES: usize = 64;
pub const MAX_NAMESPACE_APPLICATIONS: usize = 1024;
pub const MAX_CAPTURE_OUTPUTS: usize = 16;

pub fn valid_recipe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NamespaceRecipeProfile {
    SharedX,
    ConfinedX {
        group: u32,
    },
    Observer,
    /// Its own window files, no X display and no inspection.
    Native,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum RecipePortalCapability {
    Clipboard,
    DragAndDrop,
    FileHandoff,
    ScreenCapture,
    ScreenRecording,
    UriOpen,
    Notification,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NamespaceRecipeConfig {
    pub name: String,
    pub profile: NamespaceRecipeProfile,
    /// Relative to the trusted core configuration root. None selects the
    /// shipped naming fragment for this profile; never an application path.
    pub source: Option<String>,
    pub request: Vec<RecipePortalCapability>,
    pub publish: Vec<RecipePortalCapability>,
    pub developer_launch: bool,
    /// Trusted approval for these output connectors, separate from the ability
    /// to request capture. Session still checks lock and native incarnation.
    pub capture_outputs: Vec<String>,
    /// Host services that its programs may read. See `docs/sophia-service-files.md`.
    pub services: Vec<crate::ServiceName>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct NamespacePolicyConfig {
    pub grants: GrantPolicy,
    /// The recipes with `agent-access="never"`. An agent's access by key chord
    /// has no part in what they start. One with an X group keeps the whole group.
    pub agent_never: std::collections::BTreeSet<String>,
    pub recipes: BTreeMap<String, NamespaceRecipeConfig>,
    /// Exact catalog identities: registered:<id> or desktop:<desktop-file-id>.
    pub applications: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NamespaceSelectionError {
    InvalidIdentity,
    UnapprovedRequest,
    UnknownRecipe,
    DeveloperLaunchDenied,
}
impl std::fmt::Display for NamespaceSelectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "namespace recipe selection refused: {self:?}")
    }
}
impl std::error::Error for NamespaceSelectionError {}

impl NamespacePolicyConfig {
    /// None preserves the existing default launch policy. Metadata can only
    /// confirm the exact policy already assigned to this identity.
    pub fn select_application(
        &self,
        identity: &str,
        requested: Option<&str>,
    ) -> Result<Option<&NamespaceRecipeConfig>, NamespaceSelectionError> {
        if !valid_application_identity(identity) {
            return Err(NamespaceSelectionError::InvalidIdentity);
        }
        let selected = self.applications.get(identity);
        if requested.is_some_and(|name| selected.map(String::as_str) != Some(name)) {
            return Err(NamespaceSelectionError::UnapprovedRequest);
        }
        selected
            .map(|name| {
                self.recipes
                    .get(name)
                    .ok_or(NamespaceSelectionError::UnknownRecipe)
            })
            .transpose()
    }

    /// The caller still needs the administrative launch admission. This is
    /// an explicit policy permission, independent of any executable allowlist.
    pub fn select_developer(
        &self,
        name: &str,
    ) -> Result<&NamespaceRecipeConfig, NamespaceSelectionError> {
        let recipe = self
            .recipes
            .get(name)
            .ok_or(NamespaceSelectionError::UnknownRecipe)?;
        if !recipe.developer_launch {
            return Err(NamespaceSelectionError::DeveloperLaunchDenied);
        }
        Ok(recipe)
    }
}

pub fn valid_application_identity(identity: &str) -> bool {
    if let Some(name) = identity.strip_prefix("registered:") {
        return !name.is_empty()
            && name.len() <= 64
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    }
    identity.strip_prefix("desktop:").is_some_and(|name| {
        !name.is_empty()
            && name.len() <= 1024
            && name.ends_with(".desktop")
            && !name
                .chars()
                .any(|c| c.is_control() || c == '/' || c == '\\')
    })
}

/// Issuer authority comes only from trusted policy. A recipe name or
/// executable path supplied by a client can never select an issuer.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GrantPolicy {
    pub independent: std::collections::BTreeSet<String>,
    pub maximum: usize,
    pub issuers: BTreeMap<String, IssuerPolicy>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IssuerPolicy {
    pub maximum: usize,
    pub lifetimes: BTreeMap<String, std::time::Duration>,
}

impl NamespacePolicyConfig {
    /// The X groups that are kept from agents.
    pub fn kept_groups(&self) -> impl Iterator<Item = u32> + '_ {
        self.recipes
            .values()
            .filter(|recipe| self.agent_never.contains(&recipe.name))
            .filter_map(|recipe| match recipe.profile {
                NamespaceRecipeProfile::ConfinedX { group } => Some(group),
                _ => None,
            })
    }

    /// Programs of one X group can read each other's windows and keys.
    pub(crate) fn validate_kept_groups(&self) -> Result<(), &'static str> {
        for group in self.kept_groups() {
            let profile = NamespaceRecipeProfile::ConfinedX { group };
            for recipe in self.recipes.values().filter(|r| r.profile == profile) {
                if !self.agent_never.contains(&recipe.name) {
                    return Err(
                        "a recipe without agent-access=\"never\" shares the X group of one that has it",
                    );
                }
                if recipe.developer_launch {
                    return Err("an X group that is kept from agents takes no developer-launch");
                }
                // The owner decided on 2026-12-27: no clipboard for such a window.
                if !recipe.request.is_empty() || !recipe.publish.is_empty() {
                    return Err(
                        "an X group that is kept from agents takes no clipboard or other portal",
                    );
                }
            }
        }
        Ok(())
    }

    pub fn validate_grants(&self) -> Result<(), &'static str> {
        let grants = &self.grants;
        if grants.maximum > 16 || grants.issuers.is_empty() != (grants.maximum == 0) {
            return Err("independent grant capacity requires issuers and a limit of 1-16");
        }
        for name in &grants.independent {
            let Some(recipe) = self.recipes.get(name) else {
                return Err("missing independent recipe");
            };
            // Only the built-in observer has a closed endpoint set. Its
            // screen-capture request bit confers no output transfer rights.
            if recipe.profile != NamespaceRecipeProfile::Observer
                || recipe.source.is_some()
                || recipe.developer_launch
                || !recipe.capture_outputs.is_empty()
                || !recipe.services.is_empty()
                || !recipe.publish.is_empty()
                || recipe.request != [RecipePortalCapability::ScreenCapture]
                || self.applications.values().any(|assigned| assigned == name)
            {
                return Err(
                    "independent recipes require a dedicated built-in observer without transfer approval",
                );
            }
        }
        for (app, issuer) in &grants.issuers {
            if self
                .applications
                .get(app)
                .and_then(|name| self.recipes.get(name))
                .is_none_or(|recipe| recipe.profile == NamespaceRecipeProfile::SharedX)
                || issuer.maximum == 0
                || issuer.maximum > grants.maximum
                || issuer.lifetimes.is_empty()
                || issuer.lifetimes.iter().any(|(name, lifetime)| {
                    !grants.independent.contains(name)
                        || lifetime.is_zero()
                        || lifetime.as_secs() > u64::from(u32::MAX)
                        || lifetime.subsec_nanos() != 0
                })
            {
                return Err(
                    "issuer requires an assigned application, explicit limits and independent recipes",
                );
            }
        }
        Ok(())
    }
}
