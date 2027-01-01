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
            &Probe::Custom(&args),
            |line| log.push(line.to_owned()),
        );
        assert_eq!(log.len(), 4);
        assert_eq!(log[0], "agent-kit installed /installed");
        assert_eq!(log[2], "agent-kit checkout /checkout");
        assert_eq!(result.is_ok(), failed == "neither", "{failed}");
    }
}

const REPLY: &str = r#"{
  "op":"inspect","key":"private-key","desktop":"disposable","stopped":true,
  "snapshot":{"schema":1,"generation":"2","sequence":"10","event_offset":"975","loss_generation":"0",
    "snapshot":{"session_generation":"1","wm_epoch":"1","scene_generation":"3",
      "selected_capabilities":"0","wire":"files","state":"ready",
      "outputs":[{"id":"1","generation":"1","geometry":{"x":0,"y":0,"width":640,"height":480},
        "work_area":{"x":0,"y":0,"width":640,"height":480},"focus":null}],
      "surfaces":[{"id":{"index":1,"generation":1},"state_generation":"1","output":"1",
        "geometry":{"x":0,"y":0,"width":640,"height":480}}]
    }
  }
}"#;

#[test]
fn only_one_complete_stopped_disposable_inspection_is_accepted() {
    let summary = inspection_summary(REPLY.as_bytes()).unwrap();
    assert!(summary.contains("outputs=1 surfaces=1 stopped=true"));
    assert!(!summary.contains("private-key"));
    for bad in [
        REPLY.replace("inspect", "commands"),
        REPLY.replace("disposable", "live"),
        REPLY.replace("true", "false"),
        REPLY.replace("ready", "starting"),
        REPLY.replace("files", "current_ipc"),
        REPLY.replace("\"schema\":1", "\"schema\":2"),
        REPLY.replace("\"output\":\"1\"", "\"output\":\"2\""),
        format!("{REPLY}\n{REPLY}"),
        REPLY.trim_end_matches('}').to_owned(),
    ] {
        assert!(inspection_summary(bad.as_bytes()).is_err());
    }
    for field in ["outputs", "surfaces"] {
        let mut bad: serde_json::Value = serde_json::from_str(REPLY).unwrap();
        bad["snapshot"]["snapshot"][field] = serde_json::json!([]);
        assert!(inspection_summary(&serde_json::to_vec(&bad).unwrap()).is_err());
    }
}

#[test]
fn default_uses_only_inspect_and_requires_the_launcher_to_exit_cleanly() {
    use std::os::unix::fs::PermissionsExt;
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let kit = std::env::temp_dir().join(format!("agent-kit-test-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&kit).unwrap();
    let script = kit.join("disposable_agent.py");
    fs::write(
        &script,
        [
            r#"#!/bin/sh
set -eu
test "$#" = 6
test "$*" = "--wm /trusted/wm --layout test --allow inspect"
IFS= read -r request
test "$request" = '{"op":"inspect"}'
if read -r more; then exit 1; fi
cat <<'EOF'
"#,
            REPLY,
            "\nEOF\ntest \"$SOPHIA_OPERATOR_BUILD\" = checkout\n",
        ]
        .concat(),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let probe = Probe::Inspect {
        wm: "/trusted/wm".into(),
        layout: "test".into(),
    };
    let mut log = Vec::new();
    let both = compare(Some(&kit), &kit, &probe, |line| log.push(line.to_owned()));
    let checkout = compare(None, &kit, &probe, |_| {});
    remove(&kit).unwrap();
    assert!(both.is_err());
    assert!(log[1].contains("installed inspection failed"));
    assert!(log[3].contains("checkout grant=inspect"));
    checkout.unwrap();
}

#[test]
fn incomplete_custom_probe_cannot_turn_into_a_default_run() {
    assert!(probe(&["--".into()]).is_err());
    assert!(probe(&["--other".into()]).is_err());
    assert!(matches!(
        probe(&["--".into(), "test".into()]),
        Ok(Probe::Custom(_))
    ));
}
