//! Both packaged producers share the real Session launch owner and reader
//! service. Their display callbacks and the menu's keyboard input are supplied.
use super::*;
use sophia_config::{ServiceName, ShellGpuMode, ShellTransportSelection};
use sophia_protocol::service_files::ServiceId;
use sophia_runtime::service_files::{HostServices, ServiceGrant};

pub(super) struct Panel {
    pub(super) key: ComponentConnectionKey,
    pub(super) published: bool,
    pub(super) digests: Vec<[u8; 32]>,
}

impl Desktop {
    fn prepare_panel(
        &mut self,
        host: HostServices,
    ) -> (usize, component_launch::ShellComponentLaunch) {
        let config = ShellComponentConfig {
            id: "panel".into(),
            role: ShellComponentRole::Bar,
            executable: "/usr/bin/bar-test".into(),
            config: Some("/etc/panel.kdl".into()),
            gpu: ShellGpuMode::Denied,
            transport: ShellTransportSelection::NineP2000L,
            reservation: None,
            services: vec![ServiceName::System],
            service_actions: Vec::new(),
            pointer: Default::default(),
            each_output: false,
            preferred_output: None,
        };
        let slot = self
            .owner
            .add(
                &config.id,
                config.role,
                &self.root.join("bar"),
                rustix::process::geteuid().as_raw(),
            )
            .unwrap();
        let endpoint = || self.auth.coordinator.endpoint();
        self.owner
            .authenticate(
                slot,
                crate::launch_authentication::LaunchPolicy {
                    principal: 4,
                    namespace: 2,
                    audience: 4,
                    role: sophia_runtime::ProtectionDomainRole::MetadataShell,
                },
                "bar",
                endpoint(),
            )
            .unwrap();
        self.owner
            .grant_services(
                slot,
                ServiceGrant {
                    host,
                    services: vec![ServiceId::System],
                    actions: vec![],
                },
                &self.root.join("reader"),
                endpoint(),
            )
            .unwrap();
        let plan = component_launch::ShellComponentLaunch::new(config, Some(24), None).unwrap();
        (slot, plan)
    }

    fn start_panel(&mut self, slot: usize, plan: &component_launch::ShellComponentLaunch) {
        let key = self
            .owner
            .start_linux_shell(
                slot,
                plan,
                ShellContentAdmissionPolicy::Granted {
                    discrete_input: true,
                },
            )
            .unwrap();
        self.panel = Some(Panel {
            key,
            published: false,
            digests: Vec::new(),
        });
    }
}

#[test]
#[ignore = "requires a disposable paired menu guest with the system reader and a seconds clock"]
fn menu_input_while_the_panel_is_drawing() {
    let host = HostServices::new(false);
    let mut desktop = Desktop::new(Launch::Direct);
    let (slot, plan) = desktop.prepare_panel(host.clone());
    let mut menu = desktop.start(Launch::Direct);
    while desktop.owner.phase(menu.key).unwrap() != ComponentConnectionPhase::Connected {
        desktop.turn(&mut menu).unwrap();
    }
    desktop.start_panel(slot, &plan);
    while desktop.panel.as_ref().unwrap().digests.is_empty() || host.state().system.readers() != 1 {
        desktop.turn(&mut menu).unwrap();
    }
    let key = desktop.panel.as_ref().unwrap().key;
    let peers = [menu.key, key].map(|key| {
        let process = desktop.owner.authenticated_supervisor(key).unwrap();
        let pid = process.peer_id().unwrap();
        assert_eq!(process.child_id(), Some(pid));
        pid
    });
    assert_ne!(peers[0], peers[1]);
    desktop.show_two(&mut menu);
    let input = menu.frames.iter().map(check_picture).collect::<Vec<_>>();
    assert_eq!(input.len(), 2);
    assert_ne!(input[0], input[1]);
    let count = desktop.panel.as_ref().unwrap().digests.len();
    while desktop.panel.as_ref().unwrap().digests.len() == count {
        desktop.turn(&mut menu).unwrap();
    }
    for ((key, pid), group) in [menu.key, key].into_iter().zip(peers).zip(["p1", "p2"]) {
        assert_eq!(
            desktop.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Connected
        );
        assert_eq!(leaf(group, "cgroup.procs").trim(), pid.to_string());
    }
    assert_eq!(host.state().system.readers(), 1);
    assert_eq!(check_picture(&menu.frames[1]), input[1]);
    println!(
        "paired menu={} edited={} panel-frames={} readers=1",
        &input[0][..16],
        &input[1][..16],
        count + 1
    );
    let retained = menu.frames[1].clone();
    desktop.owner.request_logout(menu.key).unwrap();
    desktop.reap(&mut menu);
    assert_eq!(check_picture(&retained), input[1]);
    assert_eq!(host.state().system.readers(), 1);
    desktop.owner.request_logout(key).unwrap();
    let end = Instant::now() + LIMIT;
    while desktop.owner.process_retained(key) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
        desktop.auth.tick();
        let visit = desktop.owner.visit_authenticated(
            65536,
            &mut desktop.auth.coordinator,
            desktop.wake.notifier(),
            Instant::now(),
        );
        for event in visit.processes.into_iter().flatten() {
            assert!(
                matches!(event, ComponentProcessEvent::ProcessRetired(_, Ok(()))),
                "{event:?}"
            );
        }
    }
    assert_eq!(host.state().system.readers(), 0);
    let mut failures = Vec::new();
    desktop.catalog.stop(&mut desktop.launches, &mut failures);
    assert!(failures.is_empty());
    let _ = std::fs::remove_dir_all(&desktop.root);
}
