use sophia_containment::{
    ProtectionDomainRole::*, ProtectionDomainSpecError as Error, paths_overlap,
    validate_binding_path, validate_role_composition,
};

#[test]
fn sharing_a_namespace_cannot_combine_exclusive_roles() {
    assert_eq!(validate_role_composition(&[].into()), Err(Error::NoRoles));
    for role in [ServiceProvider, NamespaceClient, ConfinedXApplication] {
        assert_eq!(validate_role_composition(&[role].into()), Ok(()));
        assert_eq!(
            validate_role_composition(&[role, SpatialPolicy].into()),
            Err(Error::ExclusiveRole {
                exclusive: role,
                conflicting: SpatialPolicy
            })
        );
    }
    assert!(matches!(
        validate_role_composition(&[SpatialPolicy, MetadataShell].into()),
        Err(Error::ForbiddenRoleComposition { .. })
    ));
}

#[test]
fn bindings_compare_components_in_both_directions() {
    for path in ["relative", "/", "/state/../other"] {
        assert!(validate_binding_path(path.as_ref()).is_err());
    }
    let parent = "/state".as_ref();
    let file = "/state/checkpoint".as_ref();
    assert!(paths_overlap(parent, file) && paths_overlap(file, parent));
    assert!(!paths_overlap(parent, "/state2".as_ref()));
}
