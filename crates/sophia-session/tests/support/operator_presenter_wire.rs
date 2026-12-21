//! A fake Session builds the review object independently and checks every
//! reply byte. It shares the production digest, fingerprint and JSON serializer.
//! No device, seat or display is opened. Keep receipts out of panic messages.
use super::*;
use serde_json::{Value, json};
use sophia_factotum::operator::Purpose;
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
};

const WAIT: Duration = Duration::from_secs(2);
const FIRST: [u8; 16] = [8; 16];
const SECOND: [u8; 16] = [9; 16];

pub(super) fn statement(purpose: Purpose) -> Statement {
    let admit = purpose == Purpose::Admit;
    let signer = Signer::new(42);
    Statement {
        purpose,
        seat: [2; 32],
        session: 5,
        attempt: 1 + u64::from(admit),
        credential: 1,
        lock_epoch: 1,
        desktop: Desktop::Personal,
        policy: signer.policy(ControlCatalog {
            generation: 5,
            commands: vec![ControlCommand {
                owner: ControlOwner::Policy,
                name: "focus next".into(),
            }],
        }),
        channel: Channel::Ssh {
            host_key_sha256: [3; 32],
            session_id: vec![1; 32],
        },
        lease_ms: if admit { 10_000 } else { 0 },
        window: None,
    }
}

/// The review object as the wire contract states it, written out by hand.
fn review(s: &Statement, stage: &str, receipt: [u8; 16]) -> Value {
    json!({
        "stage": stage, "receipt": receipt, "principal": {"agent": 42},
        "source": {"ssh_host_sha256": vec![3u8; 32]}, "session": 5, "epoch": 1,
        "attempt": if stage == "enroll" { 1 } else { 2 }, "credential": 1,
        "desktop": "Personal", "profile": "Assistant",
        "consent": "AlwaysAllowWhileUnlocked",
        "key": sophia_factotum::operator::fingerprint(s.policy.key),
        "expires": s.policy.expires_unix, "lease": if stage == "enroll" { 0 } else { 10_000 },
        "catalog": 5, "inspection": null, "commands": ["focus next"],
        "binding": s.binding().unwrap(),
    })
}

fn frame(review: &Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(review).unwrap();
    bytes.push(b'\n');
    bytes
}

fn send(mut channel: &UnixStream, bytes: &[u8]) {
    // The presenter may already have closed. The caller checks the outcome.
    let _ = channel.write_all(bytes);
}

fn answered(mut channel: &UnixStream, code: u8, receipt: [u8; 16]) -> bool {
    let mut reply = [0; 17];
    channel.read_exact(&mut reply).is_ok() && reply[0] == code && reply[1..] == receipt
}

fn started(last: u64) -> (OwnerPresenter, UnixStream) {
    start_pair(OwnerPresenter::pair().unwrap(), last)
}

fn start_pair(
    (mut presenter, channel): (OwnerPresenter, UnixStream),
    last: u64,
) -> (OwnerPresenter, UnixStream) {
    channel.set_read_timeout(Some(WAIT)).unwrap();
    send(&channel, b"SOPHOW01");
    send(&channel, &[2; 32]);
    send(&channel, &5u64.to_le_bytes());
    send(&channel, &last.to_le_bytes());
    let startup = presenter.startup(Instant::now() + WAIT).unwrap();
    assert!(startup.seat == [2; 32] && startup.session == 5 && startup.last_attempt == last);
    (presenter, channel)
}

