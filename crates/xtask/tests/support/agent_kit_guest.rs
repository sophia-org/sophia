#![cfg(test)]
use super::*;

// The input console is not evidence. Only the host checker's final result counts.
const BAR: &str = concat!(
    r#"SOPHIA_AGENT_RESULT {"op":"bar","desktop":"disposable","stopped":true,"#,
    r#""groups_empty":true,"layout":"horizontal","outputs":[{"id":1,"width":640,"#,
    r#""height":360},{"id":2,"width":800,"height":600}],"revision":20,"#,
    r#""output_bindings":"unavailable","loss":{"output":2,"bar_on_1":"kept","#,
    r#""bar_on_2":"disconnected"},"placements":[{"output":2,"width":800,"reserved":24,"#,
    r#""requested":"HDMI-A-2","connector":"HDMI-A-2","#,
    r#""other":{"output":1,"reserved":0,"work_area":{"x":0,"y":0,"width":640,"height":360}},"#,
    r#""primary":1,"supplied_flips":1,"work_area":{"x":640,"y":24,"width":800,"#,
    r#""height":576}},{"output":1,"width":640,"reserved":24,"other":{"output":2,"#,
    r#""reserved":0,"work_area":{"x":640,"y":0,"width":800,"height":600}},"primary":1,"#,
    r#""requested":"unplugged","connector":"DP-2","#,
    r#""supplied_flips":1,"work_area":{"x":0,"y":24,"width":640,"height":336}}]}"#,
);

const NATIVE: &str = concat!(
    r#"SOPHIA_AGENT_RESULT {"op":"native-windows","desktop":"disposable","stopped":true,"#,
    r#""groups_empty":true,"max_slot_bytes":4194304,"clients":[{"name":"colour-c","#,
    r#""end_observed":true,"#,
    r#""initial":"budget","resize":"preserved","shrunk":true,"#,
    r#""frames":[[540,352],[540,352],[480,300]],"refused_size":[1266,1396],"#,
    r#""outstanding_bytes":{"initial":0,"resize":765952}},{"name":"colour-rs","#,
    r#""end_observed":false,"#,
    r#""initial":"budget","resize":"preserved","shrunk":true,"#,
    r#""frames":[[540,352],[540,352],[480,300]],"refused_size":[1266,1396],"#,
    r#""outstanding_bytes":{"initial":0,"resize":765952}}]}"#,
);

fn bar(layout: &str) -> Check<'_> {
    Check::Bar {
        outputs: [output(1, "640x360").unwrap(), output(2, "800x600").unwrap()],
        layout,
    }
}

#[test]
fn dimensions_are_bounded_and_canonical_before_the_guest_build() {
    for input in ["320x240", "3840x2160", "800x600"] {
        assert!(output(1, input).is_ok());
    }
    for input in [
        "319x240",
        "320x239",
        "3841x2160",
        "3840x2161",
        "00x0",
        "640X480",
        "0640x480",
        "640x480x1",
        "+640x480",
        "640x480\n",
    ] {
        assert!(output(2, input).is_err(), "{input:?}");
    }
}

#[test]
fn operating_modes_do_not_mix_with_baselines_or_arbitrary_programs() {
    let exe = std::env::current_exe().unwrap();
    let path = exe.to_str().unwrap();
    let check = |args: &[&str]| {
        Check::parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>()).is_ok()
    };
    assert!(check(&["--bar", path, "640x360", "800x600", "vertical"]));
    assert!(check(&["--native-windows", path, "/bin/sh"]));
    assert!(!check(&[
        "--bar",
        "client",
        "640x360",
        "800x600",
        "horizontal"
    ]));
    assert!(!check(&["--bar", path, "640x360", "800x600", "--compare"]));
    assert!(!check(&[
        "--bar",
        path,
        "640x360",
        "800x600",
        "horizontal",
        "--",
        "sh"
    ]));
    assert!(!check(&["--native-windows", path, path]));
    assert!(!check(&["--native-windows", path, "/"]));
    assert!(!check(&["--native-windows", path]));
}

