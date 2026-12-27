//! The local enrollment selection for personal commands and inspection is
//! one protected file read by the launcher. The child runs as root of a
//! private user namespace in /tmp, as the other checkpoint cases do. The key
//! is a disposable test key and its bytes stay out of the log.
use super::*;
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions, Permissions},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
};

const PATH: &str = "selection";

fn selection_scope(owner: u64, authority: u64, desktop: Desktop) -> CheckpointScope {
    CheckpointScope {
        owner: NonZeroU64::new(owner).unwrap(),
        authority: NonZeroU64::new(authority).unwrap(),
        desktop,
    }
}

fn mine() -> CheckpointScope {
    selection_scope(1, 1, Desktop::Personal)
}

fn public_key(public: [u8; 32]) -> String {
    ssh_key::PublicKey::from(ssh_key::public::Ed25519PublicKey(public))
        .to_openssh()
        .unwrap()
}

pub(super) fn selection(public: [u8; 32]) -> Value {
    json!({
        "version": 1, "owner": 1, "authority": 1, "agent": 77,
        "key": public_key(public), "expires_unix": 4_102_444_800u64,
        "principal": 77, "namespace": 2, "audience": 2,
        "commands": ["focus next"],
    })
}

/// A fresh root-owned 0600 file holding `bytes`, opened read-only.
pub(super) fn stored(bytes: &[u8]) -> File {
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    let _ = std::fs::remove_file(PATH);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true).mode(0o600);
    std::io::Write::write_all(&mut options.open(PATH).unwrap(), bytes).unwrap();
    File::open(PATH).unwrap()
}

fn read(bytes: &[u8]) -> io::Result<AssistantSelection> {
    mine().read_assistant(stored(bytes))
}

fn refused(bytes: &[u8]) -> bool {
    read(bytes).is_err()
}

#[test]
fn local_selection_is_read_only_from_a_protected_exact_file() {
    let test = module_path!().split_once("::").unwrap().1;
    checkpoint_process(
        &format!("{test}::selection_child"),
        std::process::Stdio::null(),
    );
}

