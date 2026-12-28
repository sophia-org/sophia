// A silent monitor holds the rollback up. The published topology is restored
// everywhere but on the cards. There the next native owner sets it up, without
// the monitors that still owe a picture.
{
    restore_frontend_output_topology(&execution, &mut output_topology_owner, frontend_service_sender)?;
    if scene.reconfigure_output_descriptors(&outputs)? {
        let committed = runtime
            .as_ref()
            .map(|runtime| runtime.committed_surfaces().to_vec())
            .unwrap_or_default();
        scene.compose(&committed, None, pointer.position())?;
    }
    let _ = wm.update_output_work_areas_at(&layout, &outputs, &output_bounds, output)?;
    output_topology_owner.cancel_policy_change()?;
    // The window manager hears once that its change failed.
    wm.observe_output_topology_rollback_failed(transaction)?;
    if output_peer_loss_proof.holds(transaction) {
        output_peer_loss_proof.fail(transaction);
    }
    output_readback_proof.settled(transaction);
    retain_execution = false;
    output_recovery = output_replacement::OutputRecovery::default();
    output_topology_owner.rebuild_owed = Some("silent_monitor");
    tracing::warn!(
        "sophia_live_output_authority schema=2 status=rollback_abandoned transaction={} reason={reason:?} published=false",
        transaction.raw(),
    );
}
