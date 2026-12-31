use super::*;
use crate::namespace_policy::*;

pub(super) fn parse(node: &KdlNode) -> Result<NamespacePolicyConfig, ConfigParseError> {
    exact_shape(node, 0, &["grant-limit"], true)?;
    let body = children(node)?;
    validate_root_names(body, &["recipe", "application", "issuer"])?;
    let mut policy = NamespacePolicyConfig::default();
    policy.grants.maximum =
        optional_integer_property_u64(node, "grant-limit", 1, 16)?.unwrap_or(0) as usize;
    for child in body.nodes() {
        match child.name().value() {
            "recipe" => {
                let recipe = recipe(child)?;
                if optional_bool_property(child, "independent", false)? {
                    policy.grants.independent.insert(recipe.name.clone());
                }
                if child.entry("agent-access").is_some() {
                    // Session knows a native window by its recipe, and an X window by
                    // its group. The mark must not promise more than that.
                    if required_string_property(child, "agent-access", 1, 32)? != "never"
                        || !matches!(
                            recipe.profile,
                            NamespaceRecipeProfile::Native
                                | NamespaceRecipeProfile::ConfinedX { .. }
                        )
                    {
                        return schema_error(
                            "agent-access can only be \"never\", on a recipe with the native or confined-x profile",
                        );
                    }
                    policy.agent_never.insert(recipe.name.clone());
                }
                if policy.recipes.len() >= MAX_NAMESPACE_RECIPES
                    || policy.recipes.insert(recipe.name.clone(), recipe).is_some()
                {
                    return schema_error("duplicate or excessive namespace recipes");
                }
            }
            "issuer" => {
                exact_shape(child, 1, &["maximum"], true)?;
                let app = string_argument(child, 0, 1, 1032)?;
                let Some(maximum) = optional_integer_property_u64(child, "maximum", 1, 16)? else {
                    return schema_error("missing issuer maximum");
                };
                let permissions = children(child)?;
                validate_root_names(permissions, &["issue"])?;
                let mut lifetimes = std::collections::BTreeMap::new();
                for rule in permissions.nodes() {
                    exact_shape(rule, 1, &["seconds"], false)?;
                    let name = string_argument(rule, 0, 1, 64)?;
                    let Some(seconds) =
                        optional_integer_property_u64(rule, "seconds", 1, u32::MAX.into())?
                    else {
                        return schema_error("missing grant lifetime");
                    };
                    if lifetimes.len() >= MAX_NAMESPACE_RECIPES
                        || lifetimes
                            .insert(name.into(), std::time::Duration::from_secs(seconds))
                            .is_some()
                    {
                        return schema_error("duplicate or excessive issuer permissions");
                    }
                }
                let issuer = IssuerPolicy {
                    maximum: maximum as usize,
                    lifetimes,
                };
                if policy.grants.issuers.len() >= MAX_NAMESPACE_APPLICATIONS
                    || policy
                        .grants
                        .issuers
                        .insert(app.to_owned(), issuer)
                        .is_some()
                {
                    return schema_error("duplicate or excessive issuer assignments");
                }
            }
            "application" => {
                exact_shape(child, 1, &["recipe"], false)?;
                let identity = string_argument(child, 0, 1, 1032)?;
                let name = required_string_property(child, "recipe", 1, 64)?;
                if !valid_application_identity(identity)
                    || policy.applications.len() >= MAX_NAMESPACE_APPLICATIONS
                    || policy
                        .applications
                        .insert(identity.into(), name.into())
                        .is_some()
                {
                    return schema_error(
                        "invalid, duplicate or excessive namespace application identities",
                    );
                }
            }
            _ => unreachable!(),
        }
    }
    if policy
        .applications
        .values()
        .any(|name| !policy.recipes.contains_key(name))
    {
        return schema_error("namespace application names an unknown recipe");
    }
    if let Err(reason) = policy.validate_kept_groups() {
        return schema_error(reason);
    }
    if let Err(reason) = policy.validate_grants() {
        return schema_error(reason);
    }
    Ok(policy)
}

