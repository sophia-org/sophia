use super::socket_directories::ClientGroup;
use sophia_protocol::{NamespaceCapabilities, PortalTransferKind};

/// At most this many confined groups, each with its own listener.
const MAX_CONFINED_GROUPS: usize = 8;
/// Independent bounds keep drag rules from displacing clipboard rules.
const MAX_RULES_PER_KIND: usize = 16;

/// `shared` or `confined-N` with N nonzero; whether N is configured is
/// checked once every argument has been read.
fn parse_group_selector(text: &str) -> Option<ClientGroup> {
    if text == "shared" {
        return Some(ClientGroup::Shared);
    }
    text.strip_prefix("confined-")
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|id| *id != 0)
        .map(ClientGroup::Confined)
}

/// Startup-only group selection. IDs name listeners, never credentials.
#[derive(Clone, Debug, Default)]
pub(super) struct XGroups {
    pub confined: Vec<u32>,
    pub xtest: Option<ClientGroup>,
    /// Registered application ID to confined group. The key is the Session
    /// application registry ID -- never an executable, and never a scanned
    /// desktop-entry ID, which does not exist until a catalog scan and so
    /// cannot be refused at startup. Scanned desktop entries stay unmapped,
    /// including one that runs the same executable as a mapped application.
    pub applications: std::collections::BTreeMap<String, u32>,
    /// The source may publish and the target may request. The portal owner
    /// still checks the exact kind and direction for each transfer.
    pub portal_rules: Vec<(PortalTransferKind, ClientGroup, ClientGroup)>,
    /// Advertise the larger profile on the X adapters, independently of the pair rules.
    pub clipboard_v2: bool,
    pub prompt: Option<Prompt>,
    pub notifications: Option<NotificationRule>,
}

#[derive(Clone, Debug)]
pub(super) struct NotificationRule {
    pub sender: String,
    pub presenter: String,
    pub issuer: String,
}

#[derive(Clone, Debug)]
pub(super) struct Prompt {
    pub source: ClientGroup,
    pub target: ClientGroup,
    pub issuer: String,
    pub recipe: String,
}

pub(super) fn namespace_profile(name: &str) -> Result<super::NamespaceProfile, Box<dyn std::error::Error>> {
    match name {
        "classic" | "classic-shared" => Ok(super::NamespaceProfile::ClassicShared),
        "confined" => Ok(super::NamespaceProfile::Confined),
        profile => Err(format!("unsupported namespace profile {profile:?}; expected classic or confined").into()),
    }
}

impl XGroups {
    /// Recipe group names select actual startup listeners. No application or
    /// catalog worker can create a listener or widen a group while launching.
    pub fn parse_with_recipes(args: &[String], policy: &sophia_config::namespace_policy::NamespacePolicyConfig) -> Result<Self, Box<dyn std::error::Error>> {
        let mut effective = args.to_vec();
        let mut groups: std::collections::BTreeSet<u32> = args.iter().filter_map(|arg| arg.strip_prefix("--confined-group=")?.parse().ok()).collect();
        for recipe in policy.recipes.values() {
            if let sophia_config::namespace_policy::NamespaceRecipeProfile::ConfinedX { group } = recipe.profile
                && groups.insert(group) {
                effective.push(format!("--confined-group={group}"));
            }
        }
        let selected = Self::parse(&effective)?;
        for id in policy.kept_groups() {
            let group = ClientGroup::Confined(id);
            if selected.applications.values().any(|other| *other == id)
                || selected.xtest == Some(group)
                || selected.portal_rules.iter().any(|(_, source, target)| [source, target].contains(&&group))
            {
                return Err("an X group that is kept from agents takes no --confined-application, --admit-xtest or portal rule".into());
            }
        }
        if let Some(rule) = &selected.notifications {
            policy.validate_grants()?;
            if selected.prompt.is_some() || !policy.grants.issuers.get(&rule.issuer).is_some_and(|issuer| {
                issuer.maximum >= 2 && issuer.lifetimes.contains_key(&rule.sender)
                    && issuer.lifetimes.contains_key(&rule.presenter)
            }) {
                return Err("--notification-rule needs a dedicated edge and two independent recipes approved for the same issuer".into());
            }
        }
        if let Some(prompt) = &selected.prompt {
            policy.validate_grants()?;
            if !policy.grants.issuers.get(&prompt.issuer)
                .is_some_and(|issuer| issuer.lifetimes.contains_key(&prompt.recipe))
            {
                return Err("--clipboard-prompt requires an approved issuer and its independent observer recipe".into());
            }
        }
        for app in selected.applications.keys() {
            if policy.select_application(&format!("registered:{app}"), None)?.is_some() {
                return Err("an application cannot select both a namespace recipe and --confined-application".into());
            }
        }
        Ok(selected)
    }

