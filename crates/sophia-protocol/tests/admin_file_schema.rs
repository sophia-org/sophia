//! Bind the variable-width token order to both directions of the admin codec.
use kdl::{KdlDocument, KdlNode};
use sophia_protocol::admin_files::*;
use sophia_protocol::control_records::*;

const SCHEMA: &str = include_str!("../../../protocol/sophia-admin-files-v1.kdl");

fn tokens(node: &KdlNode) -> impl Iterator<Item = &str> {
    node.entries()
        .iter()
        .filter(|entry| entry.name().is_none())
        .map(|entry| entry.value().as_string().unwrap())
}

fn number(node: &KdlNode, key: &str) -> usize {
    node.get(key)
        .unwrap()
        .as_integer()
        .unwrap()
        .try_into()
        .unwrap()
}

#[test]
fn all_admin_lines_match_the_declared_order_and_bounds() {
    let doc = KdlDocument::parse_v2(SCHEMA).unwrap();
    let protocol = doc.get("protocol").unwrap();
    assert_eq!(number(protocol, "line-bytes"), ADMIN_LINE_MAX_BYTES);
    assert_eq!(number(protocol, "catalog-bytes"), ADMIN_CATALOG_MAX_BYTES);
    let nodes = protocol.children().unwrap().nodes();
    let find = |kind: &str, name: &str| {
        nodes
            .iter()
            .find(|node| node.name().value() == kind && tokens(node).next() == Some(name))
            .unwrap()
    };
    let line = |name: &str| find("line", name);
    let token = |name: &str| find("token", name);
    assert_eq!(
        nodes.iter().filter(|n| n.name().value() == "line").count(),
        8
    );
    assert_eq!(number(line("catalog"), "max-count"), CONTROL_MAX_COMMANDS);
    assert_eq!(
        number(line("command"), "max-policy"),
        CONTROL_MAX_COMMANDS - CONTROL_SESSION_OPERATIONS.len()
    );
    assert_eq!(
        tokens(token("session-operation"))
            .skip(1)
            .collect::<Vec<_>>(),
        CONTROL_SESSION_OPERATIONS
    );
    assert_eq!(
        tokens(token("owner")).skip(1).collect::<Vec<_>>(),
        [ControlOwner::Policy.name(), ControlOwner::Session.name()]
    );
    assert_eq!(number(token("detail"), "max-bytes"), ADMIN_DETAIL_MAX_BYTES);
    assert_eq!(number(token("detail"), "min-bytes"), 0);
    let names = token("name");
    assert_eq!(number(names, "min-bytes"), 1);
    let max_name = number(names, "max-bytes");
    assert!(validate_control_name(&"x".repeat(max_name)).is_ok());
    assert!(validate_control_name(&"x".repeat(max_name + 1)).is_err());

    // Distinct values catch a swap even when the fields have the same type.
    let render = |file: &str, kind: &str, outcome: &str| {
        let node = line(kind);
        assert_eq!(node.get("file").unwrap().as_string(), Some(file));
        let mut result = format!("v1 {kind}");
        for field in tokens(node).skip(1) {
            result.push(' ');
            result.push_str(match field {
                "session_low" => "17",
                "session_high" => "23",
                "connection" => "7",
                "command_ms" => "10000",
                "frame_ms" => "2000",
                "idle_ms" => "60000",
                "request" => "9",
                "generation" => "12",
                "count" => "1",
                "owner" => "policy",
                "name" => "8:next tab",
                "outcome" => outcome,
                "detail" => "4:a é",
                literal if kind == "api" => literal,
                other => panic!("unknown {kind} field {other}"),
            });
        }
        result.push('\n');
        result.into_bytes()
    };
    assert_eq!(render("api", "api", ""), ADMIN_API_V1.as_bytes());
    let info = AdminInfo {
        session_id: [17, 23],
        connection: 7,
        command_timeout_ms: 10000,
        frame_timeout_ms: 2000,
        idle_timeout_ms: 60000,
    };
    let bytes = render("info", "info", "");
    assert_eq!(encode_admin_info(&info).unwrap(), bytes);
    assert_eq!(decode_admin_info(&bytes).unwrap(), info);
    let command = ControlCommand {
        owner: ControlOwner::Policy,
        name: "next tab".into(),
    };
    let catalog = ControlCatalog {
        generation: 12,
        commands: vec![command.clone()],
    };
    let bytes = [
        render("commands", "catalog", ""),
        render("commands", "command", ""),
    ]
    .concat();
    assert_eq!(encode_admin_catalog(&catalog).unwrap(), bytes);
    assert_eq!(decode_admin_catalog(&bytes).unwrap(), catalog);
    let invocation = AdminInvocation {
        connection: 7,
        request: 9,
        generation: 12,
        command,
    };
    let bytes = render("ctl", "invoke", "");
    assert_eq!(encode_admin_invocation(&invocation).unwrap(), bytes);
    assert_eq!(decode_admin_invocation(&bytes).unwrap(), invocation);
    let check = |kind, word, status| {
        let bytes = render("status", kind, word);
        assert_eq!(encode_admin_status(&status).unwrap(), bytes);
        assert_eq!(decode_admin_status(&bytes).unwrap(), status);
    };
    check("ready", "", AdminStatus::Ready { connection: 7 });
    check(
        "pending",
        "",
        AdminStatus::Pending {
            connection: 7,
            request: 9,
            generation: 12,
        },
    );
    let outcomes = tokens(token("outcome")).skip(1).collect::<Vec<_>>();
    for (index, word) in outcomes.iter().enumerate() {
        let outcome = ControlOutcome::from_wire((index + 1) as u16).unwrap();
        check(
            "outcome",
            word,
            AdminStatus::Outcome(AdminOutcome {
                connection: 7,
                request: 9,
                generation: 12,
                outcome,
                detail: "a é".into(),
            }),
        );
    }
    assert!(ControlOutcome::from_wire((outcomes.len() + 1) as u16).is_err());
}