/// The launcher selected agents 77 and 78 in that order. Neither the order
/// nor the first incoming principal identifies an approved enrollment.
pub(super) fn selected_pair(mut custodian: CheckpointCustodian) {
    let (mut presenter, channel) = start_pair(custodian.assistant_presenter().unwrap(), 0);
    assert!(custodian.assistant_presenter().is_err());
    let admit = statement(Purpose::Admit);
    send(&channel, &frame(&review(&admit, "admit", FIRST)));
    let pending = presenter.review(Instant::now() + WAIT).unwrap().unwrap();
    assert!(pending.request() == (Purpose::Admit, admit.policy.principal));
    assert!(pending.enroll_assistant().unwrap().is_none());
    assert!(answered(&channel, b'D', FIRST));
    let mut s = statement(Purpose::Enroll);
    s.policy.expires_unix = 4_102_444_800;
    s.policy.consent = AssistantConsent::AskEveryTime;
    for (i, (agent, command, answer)) in [
        (78, "focus next", b'E'),
        (77, "focus previous", b'D'),
        (42, "focus next", b'D'),
        (77, "focus next", b'E'),
        (78, "focus next", b'D'),
    ]
    .into_iter()
    .enumerate()
    {
        let who = Signer::new(agent);
        let receipt = [10 + i as u8; 16];
        s.attempt = admit.attempt + i as u64 + 1;
        s.credential = s.attempt;
        s.policy.principal = who.principal();
        s.policy.key = who.key().public.0;
        s.policy.commands.commands[0].name = command.into();
        s.policy.commands.generation = 12 + s.attempt;
        s.channel = Channel::Launch {
            principal: u64::from(agent),
            namespace: 2,
            audience: 2,
            launch: s.attempt,
        };
        let mut question = review(&s, "enroll", receipt);
        question["principal"] = json!({"agent":agent});
        question["source"] =
            json!({"principal":agent,"namespace":2,"audience":2,"launch":s.attempt});
        question["consent"] = json!("AskEveryTime");
        question["catalog"] = json!(s.policy.commands.generation);
        question["commands"] = json!([command]);
        question["attempt"] = json!(s.attempt);
        question["credential"] = json!(s.credential);
        send(&channel, &frame(&question));
        let review = presenter.review(Instant::now() + WAIT).unwrap().unwrap();
        assert!(review.request() == (Purpose::Enroll, who.principal()));
        let result = review.enroll_assistant().unwrap();
        assert!(answered(&channel, answer, receipt));
        assert!(result.as_ref() == (answer == b'E').then_some(&s));
    }
}

#[test]
fn ambiguous_or_zero_principal_ends_review_without_answer() {
    for principal in [
        json!({"agent": 42, "device": 4}),
        json!({"agent": 0}),
        json!({}),
    ] {
        let (mut presenter, channel) = started(0);
        let mut question = review(&statement(Purpose::Enroll), "enroll", FIRST);
        question["principal"] = principal;
        send(&channel, &frame(&question));
        assert!(presenter.review(Instant::now() + WAIT).is_err());
        assert!(!answered(&channel, b'E', FIRST));
    }
}

#[test]
fn startup_and_confirmations_cannot_repeat_or_move_backwards() {
    let end = Instant::now() + WAIT;
    let mut intent = statement(Purpose::Enroll);
    for (header, seat, generation, last) in [
        (b"SOPHOW00", [2; 32], 5u64, 0u64),
        (b"SOPHOW01", [0; 32], 5, 0),
        (b"SOPHOW01", [2; 32], 0, 0),
        (b"SOPHOW01", [2; 32], 5, u64::MAX),
    ] {
        let (mut presenter, channel) = OwnerPresenter::pair().unwrap();
        send(&channel, header);
        send(&channel, &seat);
        send(&channel, &generation.to_le_bytes());
        send(&channel, &last.to_le_bytes());
        assert!(presenter.startup(end).is_err());
        assert!(presenter.review(end).is_err());
    }
    let (mut presenter, _channel) = started(0);
    assert!(presenter.startup(end).is_err());
    let (mut presenter, channel) = started(1);
    send(&channel, &frame(&review(&intent, "enroll", FIRST)));
    assert!(presenter.review(end).is_err());
    assert!(!answered(&channel, b'E', FIRST));
    let (mut presenter, channel) = started(0);
    send(&channel, &frame(&review(&intent, "enroll", FIRST)));
    presenter
        .review(end)
        .unwrap()
        .unwrap()
        .confirm(&intent, Decision::ConfirmEnrollment)
        .unwrap();
    assert!(answered(&channel, b'E', FIRST));
    intent.attempt = 2;
    intent.credential = 2;
    intent.lock_epoch = 0;
    let mut earlier = review(&intent, "enroll", SECOND);
    earlier["attempt"] = json!(2);
    earlier["credential"] = json!(2);
    earlier["epoch"] = json!(0);
    send(&channel, &frame(&earlier));
    assert!(presenter.review(end).is_err());
    assert!(!answered(&channel, b'E', SECOND));
}

