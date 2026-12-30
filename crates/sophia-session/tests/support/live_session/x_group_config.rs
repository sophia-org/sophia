use super::*;

#[test]
fn recipes_prepare_their_groups_and_only_selected_portal_participation() {
    use socket_directories::ClientGroup;
    use sophia_config::namespace_policy::*;
    use sophia_protocol::NamespacePortalCapability;
    let recipe = NamespaceRecipeConfig {
        name: "browser".into(),
        profile: NamespaceRecipeProfile::ConfinedX { group: 7 },
        source: None,
        request: vec![RecipePortalCapability::FileHandoff],
        publish: vec![RecipePortalCapability::Clipboard],
        developer_launch: false,
        capture_outputs: vec![],
        services: vec![],
    };
    let mut policy = NamespacePolicyConfig {
        grants: Default::default(),
        agent_never: Default::default(),
        recipes: BTreeMap::from([("browser".into(), recipe)]),
        applications: BTreeMap::from([("registered:browser".into(), "browser".into())]),
    };
    let groups = x_groups::XGroups::parse_with_recipes(
        &["--clipboard-rule=confined-7:shared".into()],
        &policy,
    )
    .unwrap();
    assert_eq!(
        groups.confined,
        [7],
        "recipe must prepare its actual confined listener"
    );
    let caps = groups.recipe_capabilities(
        ClientGroup::Confined(7),
        NamespaceCapabilities::NONE,
        &policy,
    );
    assert!(caps.allows_request(NamespacePortalCapability::FileHandoff));
    assert!(caps.allows_publish(NamespacePortalCapability::Clipboard));
    assert!(!caps.allows_request(NamespacePortalCapability::Clipboard));
    assert_eq!(
        groups.recipe_capabilities(
            ClientGroup::Confined(8),
            NamespaceCapabilities::NONE,
            &policy
        ),
        NamespaceCapabilities::NONE
    );
    assert!(
        x_groups::XGroups::parse_with_recipes(
            &["--confined-application=browser:7".into()],
            &policy
        )
        .is_err()
    );
    for group in 1..=9 {
        let mut recipe = policy.recipes["browser"].clone();
        recipe.name = format!("group-{group}");
        recipe.profile = NamespaceRecipeProfile::ConfinedX { group };
        policy.recipes.insert(recipe.name.clone(), recipe);
    }
    assert!(
        x_groups::XGroups::parse_with_recipes(&[], &policy).is_err(),
        "recipe groups must share the listener capacity bound"
    );
}

/// The other ways into an X group would let a program at the windows and keys
/// of a prompt.
#[test]
fn a_group_kept_from_agents_has_no_other_way_in() {
    let text = |mark: &str| {
        let recipe = format!("recipe \"prompt\" profile=\"confined-x\" group=7 {mark}");
        format!("schema 2\nsession {{ namespace-policy {{ {recipe}; }}; }}\n")
    };
    let policy = |mark: &str| {
        let generation = sophia_config::ConfigGeneration::from_raw(1);
        let core = sophia_config::parse_core_config(text(mark).as_bytes(), generation).unwrap();
        core.session.namespace_policy
    };
    let (kept, open) = (policy("agent-access=\"never\""), policy(""));
    let parse = |args: &[&str], policy: &sophia_config::namespace_policy::NamespacePolicyConfig| {
        let args: Vec<_> = args.iter().map(|arg| arg.to_string()).collect();
        x_groups::XGroups::parse_with_recipes(&args, policy)
    };
    assert_eq!(parse(&[], &kept).unwrap().confined, [7]);
    for way in [
        "--confined-application=other:7",
        "--admit-xtest=confined-7",
        "--clipboard-rule=shared:confined-7",
        "--clipboard-rule=confined-7:shared",
        "--xdnd-rule=shared:confined-7",
    ] {
        assert!(parse(&[way], &kept).is_err(), "{way}");
        assert!(parse(&[way], &open).is_ok(), "{way}");
        let elsewhere = way.replace("confined-7", "confined-8").replace(":7", ":8");
        assert!(
            parse(&["--confined-group=8", &elsewhere], &kept).is_ok(),
            "{elsewhere}"
        );
    }
}

