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

const PROBE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tools/probes/t461/linux/pull/bar_matrix_controls.py"
);

/// The checker's own result for a made-up good run. It is never evidence.
fn matrix_result(args: &[&str]) -> String {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let mut python = Command::new("python3");
    python.args(["-B", PROBE]).args(args);
    String::from_utf8(capture(&mut python).unwrap()).unwrap()
}

fn matrix<'a>(profile: &str, second: &str, layout: &'a str) -> Check<'a> {
    Check::BarMatrix {
        scenario: "fixed",
        profile: bar_matrix::Profile::parse(profile).unwrap(),
        outputs: [output(1, "640x360").unwrap(), output(2, second).unwrap()],
        layout,
    }
}

#[test]
fn altered_bar_matrix_transcripts_are_refused_by_the_guest_checker() {
    assert!(matrix_result(&[]).starts_with("Refused "));
}

#[test]
fn a_bar_matrix_result_answers_only_its_own_request() {
    let requests: Vec<_> = ["legacy", "legacy-off", "legacy-host", "base", "pointer"]
        .into_iter()
        .flat_map(|profile| {
            [("800x600", "horizontal"), ("640x360", "vertical")]
                .map(|(second, layout)| (profile, second, layout))
        })
        .collect();
    for request in &requests {
        let &(profile, second, layout) = request;
        let good = matrix_result(&[profile, "640x360", second, layout]);
        for other in &requests {
            let asked = matrix(other.0, other.1, other.2);
            assert_eq!(
                asked.receipt(good.as_bytes()).is_ok(),
                other == request,
                "{request:?} {other:?}"
            );
        }
        assert!(bar("horizontal").receipt(good.as_bytes()).is_err());
    }
}

#[test]
fn a_bar_matrix_result_needs_both_clients_and_both_bars() {
    let good = matrix_result(&["base", "640x360", "800x600", "vertical"]);
    let case = matrix("base", "800x600", "vertical");
    assert!(case.receipt(good.as_bytes()).is_ok());
    for (from, to) in [
        ("\"client\":\"rust\"", "\"client\":\"c\""),
        ("\"scenario\":\"fixed\"", "\"scenario\":\"change\""),
        ("\"cases\":[\"m02\",", "\"cases\":[\"m02\",\"m22\","),
        ("\"not_run\":[\"m01\",", "\"not_run\":["),
        ("\"held_request\":true", "\"held_request\":false"),
        ("\"launches\":1", "\"launches\":2"),
        ("\"revision\":22", "\"revision\":20"),
        ("0x430040783", "0x70040783"),
        ("\"binding\":2", "\"binding\":1"),
        ("\"source\":2", "\"source\":1"),
        ("\"output\":2,\"binding\"", "\"output\":1,\"binding\""),
        ("\"width\":800,\"height\":24", "\"width\":640,\"height\":24"),
        ("\"presented\":\"bb", "\"presented\":\"ba"),
        ("[0,384,800,576]", "[0,360,800,600]"),
        ("\"shown\":0", "\"shown\":1"),
        ("\"other_shown\":3", "\"other_shown\":1"),
        ("\"settled\":1", "\"settled\":2"),
        ("\"groups_empty\":true", "\"groups_empty\":false"),
        ("disposable", "live"),
    ] {
        let bad = good.replacen(from, to, 1);
        assert_ne!(bad, good, "{from}");
        assert!(case.receipt(bad.as_bytes()).is_err(), "{from}");
    }
}