fn recipe(node: &KdlNode) -> Result<NamespaceRecipeConfig, ConfigParseError> {
    exact_shape(
        node,
        1,
        &[
            "profile",
            "group",
            "source",
            "developer-launch",
            "independent",
            "agent-access",
        ],
        true,
    )?;
    let name = string_argument(node, 0, 1, 64)?.to_owned();
    if !valid_recipe_name(&name) {
        return schema_error(
            "namespace recipe name accepts 1-64 lowercase ASCII letters, digits, '-' and '_'",
        );
    }
    let group = optional_integer_property_u64(node, "group", 1, u32::MAX.into())?;
    let profile = match required_string_property(node, "profile", 1, 32)? {
        "shared-x" if group.is_none() => NamespaceRecipeProfile::SharedX,
        "observer" if group.is_none() => NamespaceRecipeProfile::Observer,
        "native" if group.is_none() => NamespaceRecipeProfile::Native,
        "confined-x" if group.is_some() => NamespaceRecipeProfile::ConfinedX {
            group: group.unwrap() as u32,
        },
        _ => {
            return schema_error(
                "namespace profile requires shared-x, observer, native, or confined-x with a nonzero group",
            );
        }
    };
    let source = node
        .entry("source")
        .map(|_| {
            let value = required_string_property(node, "source", 1, 1024)?;
            if value.chars().any(char::is_control)
                || !value.split('/').all(|part| {
                    !part.is_empty() && part != "." && part != ".." && part.len() <= 255
                })
            {
                return schema_error(
                    "namespace source must be a normalized relative configuration path",
                );
            }
            Ok(value.to_owned())
        })
        .transpose()?;
    let mut recipe = NamespaceRecipeConfig {
        name,
        profile,
        source,
        request: Vec::new(),
        publish: Vec::new(),
        developer_launch: optional_bool_property(node, "developer-launch", false)?,
        capture_outputs: Vec::new(),
        services: Vec::new(),
    };
    if recipe.developer_launch && profile == NamespaceRecipeProfile::SharedX {
        return schema_error("developer namespace launch requires a confined profile");
    }
    if let Some(body) = node.children() {
        validate_root_names(body, &["request", "publish", "capture-output", "services"])?;
        for child in body.nodes() {
            if child.name().value() == "services" {
                if !recipe.services.is_empty() {
                    return schema_error("a recipe takes one services setting");
                }
                recipe.services = crate::service_providers::parse_grants(child)
                    .or_else(|error| schema_error(error.to_string()))?;
                if recipe
                    .services
                    .iter()
                    .any(|name| name.supplied_by_session())
                {
                    return schema_error("only a shell component may use what Session supplies");
                }
                continue;
            }
            exact_shape(child, 1, &[], false)?;
            if child.name().value() == "capture-output" {
                let output = string_argument(child, 0, 1, 256)?;
                if profile != NamespaceRecipeProfile::Observer
                    || !crate::output_candidate::valid_desktop_output_connector(output)
                    || recipe.capture_outputs.len() >= MAX_CAPTURE_OUTPUTS
                    || recipe.capture_outputs.iter().any(|old| old == output)
                {
                    return schema_error(
                        "capture-output requires an observer and distinct bounded connector names",
                    );
                }
                recipe.capture_outputs.push(output.to_owned());
                continue;
            }
            let capability = match string_argument(child, 0, 1, 32)? {
                "clipboard" => RecipePortalCapability::Clipboard,
                "drag-and-drop" => RecipePortalCapability::DragAndDrop,
                "file-handoff" => RecipePortalCapability::FileHandoff,
                "screen-capture" => RecipePortalCapability::ScreenCapture,
                "screen-recording" => RecipePortalCapability::ScreenRecording,
                "uri-open" => RecipePortalCapability::UriOpen,
                "notification" => RecipePortalCapability::Notification,
                _ => return schema_error("unknown recipe portal capability"),
            };
            let capabilities = if child.name().value() == "request" {
                &mut recipe.request
            } else {
                &mut recipe.publish
            };
            if capabilities.contains(&capability) {
                return schema_error("duplicate recipe portal capability");
            }
            capabilities.push(capability);
        }
    }
    if profile == NamespaceRecipeProfile::Observer {
        if !recipe.publish.is_empty()
            || recipe
                .request
                .iter()
                .any(|c| *c != RecipePortalCapability::ScreenCapture)
        {
            return schema_error("observer permits only screen-capture requests");
        }
        recipe.request = vec![RecipePortalCapability::ScreenCapture];
    }
    Ok(recipe)
}