#[test]
#[ignore = "run by local_selection_is_read_only_from_a_protected_exact_file in a fresh user namespace"]
fn selection_child() {
    assert_eq!(rustix::process::geteuid().as_raw(), 0);
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    let signer = Signer::new(77);
    let good = selection(signer.key().public.0);
    let exact = serde_json::to_vec(&good).unwrap();
    let with = |key: &str, value: Value| {
        let mut changed = good.clone();
        changed[key] = value;
        serde_json::to_vec(&changed).unwrap()
    };
    let without = |key: &str| {
        let mut changed = good.clone();
        changed.as_object_mut().unwrap().remove(key);
        serde_json::to_vec(&changed).unwrap()
    };

    // The stated selection, compact and with ordinary whitespace.
    for bytes in [exact.clone(), serde_json::to_vec_pretty(&good).unwrap()] {
        let (policy, source) = read(&[bytes.as_slice(), b"\n"].concat())
            .unwrap()
            .resolve(5, None)
            .unwrap();
        assert!(policy.principal == signer.principal() && policy.key == signer.key().public.0);
        assert!(
            policy.expires_unix == 4_102_444_800
                && policy.profile == OperatorProfile::Assistant
                && policy.consent == AssistantConsent::AskEveryTime
                && policy.inspection.is_none()
                && policy.window_access.is_none()
                && policy.desktop_access.is_none()
        );
        assert!(
            policy.commands.generation == 5
                && policy.commands.commands.len() == 1
                && policy.commands.commands[0].owner == ControlOwner::Policy
                && policy.commands.commands[0].name == "focus next"
        );
        assert!(
            source
                == EnrollmentSource::Launch {
                    principal: 77,
                    namespace: 2,
                    audience: 2
                }
        );
    }
    // Inspection alone, and standing consent, are the two optional fields.
    let mut inspect = good.clone();
    inspect["commands"] = json!([]);
    inspect["inspection"] = json!(true);
    let (policy, _) = read(&serde_json::to_vec(&inspect).unwrap())
        .unwrap()
        .resolve(37, NonZeroU64::new(9))
        .unwrap();
    assert!(policy.inspection == NonZeroU64::new(9) && policy.commands.commands.is_empty());
    let (policy, _) = read(&with("consent", json!("AlwaysAllowWhileUnlocked")))
        .unwrap()
        .resolve(5, None)
        .unwrap();
    assert!(policy.consent == AssistantConsent::AlwaysAllowWhileUnlocked);
    let (policy, _) = read(&with("consent", json!("AskEveryTime")))
        .unwrap()
        .resolve(5, None)
        .unwrap();
    assert!(policy.consent == AssistantConsent::AskEveryTime);

    assert!(
        read(&exact)
            .unwrap()
            .resolve(5, NonZeroU64::new(9))
            .is_err()
    );
    assert!(read(&exact).unwrap().resolve(0, None).is_err());
    assert!(
        read(&serde_json::to_vec(&inspect).unwrap())
            .unwrap()
            .resolve(5, None)
            .is_err()
    );
    let mut limit = exact.clone();
    limit.resize(4096, b' ');
    assert!(read(&limit).is_ok());
    limit.push(b' ');
    assert!(refused(&limit));

    let commands = |count, width| {
        let names: Vec<_> = (0..count).map(|i| format!("{i:0width$}")).collect();
        with("commands", json!(names))
    };
    assert!(read(&commands(15, 124)).is_ok());
    assert!(refused(&commands(16, 124)));
    assert!(refused(&commands(1, 125)));

    // Strict contents. Each case changes one thing in the accepted bytes.
    let text = String::from_utf8(exact.clone()).unwrap();
    let key = public_key(signer.key().public.0);
    let (algorithm, encoded) = key.split_once(' ').unwrap();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("not an object", b"[]".to_vec()),
        ("truncated", exact[..exact.len() - 1].to_vec()),
        ("trailing value", [exact.as_slice(), b"{}"].concat()),
        ("unknown field", with("desktop_access", json!("input"))),
        (
            "duplicate field",
            text.replacen('{', "{\"version\":1,", 1).into(),
        ),
        ("version", with("version", json!(2))),
        ("version type", with("version", json!("1"))),
        ("other owner", with("owner", json!(2))),
        ("other authority", with("authority", json!(2))),
        ("zero agent", with("agent", json!(0))),
        ("zero principal", with("principal", json!(0))),
        ("zero namespace", with("namespace", json!(0))),
        ("zero audience", with("audience", json!(0))),
        ("negative", with("namespace", json!(-2))),
        ("fraction", with("audience", json!(2.5))),
        ("expired", with("expires_unix", json!(1))),
        ("no rights", with("commands", json!([]))),
        ("zero inspection", with("inspection", json!(0))),
        ("empty command", with("commands", json!([""]))),
        (
            "repeated command",
            with("commands", json!(["focus next", "focus next"])),
        ),
        ("command type", with("commands", json!([1]))),
        ("consent", with("consent", json!("always"))),
        (
            "key algorithm",
            with("key", json!(format!("ssh-rsa {encoded}"))),
        ),
        ("key body", with("key", json!(format!("{algorithm} AAAA")))),
        ("key shortened", with("key", json!(&key[..key.len() - 4]))),
        ("key missing", with("key", json!(""))),
        ("key comment", with("key", json!(format!("{key} comment")))),
        ("two keys", with("key", json!(format!("{key}\n{key}")))),
        ("catalog supplied", with("catalog", json!(5))),
        ("inspection generation", with("inspection", json!(9))),
        ("session operation", with("commands", json!(["logout"]))),
        ("wrong order", with("commands", json!(["z", "a"]))),
        (
            "consent object",
            with("consent", json!({"AlwaysAllowWhileUnlocked":null})),
        ),
    ];
    for (name, bytes) in &cases {
        assert!(refused(bytes), "{name}");
    }
    for field in [
        "version",
        "owner",
        "authority",
        "agent",
        "key",
        "expires_unix",
        "principal",
        "namespace",
        "audience",
        "commands",
    ] {
        assert!(refused(&without(field)), "missing {field}");
    }

    // The demo permission replaces commands and inspection. All of its target
    // comes from this file.
    let mut demo = good.clone();
    demo["commands"] = json!([]);
    demo["demo"] = json!({"recipe": "demo", "size": [540, 352], "click": [410, 260]});
    let steps = DemoSteps {
        recipe: RecipeName::new("demo").unwrap(),
        size: (540, 352),
        click: (410, 260),
    };
    let resolved = |value: &Value| {
        read(&serde_json::to_vec(value).unwrap()).and_then(|chosen| chosen.resolve(5, None))
    };
    let (policy, _) = resolved(&demo).unwrap();
    assert!(policy.window_access == Some(WindowAccess::Demo(steps)));
    assert!(
        policy.profile == OperatorProfile::Isolated
            && policy.consent == AssistantConsent::AskEveryTime
            && policy.commands.commands.is_empty()
            && policy.inspection.is_none()
            && policy.desktop_access.is_none()
    );
    for (name, path, value) in [
        ("with a command", "/commands", json!(["focus next"])),
        ("standing", "/consent", json!("AlwaysAllowWhileUnlocked")),
        ("a recipe name", "/demo/recipe", json!("Demo")),
        ("no recipe", "/demo/recipe", json!("")),
        ("a click outside", "/demo/click", json!([540, 0])),
        ("half a size", "/demo/size", json!([540])),
        ("no target", "/demo", json!({})),
        ("nothing", "/demo", Value::Null),
    ] {
        let mut changed = demo.clone();
        changed["consent"] = json!("AskEveryTime");
        *changed.pointer_mut(path).unwrap() = value;
        assert!(resolved(&changed).is_err(), "demo {name}");
    }
    let mut extra = demo.clone();
    extra["inspection"] = json!(true);
    assert!(resolved(&extra).is_err(), "demo with inspection");
    let mut extra = demo.clone();
    extra["demo"]["steps"] = json!([]);
    assert!(resolved(&extra).is_err(), "demo with steps of its own");

    // The scope must be the one the file names, on a personal desktop.
    for other in [
        selection_scope(2, 1, Desktop::Personal),
        selection_scope(1, 2, Desktop::Personal),
        selection_scope(1, 1, Desktop::Disposable),
    ] {
        assert!(other.read_assistant(stored(&exact)).is_err());
    }

    // The descriptor: protected, single-link, regular and read-only.
    for mode in [0o640, 0o604, 0o700, 0o4600] {
        let file = stored(&exact);
        std::fs::set_permissions(PATH, Permissions::from_mode(mode)).unwrap();
        assert!(mine().read_assistant(file).is_err(), "mode {mode:o}");
    }
    let file = stored(&exact);
    std::fs::hard_link(PATH, "second-name").unwrap();
    assert!(mine().read_assistant(file).is_err());
    std::fs::remove_file("second-name").unwrap();
    drop(stored(&exact));
    let writable = OpenOptions::new()
        .read(true)
        .write(true)
        .open(PATH)
        .unwrap();
    assert!(mine().read_assistant(writable).is_err());
    assert!(mine().read_assistant(File::open(".").unwrap()).is_err());
    let (pipe, _writer) = std::os::unix::net::UnixStream::pair().unwrap();
    assert!(
        mine()
            .read_assistant(File::from(std::os::fd::OwnedFd::from(pipe)))
            .is_err()
    );

    // Reading changes nothing, and the same file still reads afterwards.
    assert!(std::fs::read(PATH).unwrap() == exact);
    assert!(mine().read_assistant(File::open(PATH).unwrap()).is_ok());

    // One reservation per agent, key and protected launch tuple, even
    // before Session owns the checkpoint.
    let (policies, receipts) = presenter::roots();
    let (mut owner, _file) = mine().create(&policies, &receipts).unwrap();
    owner.select_assistant(stored(&exact)).unwrap();
    let mut next = selection(Signer::new(78).key().public.0);
    next["agent"] = json!(78);
    next["principal"] = json!(78);
    let reserve = |owner: &mut CheckpointCustodian, data: &Value| {
        owner.select_assistant(stored(&serde_json::to_vec(data).unwrap()))
    };
    for field in ["agent", "key", "principal"] {
        let mut conflict = next.clone();
        conflict[field] = good[field].clone();
        assert!(reserve(&mut owner, &conflict).is_err(), "{field}");
    }
    assert!(reserve(&mut owner, &next).is_ok());
    presenter_wire::selected_pair(owner);
}