#[test]
fn exactly_one_terminal_receipt_from_a_stopped_guest_is_required() {
    let case = bar("horizontal");
    let log = format!("boot diagnostics\n{BAR}\n");
    assert_eq!(
        case.receipt(log.as_bytes()).unwrap(),
        BAR.strip_prefix(RESULT).unwrap()
    );
    for bad in [
        "test result: ok.".into(),
        format!("{BAR}\n{BAR}"),
        format!("{BAR}\nfault"),
        BAR.replace("disposable", "live"),
        BAR.replace("kept", "disconnected"),
        BAR.replace("disconnected", "kept"),
        BAR.replace("unavailable", "bound"),
        BAR.replace("HDMI-A-2", "DP-2"),
        BAR.replace("unplugged", "HDMI-A-2"),
        BAR.replace("\"connector\":\"DP-2\",", ""),
        BAR.replace("\"reserved\":0", "\"reserved\":24"),
        BAR.replace("\"stopped\":true", "\"stopped\":false"),
        BAR.replace("\"groups_empty\":true", "\"groups_empty\":false"),
        BAR.replace("\"groups_empty\":true,", ""),
        BAR.replace("\"revision\":20", "\"revision\":19"),
        BAR.replace("\"id\":2", "\"id\":1"),
        BAR.replace("\"height\":600", "\"height\":599"),
        BAR.replace("\"output\":2", "\"output\":1"),
        BAR.replace("\"reserved\":24", "\"reserved\":0"),
        BAR.replace("\"x\":640", "\"x\":0"),
        BAR.replace("\"height\":336", "\"height\":360"),
        BAR.replace("\"supplied_flips\":1", "\"supplied_flips\":0"),
        BAR.replace("\"primary\":1", "\"primary\":2"),
        BAR.replacen("\"width\":800", "\"width\":799", 1),
        BAR.replace("\"output\":2,\"width\":800", "\"output\":2,\"width\":640"),
    ] {
        assert!(case.receipt(bad.as_bytes()).is_err(), "{bad}");
    }
    assert!(case.receipt(NATIVE.as_bytes()).is_err());
    let stacked = bar("vertical");
    assert!(stacked.receipt(BAR.as_bytes()).is_err());
    let renamed = BAR.replace("horizontal", "vertical");
    assert!(stacked.receipt(renamed.as_bytes()).is_err());
    let vertical = renamed
        .replace("\"x\":640,\"y\":24", "\"x\":0,\"y\":384")
        .replace("\"x\":640,\"y\":0", "\"x\":0,\"y\":360");
    assert!(stacked.receipt(vertical.as_bytes()).is_ok());
}

#[test]
fn both_clients_must_observe_the_limit_and_recover() {
    let case = Check::NativeWindows;
    assert!(case.receipt(NATIVE.as_bytes()).is_ok());
    for open in ["true", "false"] {
        let both = NATIVE
            .replace("\"end_observed\":true", &format!("\"end_observed\":{open}"))
            .replace(
                "\"end_observed\":false",
                &format!("\"end_observed\":{open}"),
            );
        assert!(case.receipt(both.as_bytes()).is_ok());
    }
    for (field, wrong) in [
        ("colour-rs", "colour-c"),
        ("\"end_observed\":false,", ""),
        ("4194304", "8388608"),
        ("budget", "timeout"),
        ("preserved", "closed"),
        ("\"shrunk\":true", "\"shrunk\":false"),
        ("[540,352]", "[540,353]"),
        ("[480,300]", "[540,352]"),
        ("[1266,1396]", "[640,360]"),
        ("\"initial\":0", "\"initial\":1"),
        ("765952", "0"),
        ("true", "false"),
    ] {
        assert!(
            case.receipt(NATIVE.replace(field, wrong).as_bytes())
                .is_err()
        );
    }
    assert!(case.receipt(BAR.as_bytes()).is_err());
}

#[test]
fn unsuccessful_or_unbounded_child_output_is_never_a_pass() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let mut child = Command::new("sh");
    child.args(["-c", r#"echo "$1"; exit 1"#, "test", NATIVE]);
    let failed = capture(&mut child).unwrap_err();
    assert!(failed.contains("failed") && failed.contains("colour-c"));
    let mut child = Command::new("head");
    child.args(["-c", &(MAX_TRANSCRIPT + 1).to_string(), "/dev/zero"]);
    assert!(capture(&mut child).unwrap_err().contains("exceeded"));
}

#[test]
fn guest_exit_requires_the_last_writer_to_close_stdout() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let (read, writer) = rustix::pipe::pipe().unwrap();
    let mut child = Command::new("true").spawn().unwrap();
    child.wait().unwrap();
    child.stdout = Some(read.into());
    let error = read_transcript(&mut child, &mut Vec::new()).unwrap_err();
    assert!(error.to_string().contains("left stdout open"));
    drop(writer);
}
