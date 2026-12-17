use super::super::super::content::reconnect_fixture::prepare_on;
use super::*;

#[test]
fn replacement_preserves_each_output_until_its_own_presentation() {
    let mut h = Harness::new();
    let heads = [
        output(),
        HeadlessOutput {
            id: OutputId::from_raw(2),
            ..output()
        },
    ];
    let outputs = [OUTPUT, ContentOutputId { id: 2, ..OUTPUT }];
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (launcher, launcher_peer) = wire::connect(&mut h.owner, 1);
    for extent in [1, 2, 3] {
        let (key, mut peer) = wire::connect(&mut h.owner, 0);
        h.owner
            .with_service(key, |_, t| {
                wire::allocate_outputs(t, &mut peer, extent, &outputs)
            })
            .unwrap();
        for (index, output) in outputs.into_iter().enumerate() {
            let pixels = wire::upload_sealed(
                &mut wire::Component(&mut h.owner, key),
                &mut peer,
                output,
                ContentResourceId {
                    id: output.id,
                    ..RESOURCE
                },
                1,
                1,
                &[1, 2, 3, 255],
            );
            let before = h.owner.work_area_bands();
            h.owner
                .with_service(key, |service, t| {
                    let ShellComponentService::Bar(bar) = service else {
                        panic!("panel")
                    };
                    let bundle = wire::candidate_on(t, &mut peer, output.id, output);
                    prepare_on(&mut bar.content, t, &mut h.backend, &heads, bundle);
                    wire::outcome(t, &mut peer, output.id, 1);
                })
                .unwrap();
            h.backend.simulate_submit(heads[index].id);
            assert_eq!(h.owner.work_area_bands(), before);
            if (extent, index) == (2, 1) {
                // The second peer disconnects with only its left frame presented.
                break;
            }
            h.backend.simulate_completion(heads[index].id);
            h.owner
                .with_service(key, |service, t| {
                    let ShellComponentService::Bar(bar) = service else {
                        panic!("panel")
                    };
                    assert!(bar.observe_presentation(t, h.backend.runtime()).unwrap());
                    wire::outcome(t, &mut peer, output.id, 2);
                })
                .unwrap();
            let bands = h.owner.work_area_bands();
            let observed: Vec<_> = bands.iter().map(|b| (b.span.start, b.depth)).collect();
            let expected = match (extent, index) {
                (1, 0) => vec![(0, 1)],
                (1, 1) => vec![(0, 1), (64, 1)],
                (2, 0) => vec![(0, 2), (64, 1)],
                (3, 0) => vec![(0, 3), (64, 1)],
                (3, 1) => vec![(0, 3), (64, 3)],
                _ => unreachable!(),
            };
            assert_eq!(observed, expected);
            drop(pixels);
        }
        h.owner.stop(key).unwrap();
        drop(peer);
        assert_eq!(
            h.owner
                .settle_revocations(Some(h.backend.runtime_mut()))
                .unwrap(),
            1
        );
        assert!(h.backend.claims().is_empty());
        if extent == 2 {
            let before = h.owner.work_area_bands();
            h.backend.simulate_completion(heads[1].id);
            assert_eq!(h.owner.work_area_bands(), before);
            assert!(h.owner.with_service(key, |_, _| ()).is_err());
            let projections = h.backend.runtime().input_projections();
            assert_eq!(projections.len(), 2);
            for head in projections {
                let target = head.content[0].targets[0].clone();
                assert_eq!(
                    component_service::issue_component_activation(
                        &mut h.owner,
                        target,
                        h.backend.runtime(),
                        &mut h.catalog
                    )
                    .unwrap(),
                    None
                );
            }
        }
        h.owner.with_service(launcher, |_, _| ()).unwrap();
    }
    // Removing the left head moves the surviving reservation to the root origin.
    assert_eq!(h.owner.work_area_bands().len(), 2);
    h.service_on(&heads[1..]);
    let bands = h.owner.work_area_bands();
    assert_eq!(bands.len(), 1);
    assert_eq!((bands[0].span.start, bands[0].depth), (0, 3));
    // The removed head's old claim must not reappear when it returns.
    h.service();
    assert!(h.owner.work_area_bands().is_empty());
    h.owner.request_shutdown().unwrap();
    h.owner
        .settle_revocations(Some(h.backend.runtime_mut()))
        .unwrap();
    drop(launcher_peer);
    h.backend.teardown();
    let backend = std::mem::replace(&mut h.backend, SessionContentFixture::new(&heads).unwrap());
    let (settled, accounting) = h
        .owner
        .finish_after_backend_drop(backend)
        .unwrap_or_else(|_| panic!("final fixture owner transfer"));
    assert_eq!(settled, 1);
    assert!(accounting.quiescent());
}