    pub fn recipe_capabilities(&self, group: ClientGroup, base: NamespaceCapabilities,
        policy: &sophia_config::namespace_policy::NamespacePolicyConfig) -> NamespaceCapabilities {
        use sophia_config::namespace_policy::NamespaceRecipeProfile;
        let profile = match group { ClientGroup::Shared => NamespaceRecipeProfile::SharedX,
            ClientGroup::Confined(group) => NamespaceRecipeProfile::ConfinedX {group} };
        policy.recipes.values().filter(|recipe| recipe.profile == profile)
            .fold(self.capabilities(group, base), |mut capabilities, recipe| {
                for cap in &recipe.request { capabilities = capabilities.with_request(crate::namespace_launch::recipe_capability(*cap)); }
                for cap in &recipe.publish { capabilities = capabilities.with_publish(crate::namespace_launch::recipe_capability(*cap)); }
                capabilities
            })
    }

    pub fn parse(args: &[String]) -> Result<Self, Box<dyn std::error::Error>> {
        let mut groups = Self::default();
        for arg in args {
            if let Some(value) = arg.strip_prefix("--confined-group=") {
                let id = value
                    .parse::<u32>()
                    .ok()
                    .filter(|id| *id != 0)
                    .ok_or("--confined-group requires a nonzero u32 group index")?;
                if groups.confined.len() >= MAX_CONFINED_GROUPS || groups.confined.contains(&id) {
                    return Err("--confined-group accepts at most 8 distinct groups".into());
                }
                groups.confined.push(id);
            } else if arg == "--confined-group" {
                return Err("use --confined-group=INDEX".into());
            } else if let Some(value) = arg.strip_prefix("--confined-application=") {
                let (app, group) = value
                    .rsplit_once(':')
                    .filter(|(app, _)| !app.is_empty())
                    .ok_or("--confined-application requires APP_ID:GROUP_ID")?;
                let group = group
                    .parse::<u32>()
                    .ok()
                    .filter(|id| *id != 0)
                    .ok_or("--confined-application requires a nonzero u32 group index")?;
                if groups.applications.insert(app.to_owned(), group).is_some() {
                    return Err("--confined-application names an application twice".into());
                }
            } else if arg == "--confined-application" {
                return Err("use --confined-application=APP_ID:GROUP_ID".into());
            } else if arg == "--admit-xtest" || arg.starts_with("--admit-xtest=") {
                if groups.xtest.is_some() {
                    return Err("XTEST may be admitted to exactly one group".into());
                }
                let name = arg.strip_prefix("--admit-xtest=").unwrap_or("shared");
                groups.xtest = Some(
                    parse_group_selector(name)
                        .ok_or("--admit-xtest requires shared or confined-INDEX")?,
                );
            } else if arg == "--clipboard-v2" {
                if groups.clipboard_v2 {
                    return Err("duplicate --clipboard-v2".into());
                }
                groups.clipboard_v2 = true;
            } else if arg.starts_with("--clipboard-v2=") {
                return Err("--clipboard-v2 takes no value".into());
            } else if let Some((flag @ ("--clipboard-rule" | "--xdnd-rule" | "--clipboard-prompt"), value)) = arg.split_once('=') {
                let kind = match flag {
                    "--xdnd-rule" => PortalTransferKind::DragAndDrop,
                    _ => PortalTransferKind::Clipboard,
                };
                let (value, provider) = if flag == "--clipboard-prompt" {
                    let (pair, role) = value.split_once('@').ok_or("use --clipboard-prompt=SOURCE:TARGET@ISSUER:RECIPE")?;
                    let (issuer, recipe) = role.rsplit_once(':')
                        .filter(|(i, r)| !i.is_empty() && !r.is_empty())
                        .ok_or("--clipboard-prompt needs an issuer and recipe")?;
                    if groups.prompt.is_some() {
                        return Err("only one --clipboard-prompt is supported".into());
                    }
                    (pair, Some((issuer, recipe)))
                } else {
                    (value, None)
                };
                let (source, target) = value
                    .split_once(':')
                    .and_then(|(source, target)| {
                        Some((parse_group_selector(source)?, parse_group_selector(target)?))
                    })
                    .ok_or_else(|| format!("{flag} requires SOURCE:TARGET, each shared or confined-INDEX"))?;
                if source == target {
                    return Err(format!("{flag} needs two distinct groups").into());
                }
                let rule = (kind, source, target);
                if groups.portal_rules.contains(&rule) {
                    return Err(format!("{flag} names a pair twice").into());
                }
                if groups.portal_rules.iter().filter(|r| r.0 == kind).count() >= MAX_RULES_PER_KIND {
                    return Err(format!("{flag} accepts at most {MAX_RULES_PER_KIND} pairs").into());
                }
                groups.portal_rules.push(rule);
                if let Some((issuer, recipe)) = provider {
                    groups.prompt = Some(Prompt { source, target, issuer: issuer.into(), recipe: recipe.into() });
                }
            } else if arg == "--notification-rule" || arg.starts_with("--notification-rule=") {
                let usage = "use --notification-rule=SENDER:PRESENTER@ISSUER";
                let (pair, issuer) = arg.strip_prefix("--notification-rule=")
                    .and_then(|v| v.split_once('@'))
                    .filter(|(_, s)| !s.is_empty())
                    .ok_or(usage)?;
                let (sender, presenter) = pair.split_once(':')
                    .filter(|(a, b)| !a.is_empty() && !b.is_empty() && a != b)
                    .ok_or(usage)?;
                if groups.notifications.is_some() {
                    return Err("only one --notification-rule is supported".into());
                }
                groups.notifications = Some(NotificationRule {
                    sender: sender.into(),
                    presenter: presenter.into(),
                    issuer: issuer.into(),
                });
            } else if arg == "--clipboard-prompt" {
                return Err("use --clipboard-prompt=SOURCE:TARGET@ISSUER:RECIPE".into());
            } else if arg == "--clipboard-rule" || arg == "--xdnd-rule" {
                return Err(format!("use {arg}=SOURCE:TARGET").into());
            }
        }
        if let Some(ClientGroup::Confined(id)) = groups.xtest
            && !groups.confined.contains(&id)
        {
            return Err("--admit-xtest names an unconfigured confined group".into());
        }
        if groups
            .applications
            .values()
            .any(|id| !groups.confined.contains(id))
        {
            return Err("--confined-application names an unconfigured confined group".into());
        }
        if groups.portal_rules.iter().any(|(_, source, target)| {
            [source, target].into_iter().any(|group| match group {
                ClientGroup::Confined(id) => !groups.confined.contains(id),
                ClientGroup::Shared => false,
            })
        }) {
            return Err("X portal rule names an unconfigured confined group".into());
        }
        Ok(groups)
    }

