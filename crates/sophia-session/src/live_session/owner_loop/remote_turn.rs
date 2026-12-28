// Physical input, lock transitions and WM revocation all precede this turn.
if let Some(remote) = &mut scripting.remote {
    if let (Some(runtime), Some(native)) = (runtime.as_mut(), native_scanout.as_mut()) {
        let turn = (|| {
            let wm = wm_session.as_ref()?;
            let policy = wm.public.as_ref()?;
            if logout_requested || config.lock_provider.is_some()
                || !scripting.signature.is_some_and(|signature| signature.ready)
                || policy.reducer.presentation_publication().is_some()
                || (!remote.armed() && application_route_leases.leases().next().is_some())
            {
                return None;
            }
            let topology = output_topology_owner.settled_coverage_epoch(
                wm.output_authority_topology_epoch(),
                pending_hardware_output_publication.is_some(),
                wm.output_candidate_active(),
            )?.try_into().ok()?;
            let owner = native.retirement_owner_identity().try_into().ok()?;
            // Somebody far away cannot see a monitor the proof does not speak for.
            let proof = runtime.session_lock_coverage(native).filter(|_| runtime.silent_uncovered() == 0);
            let cover = proof.map(|presented|
                crate::operator::remote::Cover { topology, owner, presented });
            Some(remote_login::Turn {
                lock: &session_lock, catalog: &scripting.catalog, topology, owner, cover, seat,
                applied_epoch: input_sender.applied_control_epoch(),
                routes: &layout.client_routes, focus: &focus,
            })
        })();
        remote.turn(&mut NativeOperatorDisplay { runtime, native, scene }, turn);
    } else if !remote.waiting() {
        remote.stop();
    }
}