#[test]
fn idle_then_decline_preserves_the_console_but_consumes_the_attempt() {
    let (mut presenter, channel) = started(0);
    assert!(
        presenter
            .review(Instant::now() + Duration::from_millis(20))
            .unwrap()
            .is_none()
    );
    let mut s = statement(Purpose::Enroll);
    let first = frame(&review(&s, "enroll", FIRST));
    send(&channel, &first);
    let end = Instant::now() + WAIT;
    let pending = presenter.review(end).unwrap().unwrap();
    assert_eq!(pending.attempt(), 1);
    assert_eq!(pending.lock_epoch(), 1);
    assert!(pending.launch_generation().is_none());
    pending.decline().unwrap();
    assert!(answered(&channel, b'D', FIRST));
    s.attempt = 5;
    s.credential = 5;
    s.lock_epoch = 7;
    let mut later = review(&s, "enroll", SECOND);
    later["attempt"] = json!(5);
    later["credential"] = json!(5);
    later["epoch"] = json!(7);
    send(&channel, &frame(&later));
    let pending = presenter.review(end).unwrap().unwrap();
    assert_eq!(pending.attempt(), 5);
    assert_eq!(pending.lock_epoch(), 7);
    pending.confirm(&s, Decision::ConfirmEnrollment).unwrap();
    assert!(answered(&channel, b'E', SECOND));
    send(&channel, &first);
    assert!(presenter.review(end).is_err());
}

#[test]
fn dropping_a_review_or_queuing_a_second_one_ends_the_console() {
    for queued in [true, false] {
        let (mut presenter, channel) = started(0);
        let question = frame(&review(&statement(Purpose::Enroll), "enroll", FIRST));
        send(&channel, &question);
        let end = Instant::now() + WAIT;
        let pending = presenter.review(end).unwrap().unwrap();
        if queued {
            send(&channel, &question);
            assert!(pending.decline().is_err());
        } else {
            drop(pending);
        }
        assert!(presenter.review(end).is_err());
        assert!(!answered(&channel, b'D', FIRST));
    }
}

/// Runs `confirm` on its own thread while `session` plays Session. Returns
/// the result and every byte left unread. After a refusal the presenter is
/// still alive when the end of the stream is read, so it closed the channel.
fn exchange(
    expected: &Statement,
    decision: Decision,
    wait: Duration,
    session: impl FnOnce(&UnixStream),
) -> (io::Result<()>, Vec<u8>) {
    let (mut presenter, channel) = started(0);
    let expected = expected.clone();
    let started = Instant::now();
    let worker = std::thread::spawn(move || {
        let result = presenter.review(started + wait).and_then(|review| {
            review
                .expect("unexpected idle console")
                .confirm(&expected, decision)
        });
        (presenter, result)
    });
    session(&channel);
    let (presenter, result) = worker.join().unwrap();
    assert!(started.elapsed() < wait + WAIT, "confirm was not bounded");
    let presenter = result.is_err().then_some(presenter);
    let mut rest = Vec::new();
    // Closing with a queued request can reset the socket instead of returning EOF.
    if let Err(e) = (&channel).read_to_end(&mut rest) {
        assert!(result.is_err());
        assert_eq!(e.kind(), io::ErrorKind::ConnectionReset);
    }
    drop(presenter);
    (result, rest)
}

fn refused(expected: &Statement, decision: Decision, wait: Duration, bytes: &[u8]) -> bool {
    let (result, rest) = exchange(expected, decision, wait, |channel| send(channel, bytes));
    result.is_err() && rest.is_empty()
}

/// Admission through the first answer, then whatever `active` supplies.
fn admission(
    decision: Decision,
    code: u8,
    active: impl FnOnce(&Statement) -> Vec<u8>,
) -> (io::Result<()>, Vec<u8>) {
    let s = statement(Purpose::Admit);
    exchange(&s, decision, WAIT, |channel| {
        send(channel, &frame(&review(&s, "admit", FIRST)));
        assert!(answered(channel, code, FIRST), "missing first answer");
        send(channel, &active(&s));
    })
}

