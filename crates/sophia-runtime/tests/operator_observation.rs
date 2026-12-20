//! Independent peers operate on a disposable projection with two surfaces.
//! The fixture supplies the policy effect. No live WM or scanout is involved.
use sophia_protocol::{ControlCatalog, ControlCommand, ControlOutcome, ControlOwner};
use sophia_runtime::{
    OperatorCommands, OperatorIdentity, OperatorPrincipal, OperatorProfile, inspection::*,
};
use std::{
    os::fd::OwnedFd,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[test]
#[ignore = "requires SOPHIA_OPERATOR_PEER naming a separately built SDK peer"]
fn independent_focus_and_observe() {
    let executable = std::path::PathBuf::from(std::env::var_os("SOPHIA_OPERATOR_PEER").unwrap());
    assert!(executable.is_absolute() && executable.is_file());
    let mut source = InspectionService::private().unwrap();
    source.fence(9, None).unwrap();
    let publisher = source.publisher();
    let rect = InspectionRect {
        x: 0,
        y: 0,
        width: 300,
        height: 200,
    };
    let surfaces = [1, 2].map(|index| InspectionSurface {
        id: InspectionSurfaceId {
            index,
            generation: 1,
        },
        state_generation: 1,
        output: Some(1),
        geometry: rect,
    });
    let mut scene = InspectionSnapshot {
        session_generation: 4,
        wm_epoch: 9,
        scene_generation: 1,
        selected_capabilities: 0,
        wire: InspectionWire::Files,
        state: InspectionState::Ready,
        outputs: vec![InspectionOutput {
            id: 1,
            generation: 1,
            geometry: rect,
            work_area: rect,
            focus: Some(surfaces[0].id),
        }],
        surfaces: surfaces.to_vec(),
    };
    assert!(matches!(
        publisher.publish(scene.clone(), None),
        Ok(PublishOutcome::Published { .. })
    ));
    let mut id = OperatorIdentity {
        principal: OperatorPrincipal::ConfinedAgent(std::num::NonZeroU64::MIN),
        generation: 1.try_into().unwrap(),
        profile: OperatorProfile::Isolated,
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    let observe = |identity| {
        let (_reader, stream) = source
            .operator_source()
            .unwrap()
            .issue(identity, deadline, None)
            .unwrap();
        let output = Command::new(&executable)
            .args(["-", "-", "operator-view"])
            .stdin(Stdio::from(OwnedFd::from(stream)))
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        decode_inspection_snapshot(&output.stdout).unwrap().snapshot
    };
    assert_eq!(observe(id), scene);
    id.generation = 2.try_into().unwrap();
    let action = ControlCommand {
        owner: ControlOwner::Policy,
        name: "focus next".into(),
    };
    let (commands, stream) = OperatorCommands::issue(
        id,
        deadline,
        ControlCatalog {
            generation: 7,
            commands: vec![action.clone()],
        },
    )
    .unwrap();
    let mut child = Command::new(&executable)
        .args(["-", "-", "operator"])
        .stdin(Stdio::from(OwnedFd::from(stream)))
        .spawn()
        .unwrap();
    let ticket = loop {
        if let Some(next) = commands.try_request() {
            break next;
        }
        assert!(Instant::now() < deadline && child.try_wait().unwrap().is_none());
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(ticket.command, action);
    while !ticket.claim() {
        assert!(!ticket.cancelled() && Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(ticket.commit_operator(7, || {
        scene.outputs[0].focus = Some(surfaces[1].id);
        scene.scene_generation += 1;
        ControlOutcome::Committed
    }));
    assert!(child.wait().unwrap().success());
    assert!(matches!(
        publisher.publish(scene.clone(), None),
        Ok(PublishOutcome::Published { .. })
    ));
    id.generation = 3.try_into().unwrap();
    assert_eq!(observe(id), scene);
}