#[test]
fn clipboard_prompt_uses_one_direction_and_an_approved_independent_recipe() {
    use socket_directories::ClientGroup::{Confined, Shared};
    use sophia_config::namespace_policy::*;
    let observer = NamespaceRecipeConfig {
        name: "inspect".into(),
        profile: NamespaceRecipeProfile::Observer,
        source: None,
        request: vec![RecipePortalCapability::ScreenCapture],
        publish: vec![],
        developer_launch: false,
        capture_outputs: vec![],
        services: vec![],
    };
    let group = NamespaceRecipeConfig {
        name: "group".into(),
        profile: NamespaceRecipeProfile::ConfinedX { group: 7 },
        request: vec![],
        ..observer.clone()
    };
    let issuer = "registered:policy".to_owned();
    let mut policy = NamespacePolicyConfig {
        agent_never: Default::default(),
        applications: BTreeMap::from([(issuer.clone(), group.name.clone())]),
        grants: GrantPolicy {
            independent: [observer.name.clone()].into(),
            maximum: 1,
            issuers: BTreeMap::from([(
                issuer.clone(),
                IssuerPolicy {
                    maximum: 1,
                    lifetimes: BTreeMap::from([(
                        observer.name.clone(),
                        std::time::Duration::from_secs(60),
                    )]),
                },
            )]),
        },
        recipes: BTreeMap::from([
            (observer.name.clone(), observer),
            (group.name.clone(), group),
        ]),
    };
    let prompt = "--clipboard-prompt=confined-7:shared@registered:policy:inspect";
    let parse = |args: &[&str], p: &NamespacePolicyConfig| {
        x_groups::XGroups::parse_with_recipes(
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            p,
        )
    };
    let selected = parse(&[prompt, "--clipboard-rule=shared:confined-7"], &policy).unwrap();
    let rule = selected.prompt.unwrap();
    assert_eq!((rule.source, rule.target), (Confined(7), Shared));
    assert_eq!((rule.issuer, rule.recipe), (issuer, "inspect".to_owned()));
    for args in [
        vec![prompt, prompt],
        vec![prompt, "--clipboard-rule=confined-7:shared"],
        vec!["--clipboard-prompt=confined-7:shared"],
        vec!["--clipboard-prompt=confined-7:shared@registered:other:inspect"],
        vec!["--clipboard-prompt=confined-7:shared@registered:policy:group"],
        vec!["--clipboard-prompt=confined-8:shared@registered:policy:inspect"],
    ] {
        assert!(parse(&args, &policy).is_err(), "{args:?}");
    }
    let notices = "--notification-rule=sender:inspect@registered:policy";
    assert!(parse(&[], &policy).unwrap().notifications.is_none());
    assert!(parse(&[notices], &policy).is_err());
    let mut sender = policy.recipes["inspect"].clone();
    sender.name = "sender".into();
    policy.grants.independent.insert(sender.name.clone());
    policy.recipes.insert(sender.name.clone(), sender);
    policy
        .grants
        .issuers
        .get_mut("registered:policy")
        .unwrap()
        .lifetimes
        .insert("sender".into(), std::time::Duration::from_secs(60));
    assert!(parse(&[notices], &policy).is_err(), "both grants must fit");
    policy.grants.maximum = 2;
    policy
        .grants
        .issuers
        .get_mut("registered:policy")
        .unwrap()
        .maximum = 2;
    let rule = parse(&[notices], &policy).unwrap().notifications.unwrap();
    assert_eq!(
        (
            rule.sender.as_str(),
            rule.presenter.as_str(),
            rule.issuer.as_str()
        ),
        ("sender", "inspect", "registered:policy")
    );
    for args in [
        vec![notices, notices],
        vec![notices, prompt],
        vec![prompt, notices],
        vec!["--notification-rule"],
        vec!["--notification-rule=sender:inspect"],
        vec!["--notification-rule=sender:sender@registered:policy"],
        vec!["--notification-rule=sender:inspect@registered:other"],
        vec!["--notification-rule=inspect:group@registered:policy"],
    ] {
        assert!(parse(&args, &policy).is_err(), "{args:?}");
    }
    policy.grants.independent.clear();
    assert!(parse(&[notices], &policy).is_err());
    assert!(parse(&[prompt], &policy).is_err());
}