#[test]
fn inspection_only_needs_the_exact_protected_launch_and_an_unexpired_key() {
    let mut s = statement(Purpose::Enroll);
    s.channel = Channel::Launch {
        principal: 7,
        namespace: 8,
        launch: 9,
        audience: 10,
    };
    s.policy.commands.commands.clear();
    s.policy.inspection = NonZeroU64::new(2);
    let mut question = review(&s, "enroll", FIRST);
    question["commands"] = json!([]);
    question["inspection"] = json!(2);
    question["source"] = json!({"principal":7,"namespace":8,"audience":10,"launch":9});
    let exact = frame(&question);
    for invalid in [
        json!({"principal":7,"namespace":8,"audience":10}),
        json!({"principal":7,"namespace":8,"audience":10,"launch":0}),
        json!({"launch":9,"ssh_host_sha256":vec![3u8; 32]}),
    ] {
        let mut malformed = question.clone();
        malformed["source"] = invalid;
        let (mut presenter, channel) = started(0);
        send(&channel, &frame(&malformed));
        assert!(presenter.review(Instant::now() + WAIT).is_err());
    }
    let (mut presenter, channel) = started(0);
    send(&channel, &exact);
    let pending = presenter.review(Instant::now() + WAIT).unwrap().unwrap();
    assert_eq!(pending.launch_generation(), NonZeroU64::new(9));
    pending.decline().unwrap();
    assert!(answered(&channel, b'D', FIRST));
    let (result, rest) = exchange(&s, Decision::ConfirmEnrollment, WAIT, |channel| {
        send(channel, &exact);
        assert!(answered(channel, b'E', FIRST));
    });
    assert!(result.is_ok() && rest.is_empty());
    for launch in [0, 11] {
        s.channel = Channel::Launch {
            principal: 7,
            namespace: 8,
            launch,
            audience: 10,
        };
        assert!(refused(&s, Decision::ConfirmEnrollment, WAIT, &exact));
    }
    s.policy.expires_unix = 1;
    question["expires"] = json!(1);
    question["binding"] = json!(s.binding().unwrap());
    assert!(refused(
        &s,
        Decision::ConfirmEnrollment,
        WAIT,
        &frame(&question)
    ));
}

#[test]
fn exact_reviews_are_answered_once_per_stage() {
    let s = statement(Purpose::Enroll);
    let (result, rest) = exchange(&s, Decision::ConfirmEnrollment, WAIT, |channel| {
        send(channel, &frame(&review(&s, "enroll", FIRST)));
        assert!(answered(channel, b'E', FIRST), "missing enrollment answer");
    });
    assert!(result.is_ok() && rest.is_empty());
    for (decision, code) in [
        (Decision::ApproveOnce, b'A'),
        (Decision::InvokeStandingAssistant, b'S'),
    ] {
        let (result, rest) = admission(decision, code, |s| frame(&review(s, "active", SECOND)));
        assert!(result.is_ok() && rest.len() == 17 && rest[0] == b'V' && rest[1..] == SECOND);
    }
}

#[test]
fn a_review_that_differs_in_any_byte_gets_no_answer() {
    let s = statement(Purpose::Enroll);
    let good = review(&s, "enroll", FIRST);
    let exact = frame(&good);
    let with = |key: &str, value: Value| {
        let mut changed = good.clone();
        changed[key] = value;
        frame(&changed)
    };
    let mut binding = s.binding().unwrap();
    binding[0] ^= 1;
    let text = String::from_utf8(exact.clone()).unwrap();
    let cases = [
        ("commands", with("commands", json!(["focus previous"]))),
        (
            "more commands",
            with("commands", json!(["focus next", "focus previous"])),
        ),
        ("inspection", with("inspection", json!(1))),
        ("profile", with("profile", json!("Operator"))),
        ("desktop", with("desktop", json!("Disposable"))),
        ("principal", with("principal", json!({"agent": 43}))),
        (
            "host",
            with("source", json!({"ssh_host_sha256": vec![4u8; 32]})),
        ),
        ("session", with("session", json!(6))),
        ("attempt", with("attempt", json!(2))),
        ("lease", with("lease", json!(10_000))),
        ("stage", with("stage", json!("admit"))),
        ("binding", with("binding", json!(binding))),
        ("no binding", with("binding", Value::Null)),
        ("short receipt", with("receipt", json!(vec![8u8; 15]))),
        (
            "extra field",
            with("desktop_access", json!({"input": true, "frames": false})),
        ),
        (
            "duplicate field",
            text.replacen('{', "{\"stage\":\"enroll\",", 1).into(),
        ),
        ("other spelling", text.replacen('{', "{ ", 1).into()),
        ("overlong", [vec![b' '; 4097], exact.clone()].concat()),
    ];
    for (name, bytes) in &cases {
        assert!(
            refused(&s, Decision::ConfirmEnrollment, WAIT, bytes),
            "{name}"
        );
    }
    // The exact frame under the wrong decision, scope or desktop.
    assert!(refused(&s, Decision::ApproveOnce, WAIT, &exact));
    let mut other = s.clone();
    other.policy.commands.commands.clear();
    assert!(refused(&other, Decision::ConfirmEnrollment, WAIT, &exact));
    let mut disposable = s.clone();
    disposable.desktop = Desktop::Disposable;
    let mut plain = good.clone();
    plain["desktop"] = json!("Disposable");
    plain.as_object_mut().unwrap().remove("binding");
    assert!(refused(
        &disposable,
        Decision::ConfirmEnrollment,
        WAIT,
        &frame(&plain)
    ));
}

