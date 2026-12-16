impl LiveProductionNativeScanout {
        /// Close the arrival window between the ordinary card drain and fence
        /// observation before irreversibly changing this head's serial basis.
        fn complete_signaled_fence(
            &mut self,
            index: usize,
        ) -> Result<(crate::LivePageFlipCallback, LiveProductionKmsCompletionSource), Box<dyn std::error::Error>> {
            if self.heads[index].needs_fence_recheck() {
                self.poll_group_callbacks(self.heads[index].group)?;
            }
            Ok(self.heads[index].take_signaled_fence_completion())
        }

        pub fn poll_group_callbacks(
            &mut self,
            group: usize,
        ) -> Result<(), Box<dyn std::error::Error>> {
            let callback_capacity = self
                .heads
                .iter()
                .filter(|head| head.enabled && head.group == group)
                .count()
                .max(1);
            let report = {
                let owner = &mut self.groups[group];
                owner.callbacks.clear();
                owner.timestamps.clear();
                owner.session.collect_native_page_flip_events(
                    &mut owner.callbacks,
                    &mut owner.timestamps,
                    callback_capacity,
                    callback_capacity,
                )
            };
            if report.read_loop.status == crate::LibdrmNativeReadLoopStatus::ReadFailed {
                return Err("native card page-flip read failed".into());
            }
            let mut callbacks = std::mem::take(&mut self.groups[group].callbacks);
            let mut timestamps = std::mem::take(&mut self.groups[group].timestamps);
            let route_result = (|| -> Result<(), Box<dyn std::error::Error>> {
                for timestamp in &mut timestamps {
                    let head = self
                        .heads
                        .iter()
                        .find(|head| {
                            head.group == group && head.enabled && head.head == timestamp.head
                        })
                        .ok_or("native timestamp referenced an inactive or unknown head")?;
                    // The libdrm route was created at discovery time. Dynamic
                    // regrouping changes only the logical output, so normalize
                    // that policy identity through the current opaque head.
                    timestamp.output = head.output.id;
                    // Only queried, monotonic clocks may accept raw flip
                    // observations. No extra ioctl on ordinary frame service,
                    // no synthetic out-fence/normalized serial used as MSC.
                    let clock = if self.output_topology_preparation.is_none()
                        && self.present_clock_monotonic.get(&group) == Some(&true)
                        && let Some(sequence) = timestamp.kernel_sequence
                    {
                        self.present_clocks.observe_submitted_page_flip(
                            crate::LiveNativePresentClockKey {
                                head: head.head,
                                target_generation: head.target_generation,
                                card_group: group,
                                crtc_id: head.selection.crtc_id(),
                            },
                            head.submitted_clock_source,
                            sequence,
                            timestamp.ust_usec,
                            crate::LiveNativePresentClockEventSupport {
                                monotonic: self.present_clock_monotonic.get(&group) == Some(&true),
                                crtc_id: self.present_clock_crtc_events.get(&group) == Some(&true),
                            },
                        )
                    } else { None };
                    self.kernel_page_flip_ust.insert(
                        (timestamp.output, timestamp.head, timestamp.frame_serial),
                        (timestamp.ust_usec, clock),
                    );
                }
                for callback in &mut callbacks {
                    // By head, not by output. Two heads of a mirror group share
                    // an output, so only the head identifies the physical owner.
                    let Some(head_index) = self.heads.iter().position(|head| {
                        head.group == group && head.enabled && head.head == callback.head
                    }) else {
                        return Err(format!(
                            "native callback referenced an unknown head: head={} output={}",
                            callback.head.raw(),
                            callback.output.raw(),
                        )
                        .into());
                    };
                    callback.output = self.heads[head_index].output.id;
                    let queued = self.heads[head_index]
                        .queue_page_flip_callback(*callback)
                        .map_err(|error| {
                            self.callback_queue_saturated =
                                self.callback_queue_saturated.saturating_add(1);
                            format!(
                                "{error}: head={} output={}",
                                callback.head.raw(),
                                callback.output.raw()
                            )
                        })?;
                    if !queued {
                        self.kernel_page_flip_ust.remove(&(
                            callback.output,
                            callback.head,
                            callback.frame_serial,
                        ));
                        continue;
                    }
                }
                Ok(())
            })();
            callbacks.clear();
            timestamps.clear();
            self.groups[group].callbacks = callbacks;
            self.groups[group].timestamps = timestamps;
            route_result
        }

        /// Poll every DRM card before any output retirement or watchdog check.
        pub fn pump_native_completions(&mut self) -> Result<(), Box<dyn std::error::Error>> {
            self.poll_cursor_fences()?;
            for group in 0..self.groups.len() {
                self.poll_group_callbacks(group)?;
            }
            Ok(())
        }
}

impl LiveProductionNativeScanout {
    /// Stable UST order for the logical retirements collected in this pump.
    /// A mirror's primary grants permission; sibling samples travel with that
    /// cohort but cannot move the permission to another head's timestamp.
    /// No watermark or ordering claim about events still unread on another fd.
    pub(crate) fn collected_retirement_outputs(&self) -> Vec<OutputId> {
        order_collected_retirements(self.heads.iter().filter_map(|head| {
            let callback = head.pending_callback?;
            let (ust, _) = self.kernel_page_flip_ust.get(
                &(callback.output, callback.head, callback.frame_serial))?;
            let primary = self.output_lifecycles.get(&callback.output)
                .is_none_or(|group| group.primary_head() == callback.head);
            Some((callback.output, primary, *ust))
        }))
    }

    fn pending_head_retirement_ust(&self, index: usize) -> Option<u64> {
        let callback = self.heads[index].pending_callback?;
        self.kernel_page_flip_ust.get(&(callback.output, callback.head, callback.frame_serial))
            .map(|(ust, _)| *ust)
    }
}

fn order_collected_retirements(events: impl Iterator<Item = (OutputId, bool, u64)>) -> Vec<OutputId> {
    let mut outputs = BTreeMap::<OutputId, (bool, u64)>::new();
    for (output, primary, ust) in events {
        let entry = outputs.entry(output).or_insert((primary, ust));
        if primary || (!entry.0 && ust < entry.1) { *entry = (primary, ust); }
    }
    let mut outputs = outputs.into_iter().map(|(output, (_, ust))| (output, ust)).collect::<Vec<_>>();
    // Ties retain the pre-existing output-id service order.
    outputs.sort_by_key(|(_, ust)| *ust);
    outputs.into_iter().map(|(output, _)| output).collect()
}