#[test]
fn named_x_groups_and_xtest_are_explicit_and_bounded() {
    let parse = |args: &[&str]| {
        isolated_session_config(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    };
    let base = parse(&[]).unwrap();
    assert!(base.x_groups.confined.is_empty());
    assert!(!base.admit_xtest);
    let config = parse(&[
        "--confined-group=2",
        "--confined-group=7",
        "--admit-xtest=confined-7",
    ])
    .unwrap();
    assert_eq!(config.x_groups.confined, [2, 7]);
    assert_eq!(
        config.x_groups.xtest,
        Some(socket_directories::ClientGroup::Confined(7))
    );
    assert!(config.admit_xtest);
    for args in [
        vec!["--confined-group=0"],
        vec!["--confined-group=1", "--confined-group=1"],
        vec!["--confined-group=../shared"],
        vec!["--admit-xtest=confined-7"],
        vec!["--admit-xtest", "--admit-xtest=shared"],
        vec![
            "--confined-group=7",
            "--admit-xtest=confined-7",
            "--expect-physical-pointer",
        ],
    ] {
        assert!(parse(&args).is_err(), "must refuse {args:?}");
    }
    let too_many = (1..=9)
        .map(|id| format!("--confined-group={id}"))
        .collect::<Vec<_>>();
    assert!(isolated_session_config(&too_many).is_err());
}

#[test]
fn live_x_admission_refuses_unknown_listener_without_allocating_identity() {
    use sophia_protocol::AuthorityListenerId;
    use sophia_x_authority::{XServerFrontendAdmissionRequest, XServerFrontendPeerCredentials};
    let mut registry = NamespaceRegistry::new(1).unwrap();
    let shared =
        registry.create_namespace(NamespaceProfile::ClassicShared, NamespaceCapabilities::NONE);
    let confined =
        registry.create_namespace(NamespaceProfile::Confined, NamespaceCapabilities::NONE);
    let registry = Arc::new(Mutex::new(registry));
    let policy = LiveXAdmissionPolicy {
        launch_origins: Default::default(),
        registry: registry.clone(),
        session_user_id: 1000,
        namespaces: std::collections::BTreeMap::from([
            (AuthorityListenerId::PRIMARY, shared.id),
            (AuthorityListenerId(7), confined.id),
        ]),
    };
    let mut request = XServerFrontendAdmissionRequest {
        listener: AuthorityListenerId(99),
        peer_credentials: Some(XServerFrontendPeerCredentials {
            process_start_time: None,
            process_id: 1,
            user_id: 1000,
            group_id: 1000,
        }),
        setup_authentication: sophia_protocol::ClientAuthenticationMethod::PeerCredentials,
        verified_private_input: None,
    };
    assert!(matches!(
        policy.admit(request),
        Err(XServerFrontendAdmissionError::Denied)
    ));
    assert_eq!(registry.lock().unwrap().admission_count(), 0);
    request.listener = AuthorityListenerId(7);
    let admission = policy.admit(request).unwrap();
    assert_eq!(admission.namespace, confined);
    policy.revoke(admission).unwrap();
    request.peer_credentials.as_mut().unwrap().user_id = 1001;
    assert!(matches!(
        policy.admit(request),
        Err(XServerFrontendAdmissionError::Denied)
    ));
    assert_eq!(registry.lock().unwrap().admission_count(), 0);
}

fn parse_groups(values: &[&str]) -> Result<x_groups::XGroups, Box<dyn std::error::Error>> {
    x_groups::XGroups::parse(&values.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
}

#[test]
fn clipboard_v2_only_changes_the_advertised_limit() {
    let pair = ["--confined-group=7", "--clipboard-rule=confined-7:shared"];
    let original = parse_groups(&pair).unwrap();
    let larger = parse_groups(&["--clipboard-v2", pair[0], pair[1]]).unwrap();
    assert!(!original.clipboard_v2 && larger.clipboard_v2);
    assert_eq!(larger.portal_rules, original.portal_rules);
    let alone = parse_groups(&["--clipboard-v2"]).unwrap();
    assert!(alone.portal_rules.is_empty());
    assert_eq!(
        alone.capabilities(
            socket_directories::ClientGroup::Shared,
            NamespaceCapabilities::NONE
        ),
        NamespaceCapabilities::NONE
    );
    assert!(parse_groups(&["--clipboard-v2", "--clipboard-v2"]).is_err());
    assert!(parse_groups(&["--clipboard-v2=1"]).is_err());
}

#[test]
fn clipboard_rules_are_explicit_directional_and_bounded() {
    use socket_directories::ClientGroup::{Confined, Shared};
    use sophia_protocol::PortalTransferKind::Clipboard;
    assert!(parse_groups(&[]).unwrap().portal_rules.is_empty());
    let groups = parse_groups(&[
        "--confined-group=7",
        "--confined-group=3",
        "--clipboard-rule=confined-7:shared",
        "--clipboard-rule=shared:confined-7",
        "--clipboard-rule=confined-3:confined-7",
    ])
    .unwrap();
    // Argument order; the reverse of a pair is its own rule.
    assert_eq!(
        groups.portal_rules,
        [
            (Clipboard, Confined(7), Shared),
            (Clipboard, Shared, Confined(7)),
            (Clipboard, Confined(3), Confined(7))
        ]
    );
    let refused: &[&[&str]] = &[
        &["--clipboard-rule"],
        &["--clipboard-rule="],
        &["--confined-group=7", "--clipboard-rule=confined-7"],
        &["--confined-group=7", "--clipboard-rule=confined-7:"],
        &["--confined-group=7", "--clipboard-rule=:shared"],
        &["--confined-group=7", "--clipboard-rule=confined-7:shared:x"],
        &["--confined-group=7", "--clipboard-rule=confined-7:trusted"],
        &["--confined-group=7", "--clipboard-rule=confined-0:shared"],
        &["--confined-group=7", "--clipboard-rule=confined-07x:shared"],
        &["--confined-group=7", "--clipboard-rule=confined-3:shared"],
        &["--confined-group=7", "--clipboard-rule=shared:confined-3"],
        &["--clipboard-rule=shared:shared"],
        &[
            "--confined-group=7",
            "--clipboard-rule=confined-7:confined-7",
        ],
        &[
            "--confined-group=7",
            "--clipboard-rule=confined-7:shared",
            "--clipboard-rule=confined-7:shared",
        ],
    ];
    for args in refused {
        assert!(parse_groups(args).is_err(), "must refuse {args:?}");
    }
    // Configuration is judged after every argument, so order does not matter.
    assert!(parse_groups(&["--clipboard-rule=confined-7:shared", "--confined-group=7"]).is_ok());

    // Sixteen pairs fit; a seventeenth is refused.
    let mut args: Vec<String> = (1..=8).map(|id| format!("--confined-group={id}")).collect();
    let mut pairs = Vec::new();
    for id in 1..=8 {
        pairs.push(format!("--clipboard-rule=confined-{id}:shared"));
        pairs.push(format!("--clipboard-rule=shared:confined-{id}"));
    }
    args.extend(pairs);
    assert_eq!(
        x_groups::XGroups::parse(&args).unwrap().portal_rules.len(),
        16
    );
    args.push("--clipboard-rule=confined-1:confined-2".into());
    assert!(x_groups::XGroups::parse(&args).is_err());
}

#[test]
fn clipboard_rules_only_add_clipboard_capability_in_their_direction() {
    use socket_directories::ClientGroup::{Confined, Shared};
    use sophia_protocol::NamespacePortalCapability::{Clipboard, UriOpen};
    let groups = parse_groups(&[
        "--confined-group=7",
        "--confined-group=3",
        "--clipboard-rule=confined-7:shared",
    ])
    .unwrap();
    let none = NamespaceCapabilities::NONE;
    let source = groups.capabilities(Confined(7), none);
    assert!(source.allows_publish(Clipboard) && !source.allows_request(Clipboard));
    let target = groups.capabilities(Shared, none);
    assert!(target.allows_request(Clipboard) && !target.allows_publish(Clipboard));
    // A group no rule names keeps exactly its base.
    assert_eq!(groups.capabilities(Confined(3), none), none);
    // Only Clipboard bits are added, and nothing in the base is cleared.
    let base = NamespaceCapabilities::NONE
        .with_request(UriOpen)
        .with_publish(UriOpen);
    let augmented = groups.capabilities(Confined(7), base);
    assert!(augmented.allows_request(UriOpen) && augmented.allows_publish(UriOpen));
    assert_eq!(
        augmented,
        base.with_publish(Clipboard),
        "only the Clipboard publish bit is added"
    );
    assert_eq!(
        groups.capabilities(Shared, NamespaceCapabilities::ALL),
        NamespaceCapabilities::ALL
    );
    // Both directions configured give both capabilities.
    let both = parse_groups(&[
        "--confined-group=7",
        "--clipboard-rule=confined-7:shared",
        "--clipboard-rule=shared:confined-7",
    ])
    .unwrap();
    let capabilities = both.capabilities(Confined(7), none);
    assert!(capabilities.allows_publish(Clipboard) && capabilities.allows_request(Clipboard));
}

#[test]
fn xdnd_requires_its_own_directional_group_rule() {
    use socket_directories::ClientGroup::{Confined, Shared};
    use sophia_protocol::NamespacePortalCapability::{Clipboard, DragAndDrop};

    let none = NamespaceCapabilities::NONE;
    let groups = parse_groups(&[
        "--xdnd-rule=shared:confined-7",
        "--clipboard-rule=confined-7:shared",
        "--clipboard-v2",
        "--confined-group=7",
    ])
    .unwrap();
    assert_eq!(
        groups.capabilities(Shared, none),
        none.with_publish(DragAndDrop).with_request(Clipboard)
    );
    assert_eq!(
        groups.capabilities(Confined(7), none),
        none.with_request(DragAndDrop).with_publish(Clipboard)
    );
    assert_eq!(groups.capabilities(Confined(2), none), none);
    for rule in [
        "--xdnd-rule",
        "--xdnd-rule=",
        "--xdnd-rule=shared:shared",
        "--xdnd-rule=shared:confined-2",
        "--xdnd-rule=confined-7:shared:shared",
        "--xdnd-rule=shared:confined-7",
    ] {
        assert!(
            parse_groups(&["--confined-group=7", "--xdnd-rule=shared:confined-7", rule]).is_err(),
            "{rule}"
        );
    }
    let mut args = Vec::new();
    for id in 1..=8 {
        args.push(format!("--confined-group={id}"));
        args.push(format!("--xdnd-rule=confined-{id}:shared"));
        args.push(format!("--xdnd-rule=shared:confined-{id}"));
    }
    args.push("--clipboard-rule=confined-1:confined-2".into());
    assert!(x_groups::XGroups::parse(&args).is_ok());
    args.push("--xdnd-rule=confined-1:confined-2".into());
    assert!(x_groups::XGroups::parse(&args).is_err());
}

#[test]
fn xtest_selection_is_unchanged_by_the_shared_selector() {
    use socket_directories::ClientGroup::{Confined, Shared};
    assert_eq!(
        parse_groups(&["--admit-xtest"]).unwrap().xtest,
        Some(Shared)
    );
    assert_eq!(
        parse_groups(&["--admit-xtest=shared"]).unwrap().xtest,
        Some(Shared)
    );
    assert_eq!(
        parse_groups(&["--confined-group=4", "--admit-xtest=confined-4"])
            .unwrap()
            .xtest,
        Some(Confined(4))
    );
    for args in [
        ["--admit-xtest=confined-0"],
        ["--admit-xtest=trusted"],
        ["--admit-xtest=confined-4"],
    ] {
        let error = parse_groups(&args).unwrap_err().to_string();
        assert!(error.contains("--admit-xtest"), "{args:?}: {error}");
    }
}

#[test]
fn selection_policy_matches_the_exact_kind_and_direction_without_transitivity() {
    use sophia_protocol::PortalTransferKind::{Clipboard, DragAndDrop, FileHandoff};
    use sophia_x_authority::XClipboardPortalPolicy;
    let mut registry = NamespaceRegistry::new(1).unwrap();
    let a = registry
        .create_namespace(NamespaceProfile::Confined, NamespaceCapabilities::ALL)
        .id;
    let b = registry
        .create_namespace(NamespaceProfile::ClassicShared, NamespaceCapabilities::ALL)
        .id;
    let c = registry
        .create_namespace(NamespaceProfile::Confined, NamespaceCapabilities::ALL)
        .id;
    let policy = x_frontend::portal::LiveSelectionPolicy {
        prompt: None,
        #[cfg(all(
            feature = "portal-transport",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        rings: Default::default(),
        registry: Arc::new(Mutex::new(registry)),
        rules: vec![
            (Clipboard, a, b),
            (Clipboard, b, c),
            (DragAndDrop, b, a),
            (DragAndDrop, c, b),
        ],
    };
    let request = |kind, source, target| sophia_protocol::PortalRequest {
        transfer: sophia_protocol::PortalTransfer {
            transfer: sophia_protocol::PortalTransferId::from_raw(1),
            source_namespace: source,
            target_namespace: target,
            kind,
            mime_type: Some("text/plain".into()),
            byte_size: 0,
            decision: sophia_protocol::PortalDecision::Pending,
            generation: 1,
        },
        deadline_msec: 1000,
    };
    for (kind, first, last) in [(Clipboard, a, c), (DragAndDrop, c, a)] {
        assert!(policy.allow(&request(kind, first, b)));
        assert!(policy.allow(&request(kind, b, last)));
        assert!(
            !policy.allow(&request(kind, first, last)),
            "no transitive rule"
        );
        assert!(!policy.allow(&request(kind, b, first)), "wrong direction");
        assert!(!policy.allow(&request(FileHandoff, first, b)), "wrong kind");
    }
}