#[test]
fn late_and_incomplete_reviews_end_within_the_deadline() {
    let s = statement(Purpose::Enroll);
    let exact = frame(&review(&s, "enroll", FIRST));
    let brief = Duration::from_millis(150);
    // Already expired and sent without its end.
    assert!(refused(
        &s,
        Decision::ConfirmEnrollment,
        Duration::ZERO,
        &exact
    ));
    assert!(refused(
        &s,
        Decision::ConfirmEnrollment,
        brief,
        &exact[..exact.len() - 1]
    ));
    let (result, rest) = exchange(&s, Decision::ConfirmEnrollment, WAIT, |channel| {
        send(channel, &exact[..exact.len() / 2]);
        channel.shutdown(std::net::Shutdown::Write).unwrap();
    });
    assert!(result.is_err() && rest.is_empty());
    // An approved admission whose active review never arrives.
    let s = statement(Purpose::Admit);
    let (result, rest) = exchange(&s, Decision::ApproveOnce, brief, |channel| {
        send(channel, &frame(&review(&s, "admit", FIRST)));
        assert!(answered(channel, b'A', FIRST), "missing first answer");
    });
    assert!(result.is_err() && rest.is_empty());
}

#[test]
fn the_active_review_needs_a_new_receipt_and_the_same_scope() {
    let changed = |key: &'static str, value: Value| {
        move |s: &Statement| {
            let mut active = review(s, "active", SECOND);
            active[key] = value;
            frame(&active)
        }
    };
    type ActiveFrame = Box<dyn FnOnce(&Statement) -> Vec<u8>>;
    let cases: [(&str, ActiveFrame); 6] = [
        (
            "repeated receipt",
            Box::new(|s: &Statement| frame(&review(s, "active", FIRST))),
        ),
        (
            "admit again",
            Box::new(|s: &Statement| frame(&review(s, "admit", SECOND))),
        ),
        (
            "enroll",
            Box::new(|s: &Statement| frame(&review(s, "enroll", SECOND))),
        ),
        ("lease", Box::new(changed("lease", json!(10_001)))),
        ("commands", Box::new(changed("commands", json!([])))),
        ("extra field", Box::new(changed("toggle", json!("read")))),
    ];
    for (name, active) in cases {
        let (result, rest) = admission(Decision::ApproveOnce, b'A', active);
        assert!(result.is_err() && rest.is_empty(), "{name}");
    }
}

#[test]
fn assistant_admission_declines_changes_to_the_protected_intent() {
    let launch = |launch| Channel::Launch {
        principal: 42,
        namespace: 2,
        audience: 2,
        launch,
    };
    let mut s = statement(Purpose::Admit);
    s.attempt = 3;
    s.channel = launch(7);
    for case in ["credential", "lease", "launch", "command", "consent", "ssh"] {
        let (mut presenter, channel) = started(2);
        let mut question = review(&s, "admit", FIRST);
        question["attempt"] = json!(3);
        question["source"] = json!({"principal":42,"namespace":2,"audience":2,"launch":7});
        let mut intent = s.clone();
        match case {
            "credential" => intent.credential = 2,
            "lease" => intent.lease_ms -= 1,
            "launch" => intent.channel = launch(8),
            "command" => intent.policy.commands.commands[0].name = "focus previous".into(),
            "consent" => intent.policy.consent = AssistantConsent::AskEveryTime,
            "ssh" => {
                intent.channel = statement(Purpose::Admit).channel;
                question["source"] = json!({"ssh_host_sha256":vec![3u8; 32]});
                question["binding"] = json!(intent.binding().unwrap());
            }
            _ => unreachable!(),
        }
        send(&channel, &frame(&question));
        let pending = presenter.review(Instant::now() + WAIT).unwrap().unwrap();
        let result = pending.admit_assistant(
            intent.policy,
            intent.credential,
            intent.channel,
            intent.lease_ms,
            Decision::ApproveOnce,
        );
        assert!(result.unwrap().is_none(), "{case}");
        assert!(answered(&channel, b'D', FIRST), "{case}");
    }
}