    /// Derive participation from the very same rules used for pair decisions.
    pub fn capabilities(
        &self,
        group: ClientGroup,
        base: NamespaceCapabilities,
    ) -> NamespaceCapabilities {
        self.portal_rules
            .iter()
            .fold(base, |capabilities, (kind, source, target)| {
                let capabilities = if *source == group {
                    capabilities.with_publish(kind.capability())
                } else {
                    capabilities
                };
                if *target == group {
                    capabilities.with_request(kind.capability())
                } else {
                    capabilities
                }
            })
    }

    /// Refuse XTEST beside an input proof, and, before anything starts, an
    /// application mapping no launch path could honour as confined. Each
    /// refusal is fail-closed: the alternative would be an application the
    /// operator confined starting on the host.
    pub fn validate(
        &self,
        normal_session: bool,
        applications: &super::SessionApplicationConfig,
        catalog: Option<&sophia_config::ApplicationCatalogConfig>,
        input_proof: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if self.xtest.is_some() && input_proof {
            return Err(
                "--admit-xtest cannot be combined with an input proof: a synthetic source could satisfy it"
                    .into(),
            );
        }
        if self.applications.is_empty() {
            return Ok(());
        }
        if !normal_session {
            return Err("--confined-application requires --session-mode=normal".into());
        }
        let catalog =
            catalog.ok_or("--confined-application requires a selected application catalog")?;
        for app in self.applications.keys() {
            if !applications.applications.contains_key(app) {
                return Err(format!(
                    "--confined-application names unregistered application {app:?}"
                )
                .into());
            }
            if !catalog.applications.contains(app) {
                return Err(format!(
                    "--confined-application {app:?} is not in the selected catalog"
                )
                .into());
            }
            // Launched by inline startup code that this slice does not confine.
            if applications.startup.first() == Some(app) {
                return Err(format!(
                    "--confined-application {app:?} is the primary startup application"
                )
                .into());
            }
            // Terminal=true desktop entries run through it under their own
            // desktop IDs, which would put the confined terminal on the host.
            if catalog.terminal.as_ref() == Some(app) {
                return Err(
                    format!("--confined-application {app:?} is the catalog terminal").into(),
                );
            }
        }
        Ok(())
    }
}
