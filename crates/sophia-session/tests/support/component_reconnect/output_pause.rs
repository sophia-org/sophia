//! Supply the negotiated placement, as in one_output. The private endpoints,
//! attempt phases, pause, polling and role admission are Session's own.
use super::*;

pub(super) fn select(h: &mut Harness, key: ComponentConnectionKey) {
    h.owner
        .with_service(key, |service, _| {
            let ShellComponentService::Bar(bar) = service else {
                panic!("expected bar");
            };
            #[cfg(feature = "experimental-output-bindings")]
            {
                bar.content.each_output = true;
            }
            #[cfg(not(feature = "experimental-output-bindings"))]
            {
                bar.placement = super::super::super::panel_service::Placement::On(output().id);
            }
        })
        .unwrap();
}

#[test]
fn topology_pause_keeps_the_selected_bar_and_stops_a_pending_launcher() {
    let mut h = Harness::new();
    let (key, _bar) = wire::connect(&mut h.owner, 0);
    let (neighbor, _menu) = wire::connect(&mut h.owner, 1);
    // An opening still waiting to be sent belongs to the old layout.
    h.owner
        .with_service(neighbor, |service, _| {
            let ShellComponentService::Launcher { content, .. } = service else {
                panic!()
            };
            assert!(content.request_open(output().id, 1));
        })
        .unwrap();
    select(&mut h, key);
    for _ in 0..2 {
        h.owner.pause_presentation(true).unwrap();
        assert_eq!(h.owner.output_pause, Some(key));
        assert_eq!(
            h.owner.processes.phase(key).unwrap(),
            ComponentConnectionPhase::Connected
        );
        assert!(
            h.owner
                .connected_roles()
                .into_iter()
                .flatten()
                .next()
                .is_none()
        );
        assert!(h.owner.with_service(key, |_, _| ()).is_err());
        h.service_in(&[output()], ComponentPresentation::Unavailable);
    }
    h.owner.set_presentation_available(true).unwrap();
    assert!(h.owner.output_pause.is_none());
    assert!(h.owner.with_service(neighbor, |_, _| ()).is_err());
    assert_eq!(
        h.owner.with_service(key, |_, t| t.content_grant()).unwrap(),
        Some(key.grant)
    );
}

#[test]
fn seat_loss_or_shutdown_during_a_rebuild_stops_the_retained_bar() {
    for shutdown in [false, true] {
        let mut h = Harness::new();
        let (key, _bar) = wire::connect(&mut h.owner, 0);
        select(&mut h, key);
        h.owner.pause_presentation(true).unwrap();
        if shutdown {
            h.owner.request_shutdown().unwrap();
        } else {
            h.owner.pause_presentation(false).unwrap();
        }
        assert_ne!(
            h.owner.processes.phase(key).ok(),
            Some(ComponentConnectionPhase::Connected)
        );
        h.owner.set_presentation_available(true).unwrap();
        assert!(h.owner.with_service(key, |_, _| ()).is_err());
    }
}

#[cfg(feature = "experimental-output-bindings")]
#[test]
fn a_quiet_launcher_keeps_its_source_across_rebuilds_but_not_seat_loss_or_shutdown() {
    for shutdown in [false, true] {
        let mut h = Harness::new();
        let (bar, _panel) = wire::connect(&mut h.owner, 0);
        select(&mut h, bar);
        let (key, _menu) = wire::connect(&mut h.owner, 1);
        for _ in 0..5 {
            h.owner.pause_presentation(true).unwrap();
            assert!(h.owner.with_service(key, |_, _| ()).is_err());
            h.service_in(&[output()], ComponentPresentation::Unavailable);
            h.owner.pause_presentation(true).unwrap();
            h.owner.set_presentation_available(true).unwrap();
            assert_eq!(
                h.owner.with_service(key, |_, t| t.content_grant()).unwrap(),
                Some(key.grant)
            );
        }
        h.owner.pause_presentation(true).unwrap();
        if shutdown {
            h.owner.request_shutdown().unwrap();
        } else {
            h.owner.pause_presentation(false).unwrap();
        }
        assert_ne!(
            h.owner.processes.phase(key).ok(),
            Some(ComponentConnectionPhase::Connected)
        );
        h.owner.set_presentation_available(true).unwrap();
        assert!(h.owner.with_service(key, |_, _| ()).is_err());
    }
}

#[test]
fn topology_pause_revokes_a_presented_launcher_with_focus() {
    let mut h = Harness::new();
    let (bar, _panel) = wire::connect(&mut h.owner, 0);
    select(&mut h, bar);
    let (key, _peer, binding) = coordination::present_launcher(&mut h, &[output()]);
    assert_eq!(key.grant, binding.grant);
    h.owner.pause_presentation(true).unwrap();
    assert_ne!(
        h.owner.processes.phase(key).ok(),
        Some(ComponentConnectionPhase::Connected)
    );
    h.owner.set_presentation_available(true).unwrap();
    assert!(h.owner.with_service(key, |_, _| ()).is_err());
}

#[test]
fn ordinary_bar_still_stops_on_a_topology_pause() {
    let mut h = Harness::new();
    let (key, _bar) = wire::connect(&mut h.owner, 0);
    h.owner.pause_presentation(true).unwrap();
    assert!(h.owner.output_pause.is_none());
    h.owner.set_presentation_available(true).unwrap();
    assert!(h.owner.with_service(key, |_, _| ()).is_err());
}

#[test]
fn lock_during_pause_covers_the_retained_picture_without_replaying_input() {
    let mut h = Harness::new();
    let (key, mut peer, _lease) = h.connect(0);
    h.candidate(key, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    h.complete(key, &mut peer, 1);
    let before = h.backend.runtime().input_projections()[0].content[0].targets[0].clone();
    let issue_old = |h: &mut Harness| {
        component_service::issue_component_activation(
            &mut h.owner,
            before.clone(),
            h.backend.runtime(),
            &mut h.catalog,
        )
        .unwrap()
    };
    select(&mut h, key);
    h.owner.pause_presentation(true).unwrap();
    assert_eq!(issue_old(&mut h), None);
    h.owner.interrupt_paused_bar(8).unwrap();
    h.backend.queue_lock(Some(lock::lock_cover()));
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    h.owner.set_presentation_available(true).unwrap();
    assert!(
        h.backend.runtime().input_projections()[0]
            .content
            .is_empty()
    );
    assert_eq!(issue_old(&mut h), None);
    h.backend.queue_lock(None);
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    assert_eq!(issue_old(&mut h), None);
    let after = &h.backend.runtime().input_projections()[0].content[0].targets[0];
    assert_eq!(after.grant, key.grant);
    assert_eq!(after.presentation_epoch, before.presentation_epoch);
    assert!(!sophia_engine::content_target_continues(&before, after));
}
