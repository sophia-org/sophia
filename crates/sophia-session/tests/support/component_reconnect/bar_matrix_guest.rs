//! One bar connection on two fixed outputs, for a disposable guest without a
//! screen. Run by `tools/probes/t461/linux/pull/launcher.sh --bar-matrix`, which
//! first asks `the_host_is_ready` of the same build and boots nothing if it fails.
//! It must compile without `experimental-target-pointer`, which `base` leaves out.
use super::*;

const CLIENTS: [&str; 2] = ["/usr/bin/sophia-bar-c", "/usr/bin/sophia-bar-rust"];
const THICKNESS: u16 = 24;

/// `fixed PROFILE WxH WxH LAYOUT`, as the launcher checked it.
fn profile() -> String {
    let request = std::env::var("SOPHIA_BAR_MATRIX").expect("run by launcher.sh --bar-matrix");
    let words: Vec<_> = request.split(' ').collect();
    let ["fixed", profile, _, _, "horizontal" | "vertical"] = words[..] else {
        panic!("{request}")
    };
    profile.into()
}

/// Session's own preparation of the launch. Only the profile entry asks for
/// every output, as on a real desktop.
fn prepare(h: &mut Harness, client: &str, each_output: bool) {
    let selection = ShellComponentConfig {
        id: "bar".into(),
        role: ShellComponentRole::Bar,
        executable: client.into(),
        config: None,
        reservation: None,
        gpu: ShellGpuMode::Denied,
        transport: sophia_config::ShellTransportSelection::NineP2000L,
        services: Vec::new(),
        service_actions: Vec::new(),
        pointer: Default::default(),
        preferred_output: None,
        each_output,
    };
    let root = h.root.join("supervised");
    std::fs::create_dir(&root).unwrap();
    h.owner = ShellComponentSession::prepare(
        &[selection],
        THICKNESS,
        None,
        &root,
        ShellContentAdmissionPolicy::Granted {
            discrete_input: true,
        },
    )
    .unwrap_or_else(|error| panic!("bar-matrix host refused the launch: {error}"));
}

/// Needs no guest, group or client.
fn ready() {
    let each_output = match profile().as_str() {
        "legacy" | "legacy-off" => false,
        "base" | "pointer" => true,
        other => panic!("{other}"),
    };
    for client in CLIENTS {
        prepare(&mut Harness::inventory(1, None), client, each_output);
    }
    // Until the host has the bindings snapshot, the copy barrier and the
    // settlement records, a boot could only waste the guest.
    panic!("bar-matrix has no measurements yet");
}

#[test]
#[ignore = "asked by launcher.sh --bar-matrix before it boots a guest"]
fn the_host_is_ready() {
    ready();
}

#[test]
#[ignore = "requires both SDK clients, sophia-intake and a fresh /cg/lab in a disposable guest"]
fn guest_one_connection_serves_both_outputs() {
    ready();
}