#[test]
fn stale_standing_decision_declines_only_that_invocation() {
    let (mut presenter, channel) = started(1);
    let mut s = statement(Purpose::Admit);
    s.policy.consent = AssistantConsent::AskEveryTime;
    s.channel = Channel::Launch {
        principal: 42,
        namespace: 2,
        audience: 2,
        launch: 7,
    };
    let expected = s.clone();
    let worker = std::thread::spawn(move || {
        for decision in [Decision::InvokeStandingAssistant, Decision::ApproveOnce] {
            let pending = presenter.review(Instant::now() + WAIT).unwrap().unwrap();
            let result = pending
                .admit_assistant(
                    expected.policy.clone(),
                    expected.credential,
                    expected.channel.clone(),
                    expected.lease_ms,
                    decision,
                )
                .unwrap();
            assert_eq!(
                result.map(|s| s.attempt),
                (decision == Decision::ApproveOnce).then_some(3)
            );
        }
    });
    for (stage, attempt, receipt, code) in [
        ("admit", 2, FIRST, b'D'),
        ("admit", 3, SECOND, b'A'),
        ("active", 3, [10; 16], b'V'),
    ] {
        s.attempt = attempt;
        let mut question = review(&s, stage, receipt);
        question["source"] = json!({"principal":42,"namespace":2,"audience":2,"launch":7});
        question["consent"] = json!("AskEveryTime");
        question["attempt"] = json!(attempt);
        send(&channel, &frame(&question));
        assert!(answered(&channel, code, receipt));
    }
    worker.join().unwrap();
}

#[test]
fn catalog_review_keeps_rights_and_never_restores_standing_consent() {
    let prior = statement(Purpose::Enroll).policy;
    assert!(prior.consent == AssistantConsent::AlwaysAllowWhileUnlocked);
    let source = EnrollmentSource::Launch {
        principal: 42,
        namespace: 2,
        audience: 2,
    };
    for case in [
        "valid",
        "unchanged",
        "inspection",
        "command",
        "expiry",
        "standing",
        "source",
    ] {
        let (mut presenter, channel) = started(2);
        let mut s = statement(Purpose::Enroll);
        s.attempt = 3;
        s.credential = 3;
        s.policy = prior.clone();
        s.policy.commands.generation = if case == "unchanged" { 5 } else { 6 };
        if case != "standing" {
            s.policy.consent = AssistantConsent::AskEveryTime;
        }
        if case == "inspection" {
            s.policy.inspection = NonZeroU64::new(12);
        }
        if case == "command" {
            s.policy.commands.commands[0].name = "focus previous".into();
        }
        if case == "expiry" {
            s.policy.expires_unix += 1;
        }
        let audience = if case == "source" { 9 } else { 2 };
        s.channel = Channel::Launch {
            principal: 42,
            namespace: 2,
            audience,
            launch: 7,
        };
        let mut question = review(&s, "enroll", FIRST);
        question["source"] = json!({"principal":42,"namespace":2,"audience":audience,"launch":7});
        question["credential"] = json!(3);
        question["attempt"] = json!(3);
        question["catalog"] = json!(s.policy.commands.generation);
        question["inspection"] = json!(s.policy.inspection);
        question["commands"] = json!([s.policy.commands.commands[0].name]);
        if case != "standing" {
            question["consent"] = json!("AskEveryTime");
        }
        send(&channel, &frame(&question));
        let pending = presenter.review(Instant::now() + WAIT).unwrap().unwrap();
        let result = pending.reapprove_catalog(&prior, source).unwrap();
        assert!(result.as_ref() == (case == "valid").then_some(&s), "{case}");
        assert!(
            answered(&channel, if case == "valid" { b'E' } else { b'D' }, FIRST),
            "{case}"
        );
    }
}