#[test]
fn a_bar_matrix_request_is_complete_before_anything_is_built() {
    let exe = std::env::current_exe().unwrap();
    let path = exe.to_str().unwrap();
    let good = [
        "--bar-matrix",
        "fixed",
        "base",
        path,
        "/bin/sh",
        "640x360",
        "800x600",
        "vertical",
    ];
    let parses = |args: &[&str]| {
        Check::parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>()).is_ok()
    };
    assert!(parses(&good));
    let mut moved = good;
    moved[1] = "move";
    moved[6] = "801x601";
    assert!(parses(&moved));
    moved[6] = moved[5];
    assert!(!parses(&moved));
    for scenario in ["pressure", "capacity", "unplug"] {
        let mut request = good;
        request[1] = scenario;
        assert!(parses(&request));
        request[2] = "legacy";
        assert!(!parses(&request));
    }
    let mut loss = good;
    loss[1] = "loss";
    assert!(!parses(&loss));
    for profile in ["legacy", "legacy-off", "legacy-host"] {
        loss[2] = profile;
        loss[6] = "800x600";
        assert!(parses(&loss));
        loss[6] = "801x600";
        assert!(!parses(&loss));
    }
    for scenario in ["layout", "change"] {
        let mut request = good;
        request[1] = scenario;
        assert!(parses(&request));
        for (field, value) in [
            (2, "legacy"),
            (2, "legacy-off"),
            (2, "legacy-host"),
            (6, "801x600"),
            (6, "800x601"),
        ] {
            let mut invalid = request;
            invalid[field] = value;
            assert!(!parses(&invalid));
        }
        request[6] = "398x288";
        assert_eq!(parses(&request), scenario == "change");
    }
    assert!(!parses(&good[..7]));
    for (at, wrong) in [
        (1, "unknown"),
        (2, "r19"),
        (3, "client"),
        (4, path),
        (5, "0640x360"),
        (6, "800x6000"),
        (7, "diagonal"),
    ] {
        let mut args = good;
        args[at] = wrong;
        assert!(!parses(&args), "{wrong}");
    }
}

#[test]
fn only_a_current_target_can_activate_the_returned_bar() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let mut python = Command::new("python3");
    python
        .current_dir(Path::new(PROBE).parent().unwrap())
        .args([
            "-B",
            "bar_matrix_change_controls.py",
            "base",
            "640x360",
            "800x600",
            "horizontal",
        ]);
    let result = String::from_utf8(capture(&mut python).unwrap()).unwrap();
    let check = Check::BarMatrix {
        scenario: "change",
        profile: bar_matrix::Profile::Base,
        outputs: [output(1, "640x360").unwrap(), output(2, "800x600").unwrap()],
        layout: "horizontal",
    };
    check.receipt(result.as_bytes()).unwrap();
    let good: serde_json::Value =
        serde_json::from_str(result.trim().strip_prefix("SOPHIA_AGENT_RESULT ").unwrap()).unwrap();
    for field in [
        "absent", "returned", "retiring", "replaced", "rescaled", "current",
    ] {
        let mut wrong = good.clone();
        wrong["clients"][1]["targets"][field] = serde_json::json!(u32::from(field != "current"));
        let record = format!("SOPHIA_AGENT_RESULT {wrong}");
        assert!(check.receipt(record.as_bytes()).is_err(), "{field}");
    }
    let mut frozen = good.clone();
    for field in ["picture", "presented"] {
        frozen["clients"][0]["steps"][7]["bars"][1][field] =
            good["clients"][0]["steps"][4]["bars"][1][field].clone();
    }
    let record = format!("SOPHIA_AGENT_RESULT {frozen}");
    assert!(check.receipt(record.as_bytes()).is_err());
}

