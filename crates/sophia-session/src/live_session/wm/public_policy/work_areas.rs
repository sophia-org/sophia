impl LiveWmSession {
    /// A key or a button went down on the unlocked desktop. From here on the
    /// person's choice of monitor counts, not the one before the outage.
    fn desktop_used(&mut self) {
        if let Some(public) = self.public.as_mut() {
            public.active_connectors_away = None;
        }
    }

    fn update_public_work_areas_at(
        &mut self,
        layout: &PersistentLiveLayout,
        outputs: &[sophia_engine::HeadlessOutput],
        full_bounds: &[(sophia_protocol::OutputId, Rect)],
        primary: sophia_engine::HeadlessOutput,
        policy: Option<&output_realization::OutputPolicyLayout>,
    ) -> Result<LiveWmRequestAdmission, Box<dyn std::error::Error>> {
        let Some(root) = crate::live_session::wm_root_bounds(full_bounds) else {
            return Err("public WM output topology has no valid root bounds".into());
        };
        let reduced = sophia_engine::reduce_output_work_areas(
            root,
            full_bounds.iter().copied(),
            &layout.active_output_reservations(),
            &self.shell_reservation_bands,
        );
        let chrome_style = self.candidate_chrome_style();
        let public = self.public.as_mut().expect("public WM state is present");
        let next_live = outputs
            .iter()
            .map(|output| output.id)
            .collect::<BTreeSet<_>>();
        let mut next_generations = public.output_generations.clone();
        let mut generation_live = public.live_output_ids.clone();
        observe_public_output_generations(&mut next_generations, &mut generation_live, outputs)?;
        if generation_live != next_live {
            return Err("public WM output-generation projection is incomplete".into());
        }
        let effective_capabilities = public
            .output_policy_capabilities
            .as_deref()
            .unwrap_or(&public.output_capabilities);
        let mut active_away = public.active_connectors_away.clone();
        let next_active = if let Some(policy) = policy {
            // The number may have moved; the connector names the monitor.
            let find = |wanted: &BTreeSet<String>| {
                policy
                    .capabilities
                    .iter()
                    .find(|cap| {
                        next_live.contains(&cap.output()) && wanted.contains(cap.connector_key())
                    })
                    .map(|cap| cap.output())
            };
            let returned = active_away.as_ref().and_then(find);
            if returned.is_some() {
                active_away = None;
            }
            returned.unwrap_or_else(|| {
                let active = effective_capabilities
                    .iter()
                    .filter(|cap| cap.output() == public.active_output)
                    .map(|cap| cap.connector_key().to_owned())
                    .collect::<BTreeSet<_>>();
                find(&active).unwrap_or_else(|| {
                    if !active.is_empty() {
                        active_away.get_or_insert(active);
                    }
                    primary.id
                })
            })
        } else if next_live.contains(&public.active_output) {
            public.active_output
        } else {
            primary.id
        };

        let next_bounds = full_bounds.iter().copied().collect::<BTreeMap<_, _>>();
        let mut next_work_areas = BTreeMap::new();
        for area in reduced {
            let work = area
                .work
                .ok_or("live WM output work-area reduction rejected an output")?;
            next_work_areas.insert(area.output, work);
        }
        let mut policy_changed = false;
        let mut replaced_outputs = BTreeSet::new();
        if let Some(policy) = policy {
            let current = effective_capabilities;
            let mut assigned = BTreeSet::new();
            for output in &next_live {
                let before =
                    resolve_output_policy_key(*output, &public.output_policy_keys, current)?;
                let after = resolve_output_policy_key(*output, &policy.keys, &policy.capabilities)?;
                if after.is_some_and(|key| !assigned.insert(key)) {
                    return Err("replacement policy key belongs to multiple logical outputs".into());
                }
                let connectors = |caps: &[sophia_backend_live::LibdrmNativeOutputCapability]| {
                    caps.iter()
                        .filter(|cap| cap.output() == *output)
                        .map(|cap| cap.connector_key().to_owned())
                        .collect::<BTreeSet<_>>()
                };
                let (old, new) = (connectors(current), connectors(&policy.capabilities));
                if before != after || old != new {
                    policy_changed = true;
                    // A mirror that lost one of its monitors is still the same.
                    if before != after || old.is_disjoint(&new) {
                        replaced_outputs.insert(*output);
                    }
                    if public.live_output_ids.contains(output) {
                        let generation = next_generations
                            .get_mut(output)
                            .ok_or("replacement lost an output generation")?;
                        *generation = generation
                            .checked_add(1)
                            .ok_or("replacement output generation exhausted")?;
                    }
                }
            }
        }
        let changed = policy_changed
            || public.outputs != outputs
            || public.live_output_ids != next_live
            || public.output_bounds != next_bounds
            || public.work_areas != next_work_areas
            || public.active_output != next_active;
        if !changed {
            return Ok(LiveWmRequestAdmission::Duplicate);
        }
        let mut affected_outputs = next_live.iter().copied().collect::<Vec<_>>();
        if let Some(index) = affected_outputs
            .iter()
            .position(|output| *output == primary.id)
        {
            affected_outputs.swap(0, index);
        }
        let cause = LivePublicPolicyCause {
            source: LiveWmProposalSource::Relayout,
            cause: sophia_protocol::PolicyRequestCause::SceneChanged,
            affected_outputs,
        };
        let mut next_queue = public.queue.clone();
        next_queue.retain_mut(|pending| {
            use sophia_protocol::{PolicyInteractionPhase as Phase, PolicyRequestCause};
            let PolicyRequestCause::Interaction { phase, .. } = &mut pending.cause else {
                return true;
            };
            // Pointer interactions name the placement output last, after any focus hint.
            if pending.affected_outputs.last().is_some_and(|id| {
                public.output_bounds.get(id) == next_bounds.get(id)
                    && public.output_generations.get(id) == next_generations.get(id)
            }) {
                return true;
            }
            // Policy may already have seen Begin. End the gesture without applying its geometry.
            match phase {
                Phase::Begin | Phase::Update => false,
                Phase::End | Phase::Cancel => {
                    *phase = Phase::Cancel;
                    true
                }
            }
        });
        let admission = enqueue_public_policy_cause(
            &mut next_queue,
            public.in_flight_source,
            public.in_flight_request.is_some(),
            cause,
        );
        if admission == LiveWmRequestAdmission::RejectedCapacity {
            return Ok(admission);
        }
        if admission == LiveWmRequestAdmission::Duplicate {
            // A queued relayout still names the previous live set. Dropping the
            // replacement would leave a cause pointing at an output that no
            // longer exists, and issuing that cause fails the session. Merge
            // instead, the same way owner-observed dirty outputs fold in.
            let mut dirty = next_live.iter().copied().collect::<BTreeSet<_>>();
            materialize_public_dirty_cause(&mut next_queue, &mut dirty, public.in_flight_source);
        }
        public.outputs = outputs.to_vec();
        if let Some(policy) = policy {
            public.output_policy_keys = policy.keys.clone();
            public.output_policy_capabilities = Some(policy.capabilities.clone());
        }
        public.output_generations = next_generations;
        public.live_output_ids = next_live;
        public.output_bounds = next_bounds;
        for (output, work) in &next_work_areas {
            if public.work_areas.get(output) != Some(work) {
                crate::session_println!(
                    "sophia_live_work_area schema=1 output={} x={} y={} width={} height={} app_reservations={} shell_reservations={}",
                    output.raw(),
                    work.x,
                    work.y,
                    work.width,
                    work.height,
                    layout.active_output_reservations().len(),
                    self.shell_reservation_bands.len(),
                );
            }
        }
        public.work_areas = next_work_areas;
        public.active_output = next_active;
        public.active_connectors_away = active_away;
        public.queue = next_queue;
        // Advance the reducer scene at the owner-observation boundary, before
        // a replacement request is issued. An in-flight response derived from
        // the retired output set is stale as soon as the owner accepts the new
        // topology; waiting until the next cycle would leave a click-through
        // window in which that response could still stage.
        public.replaced_outputs = replaced_outputs;
        let scene = public.snapshot(layout, chrome_style);
        public.replaced_outputs.clear();
        let scene = scene?;
        if scene.generation > public.reducer.scene().generation {
            public.reducer.observe_scene(scene)?;
        }
        Ok(admission)
    }
}
