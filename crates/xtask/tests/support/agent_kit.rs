#![cfg(test)]
use super::*;

#[test]
fn each_probe_gets_its_own_kit_and_a_failure_is_never_hidden() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let probe = [
        "sh".into(),
        "-ec".into(),
        r#"test "$SOPHIA_OPERATOR_KIT" = "/$SOPHIA_OPERATOR_BUILD"
           test -z "${SOPHIA_CONTROL_SOCKET-}${SOPHIA_WM_INSPECT_SOCKET-}${DISPLAY-}${WAYLAND_DISPLAY-}"
           test "$SOPHIA_OPERATOR_BUILD" != "$1""#.into(),
        "probe".into(),
    ];
    for failed in ["neither", "installed", "checkout"] {
        let mut args = probe.to_vec();
        args.push(failed.into());
        let mut log = Vec::new();
        let result = compare(
            Some(Path::new("/installed")),
            Path::new("/checkout"),
            &args,
            |line| log.push(line.to_owned()),
        );
        assert_eq!(log.len(), 4);
        assert_eq!(log[0], "agent-kit installed /installed");
        assert_eq!(log[2], "agent-kit checkout /checkout");
        assert_eq!(result.is_ok(), failed == "neither", "{failed}");
    }
}
