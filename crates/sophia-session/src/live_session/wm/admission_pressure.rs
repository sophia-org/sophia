impl PersistentLiveLayout {
    /// Fold a waiting window's previous draw into its next one (t407).
    ///
    /// A client may draw any number of times before its window is shown. Each
    /// draw patches the one before, and admission only ever releases their
    /// sum, so the queue keeps that sum as one replacement: a window then
    /// costs its buffer, not an entry per draw. A group that carries a Present
    /// is never folded, because each one owes its client a completion.
    fn fold_backing_predecessor(&mut self, group: &mut LiveAdmissionAuthorityGroup) {
        let Some((surface, handle)) = group.backing_draw() else {
            return;
        };
        let Some(position) = self
            .pre_admission_groups
            .iter()
            .rposition(|queued| queued.contains_surface(surface))
        else {
            return;
        };
        let previous = &self.pre_admission_groups[position];
        if previous.backing_draw() != Some((surface, handle))
            || !matches!(
                previous.cpu_buffer_updates.as_slice(),
                [sophia_protocol::AuthorityCpuBufferUpdate::Replace(_)]
            )
        {
            return;
        }
        let (old, new) = (&previous.transactions[0], &group.transactions[0]);
        // Only the draw may differ: a new size or placement is a new frame.
        if (SurfaceTransaction {
            transaction: new.transaction,
            damage: new.damage.clone(),
            previous_committed_generation: new.previous_committed_generation,
            ..old.clone()
        }) != *new
        {
            return;
        }
        let old_key = old.key();
        // A pending layout releases the group it staged by transaction, so
        // that group keeps its identity and the draw is folded onto a copy.
        let staged = self.pending.as_ref().is_some_and(|pending| {
            pending
                .staged_transactions
                .get(&surface)
                .is_some_and(|staged| staged.transaction == previous.transaction)
        });
        let mut absorbed = if staged {
            None
        } else {
            self.pre_admission_groups.remove(position)
        };
        let base = match absorbed.as_mut() {
            // Taken, not cloned, so the patch below writes in place.
            Some(previous) => std::mem::take(&mut previous.cpu_buffer_updates),
            None => self.pre_admission_groups[position]
                .cpu_buffer_updates
                .clone(),
        };
        let mut buffers = BTreeMap::new();
        for update in base {
            update
                .apply_to(&mut buffers)
                .expect("a replacement has no base to mismatch");
        }
        let applied = group
            .cpu_buffer_updates
            .iter()
            .try_for_each(|update| update.apply_to(&mut buffers));
        let merged = sophia_protocol::AuthorityCpuBufferUpdate::Replace(
            buffers
                .remove(&handle)
                .expect("the replacement base was just inserted"),
        );
        if applied.is_err() {
            // Leave both as they arrived; the renderer reports a bad patch.
            // A prefix of the draw may already be in the base, and applying
            // the same pixels again when both are released changes nothing.
            if let Some(mut previous) = absorbed {
                previous.cpu_buffer_updates = vec![merged];
                self.pre_admission_groups.insert(position, previous);
            }
            return;
        }
        group.cpu_buffer_updates = vec![merged];
        let Some(previous) = absorbed else {
            return;
        };
        // One rectangle covering both draws, so the list cannot grow.
        let damage = &mut group.transactions[0].damage;
        damage.extend(&previous.transactions[0].damage);
        if let Some(bounds) = damage.rects.iter().copied().reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Rect {
                x,
                y,
                width: (a.x + a.width).max(b.x + b.width) - x,
                height: (a.y + a.height).max(b.y + b.height) - y,
            }
        }) {
            *damage = Region::single(bounds);
        }
        // The absorbed draw may be the candidate admission selected; the
        // group that now holds its pixels takes its place.
        if let Some(selected) = self.layout_epochs.safe_observation(surface)
            && selected.candidate == Some(old_key)
        {
            self.layout_epochs.record_safe_observation(
                group.transactions[0].key(),
                selected.extent,
                selected.evidence,
            );
        }
    }
}