#[test]
fn both_bars_must_be_covered_and_return_without_input() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let mut python = Command::new("python3");
    python
        .current_dir(Path::new(PROBE).parent().unwrap())
        .args([
            "-B",
            "bar_matrix_lock_controls.py",
            "base",
            "640x360",
            "800x600",
            "horizontal",
        ]);
    let result = String::from_utf8(capture(&mut python).unwrap()).unwrap();
    let check = Check::BarMatrix {
        scenario: "lock",
        profile: bar_matrix::Profile::Base,
        outputs: [output(1, "640x360").unwrap(), output(2, "800x600").unwrap()],
        layout: "horizontal",
    };
    check.receipt(result.as_bytes()).unwrap();
    for (was, wrong) in [
        (r#""cover":[""#, r#""cover":["0"#),
        (r#""returned":0"#, r#""returned":1"#),
        (r#""actions":[0,0]"#, r#""actions":[0,1]"#),
    ] {
        let changed = result.replacen(was, wrong, 1);
        assert_ne!(result, changed);
        assert!(check.receipt(changed.as_bytes()).is_err());
    }
}

#[test]
fn an_older_bar_outlives_every_change_but_the_loss_of_its_output() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let asked = |profile| Check::BarMatrix {
        scenario: "loss",
        profile,
        outputs: [output(1, "640x360").unwrap(), output(2, "800x600").unwrap()],
        layout: "vertical",
    };
    for (name, profile, other) in [
        (
            "legacy",
            bar_matrix::Profile::Legacy,
            bar_matrix::Profile::LegacyOff,
        ),
        (
            "legacy-off",
            bar_matrix::Profile::LegacyOff,
            bar_matrix::Profile::Legacy,
        ),
        (
            "legacy-host",
            bar_matrix::Profile::LegacyHost,
            bar_matrix::Profile::Legacy,
        ),
    ] {
        let mut python = Command::new("python3");
        python
            .current_dir(Path::new(PROBE).parent().unwrap())
            .args(["-B", "bar_matrix_loss_controls.py", name])
            .args(["640x360", "800x600", "vertical"]);
        let result = String::from_utf8(capture(&mut python).unwrap()).unwrap();
        let check = asked(profile);
        check.receipt(result.as_bytes()).unwrap();
        assert!(asked(other).receipt(result.as_bytes()).is_err());
        for (was, wrong) in [
            (r#""cases":["m32","m33"]"#, r#""cases":["m32"]"#),
            (
                "facts_generation=1 outputs=1",
                "facts_generation=2 outputs=1",
            ),
            (r#""width":400"#, r#""width":800"#),
            (r#""allocation":[3,1]"#, r#""allocation":[4,1]"#),
            (r#""presented":"b"#, r#""presented":"a"#),
            (r#""click":[320,12]"#, r#""click":[0,0]"#),
            (r#""revoked":true"#, r#""revoked":false"#),
            (r#""retry":true"#, r#""retry":false"#),
            (r#""pictures":0"#, r#""pictures":1"#),
            (r#""welcome_kept":true"#, r#""welcome_kept":false"#),
            (r#""step":"again""#, r#""step":"alone""#),
        ] {
            let changed = result.replacen(was, wrong, 1);
            assert_ne!(result, changed, "{was}");
            assert!(check.receipt(changed.as_bytes()).is_err(), "{was}");
        }
    }
}

#[test]
fn a_mirror_has_one_bar_that_both_of_its_heads_show() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let mut python = Command::new("python3");
    python
        .current_dir(Path::new(PROBE).parent().unwrap())
        .args([
            "-B",
            "bar_matrix_mirror_controls.py",
            "base",
            "640x360",
            "800x600",
            "vertical",
        ]);
    let result = String::from_utf8(capture(&mut python).unwrap()).unwrap();
    let asked = |scenario| Check::BarMatrix {
        scenario,
        profile: bar_matrix::Profile::Base,
        outputs: [output(1, "640x360").unwrap(), output(2, "800x600").unwrap()],
        layout: "vertical",
    };
    let check = asked("mirror");
    check.receipt(result.as_bytes()).unwrap();
    assert!(asked("lock").receipt(result.as_bytes()).is_err());
    let good: serde_json::Value =
        serde_json::from_str(result.trim().strip_prefix("SOPHIA_AGENT_RESULT ").unwrap()).unwrap();
    let head = |step: usize, output: usize, head: usize| {
        let at = format!("/clients/0/mirror/heads/{step}/{output}/{head}");
        good.pointer(&at).unwrap().clone()
    };
    for (place, wrong) in [
        ("/cases", serde_json::json!(["m19"])),
        ("/held_request", serde_json::json!(true)),
        ("/clients/1/mirror/sources", serde_json::json!([4194304])),
        ("/clients/0/steps/1/actions", serde_json::json!([2, 0])),
        ("/clients/1/allocations/after/1/1", serde_json::json!(2)),
        ("/clients/0/mirror/heads/0/0/1/head", serde_json::json!(3)),
        // The second head stays behind, and it changes with the first.
        ("/clients/0/mirror/heads/1/0/1", head(0, 0, 1)),
        ("/clients/0/mirror/flips/0/1", head(1, 0, 1)),
        // The other output changes with the group.
        ("/clients/0/mirror/heads/1/1/0", head(2, 1, 0)),
        // The independent bar changes but the image of the head does not.
        (
            "/clients/0/mirror/heads/2/1/0/whole",
            head(1, 1, 0)["whole"].clone(),
        ),
        ("/clients/0/mirror/heads/2/1/0/whole", serde_json::json!("")),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(place).unwrap() = wrong;
        assert_ne!(bad, good, "{place}");
        let bad = format!("SOPHIA_AGENT_RESULT {bad}");
        assert!(check.receipt(bad.as_bytes()).is_err(), "{place}");
    }
}

#[test]
fn a_cancelled_bar_is_retried_once_while_the_other_bar_goes_on() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let mut python = Command::new("python3");
    python
        .current_dir(Path::new(PROBE).parent().unwrap())
        .args([
            "-B",
            "bar_matrix_pressure_controls.py",
            "pointer",
            "640x360",
            "800x600",
            "vertical",
        ]);
    let result = String::from_utf8(capture(&mut python).unwrap()).unwrap();
    let asked = |scenario, profile| Check::BarMatrix {
        scenario,
        profile,
        outputs: [output(1, "640x360").unwrap(), output(2, "800x600").unwrap()],
        layout: "vertical",
    };
    let check = asked("pressure", bar_matrix::Profile::Pointer);
    check.receipt(result.as_bytes()).unwrap();
    for other in [
        asked("lock", bar_matrix::Profile::Pointer),
        asked("pressure", bar_matrix::Profile::Base),
    ] {
        assert!(other.receipt(result.as_bytes()).is_err());
    }
    let refuses = |wrong: &str| {
        let wrong = format!("SOPHIA_AGENT_RESULT {wrong}");
        assert!(check.receipt(wrong.as_bytes()).is_err(), "{wrong}");
    };
    let good: serde_json::Value =
        serde_json::from_str(result.trim().strip_prefix("SOPHIA_AGENT_RESULT ").unwrap()).unwrap();
    for (place, wrong) in [
        ("/held_request", serde_json::json!(false)),
        ("/cases", serde_json::json!(["m19"])),
        ("/clients/1/pressure/source", serde_json::json!(1)),
        // None, one on the other source, and a second one.
        (
            "/clients/0/pressure/counts/0/cancelled",
            serde_json::json!([0, 0]),
        ),
        (
            "/clients/0/pressure/counts/0/cancelled",
            serde_json::json!([1, 0]),
        ),
        (
            "/clients/1/pressure/counts/2/cancelled",
            serde_json::json!([0, 2]),
        ),
        // No retry, and a second one.
        (
            "/clients/0/pressure/counts/0/requests",
            serde_json::json!([0, 0]),
        ),
        (
            "/clients/1/pressure/counts/2/requests",
            serde_json::json!([1, 2]),
        ),
        (
            "/clients/0/pressure/counts/2/settled",
            serde_json::json!([1, 3]),
        ),
        (
            "/clients/0/pressure/counts/1/shown",
            serde_json::json!([1, 1]),
        ),
        (
            "/clients/0/pressure/counts/1/waiting",
            serde_json::json!([false, false]),
        ),
        ("/clients/0/steps/3/actions", serde_json::json!([0, 1])),
        ("/clients/0/steps/3/bars/1/binding", serde_json::json!(3)),
        ("/clients/1/allocations/after/1/1", serde_json::json!(2)),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(place).unwrap() = wrong;
        assert_ne!(bad, good, "{place}");
        refuses(&bad.to_string());
    }
    // The picture of a bar in one step where that of another step belongs.
    for (bar, step, from) in [
        (1, 1, 3),
        (1, 2, 3),
        (1, 3, 0),
        (0, 1, 2),
        (0, 2, 0),
        (0, 3, 0),
    ] {
        let mut bad = good.clone();
        for key in ["picture", "presented"] {
            let at = |step| format!("/clients/0/steps/{step}/bars/{bar}/{key}");
            let other = good.pointer(&at(from)).unwrap().clone();
            *bad.pointer_mut(&at(step)).unwrap() = other;
        }
        assert_ne!(bad, good);
        refuses(&bad.to_string());
    }
}

#[test]
fn outputs_without_a_bar_say_why_and_take_nothing_from_the_others() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let mut python = Command::new("python3");
    python
        .current_dir(Path::new(PROBE).parent().unwrap())
        .args(["-B", "bar_matrix_capacity_controls.py", "base"])
        .args(["640x360", "800x600", "vertical"]);
    let result = String::from_utf8(capture(&mut python).unwrap()).unwrap();
    let asked = |scenario, layout| Check::BarMatrix {
        scenario,
        profile: bar_matrix::Profile::Base,
        outputs: [output(1, "640x360").unwrap(), output(2, "800x600").unwrap()],
        layout,
    };
    let check = asked("capacity", "vertical");
    check.receipt(result.as_bytes()).unwrap();
    for other in [asked("fixed", "vertical"), asked("capacity", "horizontal")] {
        assert!(other.receipt(result.as_bytes()).is_err());
    }
    let good: serde_json::Value =
        serde_json::from_str(result.trim().strip_prefix("SOPHIA_AGENT_RESULT ").unwrap()).unwrap();
    use serde_json::json;
    for (place, wrong) in [
        ("/cases", json!(["m10"])),
        ("/golden_differs/m10/sources", json!(2)),
        ("/clients/0/ready/rows/1/reason", json!(2)),
        ("/clients/0/clicked/rows/3/reason", json!(1)),
        ("/clients/1/ready/rows/3/reason", json!(4)),
        // The refused output has the source that output 3 needs.
        (
            "/clients/0/ready/rows/1",
            json!({"output": 2, "binding": 2, "source": 2}),
        ),
        (
            "/clients/0/ready/rows/1",
            json!({"output": 2, "reason": 1, "source": 2}),
        ),
        (
            "/clients/0/ready/allocations",
            json!([[1, 1, 1], [3, 2, 1], [4, 3, 1]]),
        ),
        ("/clients/1/clicked/allocations/1/2", json!(2)),
        ("/clients/0/ready/reserved", json!([1, 2, 3])),
        ("/clients/0/ready/reserved", json!([1, 4])),
        ("/clients/0/ready/bars/1/output", json!(4)),
        ("/clients/0/clicked/work_areas/1", json!([0, 384, 400, 276])),
        ("/clients/0/clicked/work_areas/2", json!([0, 660, 800, 600])),
        ("/clients/0/clicks/1/actions", json!([0, 1, 0, 0])),
        ("/clients/0/clicks/3/actions", json!([1, 0, 0, 0])),
        ("/clients/1/clicks/2/actions", json!([0, 0, 0, 0])),
        ("/clients/0/outputs/1/scale", json!(1)),
        ("/clients/0/outputs/1/pixels", json!([800, 600])),
        (
            "/clients/0/clicked/bars/1",
            good["clients"][0]["ready"]["bars"][1].clone(),
        ),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(place).unwrap() = wrong;
        assert_ne!(bad, good, "{place}");
        let bad = format!("SOPHIA_AGENT_RESULT {bad}");
        assert!(check.receipt(bad.as_bytes()).is_err(), "{place}");
    }
}

#[test]
fn moving_a_bar_preserves_its_publication_and_never_claims_a_reordered_file() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let mut python = Command::new("python3");
    python
        .current_dir(Path::new(PROBE).parent().unwrap())
        .args([
            "-B",
            "bar_matrix_move_controls.py",
            "base",
            "640x360",
            "800x600",
            "vertical",
        ]);
    let result = String::from_utf8(capture(&mut python).unwrap()).unwrap();
    let check = Check::BarMatrix {
        scenario: "move",
        profile: bar_matrix::Profile::Base,
        outputs: [output(1, "640x360").unwrap(), output(2, "800x600").unwrap()],
        layout: "vertical",
    };
    check.receipt(result.as_bytes()).unwrap();
    for (was, wrong) in [
        (r#""rows":[1,2]"#, r#""rows":[2,1]"#),
        (r#""actions":[0,0]"#, r#""actions":[0,1]"#),
        (r#""cases":["m15"]"#, r#""cases":["m15","m16"]"#),
    ] {
        let changed = result.replacen(was, wrong, 1);
        assert_ne!(result, changed);
        assert!(check.receipt(changed.as_bytes()).is_err());
    }
}

#[test]
fn the_layout_receipt_preserves_both_physical_and_logical_heights() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let mut python = Command::new("python3");
    python.current_dir(Path::new(PROBE).parent().unwrap()).args(["-B", "-c", r#"
import json
import bar_matrix_layout_controls as test
rows = [test.receipt(c, "base", "vertical") for c in test.CLIENTS]
print("SOPHIA_AGENT_RESULT", json.dumps(test.check(test.transcript(rows), "base", test.SIZES, "vertical"), separators=(",", ":")))
"#]);
    let result = String::from_utf8(capture(&mut python).unwrap()).unwrap();
    let check = Check::BarMatrix {
        scenario: "layout",
        profile: bar_matrix::Profile::Base,
        outputs: [output(1, "640x360").unwrap(), output(2, "800x600").unwrap()],
        layout: "vertical",
    };
    check.receipt(result.as_bytes()).unwrap();
    assert!(
        matrix("base", "800x600", "vertical")
            .receipt(result.as_bytes())
            .is_err()
    );
    for (was, wrong) in [
        (r#""scale":2"#, r#""scale":1"#),
        (r#""height":48,"picture""#, r#""height":24,"picture""#),
        ("[40,424,400,276]", "[40,448,400,252]"),
        ("[-40,-400]", "[0,0]"),
        (r#""heights":[26,52]"#, r#""heights":[24,48]"#),
    ] {
        let changed = result.replacen(was, wrong, 1);
        assert_ne!(result, changed, "{was}");
        assert!(check.receipt(changed.as_bytes()).is_err(), "{was}");
    }
}

#[test]
fn a_returned_bar_never_shows_or_takes_what_was_left_of_the_old_one() {
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let mut python = Command::new("python3");
    python
        .current_dir(Path::new(PROBE).parent().unwrap())
        .args([
            "-B",
            "bar_matrix_unplug_controls.py",
            "pointer",
            "640x360",
            "800x600",
            "vertical",
        ]);
    let result = String::from_utf8(capture(&mut python).unwrap()).unwrap();
    let asked = |scenario, profile| Check::BarMatrix {
        scenario,
        profile,
        outputs: [output(1, "640x360").unwrap(), output(2, "800x600").unwrap()],
        layout: "vertical",
    };
    let check = asked("unplug", bar_matrix::Profile::Pointer);
    check.receipt(result.as_bytes()).unwrap();
    for other in [
        asked("change", bar_matrix::Profile::Pointer),
        asked("unplug", bar_matrix::Profile::Base),
    ] {
        assert!(other.receipt(result.as_bytes()).is_err());
    }
    let good: serde_json::Value =
        serde_json::from_str(result.trim().strip_prefix("SOPHIA_AGENT_RESULT ").unwrap()).unwrap();
    let late = &good["clients"][0]["steps"][6]["bars"][1]["picture"];
    let second = &good["clients"][0]["steps"][5]["bars"][1];
    for (place, wrong) in [
        ("/held_request", serde_json::json!(false)),
        ("/cases", serde_json::json!(["m12", "m13", "m14"])),
        ("/clients/0/unplug/popout/shown", serde_json::json!(0)),
        (
            "/clients/1/unplug/popout/copy_held",
            serde_json::json!(false),
        ),
        ("/clients/0/unplug/retiring/1", serde_json::json!(false)),
        // Bar 1 was replaced when output 2 joined.
        ("/clients/0/steps/1/bars/0/binding", serde_json::json!(3)),
        ("/clients/0/steps/1/allocation", serde_json::json!([5, 1])),
        ("/clients/1/steps/8/actions", serde_json::json!([0, 0])),
        // Settled before the removal, and twice.
        ("/clients/0/unplug/counts/0", serde_json::json!([1, 1])),
        ("/clients/1/unplug/counts/3", serde_json::json!([1, 2])),
        (
            "/clients/0/unplug/returned_pictures",
            serde_json::json!([late]),
        ),
        (
            "/clients/0/unplug/returned_pictures",
            serde_json::json!([late, second["picture"]]),
        ),
        ("/clients/0/unplug/injected/old/0", serde_json::json!(1)),
        ("/clients/0/unplug/injected/old/1", serde_json::json!(1)),
        ("/clients/1/unplug/injected/old/2", serde_json::json!(1)),
        ("/clients/0/unplug/injected/current", serde_json::json!(0)),
        ("/clients/0/steps/3/actions", serde_json::json!([0, 0])),
        (
            "/clients/0/steps/4/bars",
            serde_json::json!([good["clients"][0]["steps"][4]["bars"][0], second]),
        ),
        ("/clients/0/steps/4/work_areas/1/3", serde_json::json!(276)),
        ("/clients/0/steps/1/outputs/1/x", serde_json::json!(0)),
        ("/clients/0/steps/1/outputs/1/scale", serde_json::json!(1)),
        ("/clients/0/steps/5/bars/1/binding", serde_json::json!(2)),
        ("/clients/0/steps/5/bars/1/picture", late.clone()),
        ("/clients/1/allocations/1", serde_json::json!([3, 1])),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(place).unwrap() = wrong;
        assert_ne!(bad, good, "{place}");
        let bad = format!("SOPHIA_AGENT_RESULT {bad}");
        assert!(check.receipt(bad.as_bytes()).is_err(), "{place}");
    }
}
