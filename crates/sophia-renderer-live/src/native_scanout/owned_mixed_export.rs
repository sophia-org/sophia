impl<T> NativeGbmRenderedScanoutContext<T>
where
    T: AsFd,
{
    pub fn export_owned_mixed_frame_with_modifiers(
        &mut self,
        target: LiveGbmEglFrameTargetRecord,
        frame: &LiveOwnedMixedCompositionFrame,
        preferred_modifiers: &[u64],
    ) -> Result<NativeGbmOwnedScanoutBufferExportReport, LiveMixedCompositionError> {
        self.export_owned_mixed_frame(
            target,
            frame,
            LiveCompositionOutputRequest {
                preferred_modifiers,
                format: None,
            },
        )
    }

    pub fn export_owned_mixed_frame(
        &mut self,
        target: LiveGbmEglFrameTargetRecord,
        frame: &LiveOwnedMixedCompositionFrame,
        request: LiveCompositionOutputRequest<'_>,
    ) -> Result<NativeGbmOwnedScanoutBufferExportReport, LiveMixedCompositionError> {
        self.export_owned_mixed_frame_with_modifiers_and_frame_slot(
            target, frame, request, None, None, None,
        )
    }

    /// Export into a frame slot, optionally limiting the repaint to the damage
    /// the caller's history says the slot's buffer owes at each possible age.
    pub fn export_owned_mixed_frame_with_modifiers_in_frame_slot(
        &mut self,
        set: sophia_renderer_native_egl::NativeFrameTargetSetId,
        frame_slot: usize,
        target: LiveGbmEglFrameTargetRecord,
        frame: &LiveOwnedMixedCompositionFrame,
        preferred_modifiers: &[u64],
        repaint: Option<&sophia_renderer_native_egl::NativeCompositionRepaintTable>,
    ) -> Result<NativeGbmOwnedScanoutBufferExportReport, LiveMixedCompositionError> {
        self.export_owned_mixed_frame_in_frame_slot(
            set,
            frame_slot,
            target,
            frame,
            LiveCompositionOutputRequest {
                preferred_modifiers,
                format: None,
            },
            repaint,
        )
    }

    /// Read back the same composed target that supplies this scanout owner.
    /// Presentation and disclosure authority remain with the caller.
    pub fn export_owned_mixed_frame_with_snapshot_in_frame_slot(
        &mut self,
        set: sophia_renderer_native_egl::NativeFrameTargetSetId,
        frame_slot: usize,
        target: LiveGbmEglFrameTargetRecord,
        frame: &LiveOwnedMixedCompositionFrame,
        request: LiveCompositionOutputRequest<'_>,
        snapshot: &mut Option<sophia_renderer_native_egl::NativeCompositionSnapshot>,
        reservation: sophia_renderer_native_egl::SnapshotReservation,
    ) -> Result<NativeGbmOwnedScanoutBufferExportReport, LiveMixedCompositionError> {
        *snapshot = None;
        self.export_owned_mixed_frame_with_modifiers_and_frame_slot(
            target,
            frame,
            request,
            Some((set, frame_slot)),
            None,
            Some((snapshot, reservation)),
        )
    }

    pub fn export_owned_mixed_frame_in_frame_slot(
        &mut self,
        set: sophia_renderer_native_egl::NativeFrameTargetSetId,
        frame_slot: usize,
        target: LiveGbmEglFrameTargetRecord,
        frame: &LiveOwnedMixedCompositionFrame,
        request: LiveCompositionOutputRequest<'_>,
        repaint: Option<&sophia_renderer_native_egl::NativeCompositionRepaintTable>,
    ) -> Result<NativeGbmOwnedScanoutBufferExportReport, LiveMixedCompositionError> {
        self.export_owned_mixed_frame_with_modifiers_and_frame_slot(
            target,
            frame,
            request,
            Some((set, frame_slot)),
            repaint,
            None,
        )
    }

    fn export_owned_mixed_frame_with_modifiers_and_frame_slot(
        &mut self,
        target: LiveGbmEglFrameTargetRecord,
        frame: &LiveOwnedMixedCompositionFrame,
        request: LiveCompositionOutputRequest<'_>,
        frame_slot: Option<(sophia_renderer_native_egl::NativeFrameTargetSetId, usize)>,
        repaint: Option<&sophia_renderer_native_egl::NativeCompositionRepaintTable>,
        snapshot: Option<(
            &mut Option<sophia_renderer_native_egl::NativeCompositionSnapshot>,
            sophia_renderer_native_egl::SnapshotReservation,
        )>,
    ) -> Result<NativeGbmOwnedScanoutBufferExportReport, LiveMixedCompositionError> {
        if !request.is_valid() {
            return Err(LiveMixedCompositionError::InvalidOutput);
        }
        // Capture client DMA-BUFs before assembling the output frame. Retained
        // scene state below then refers only to compositor-owned images.
        for layer in &frame.layers {
            let LiveOwnedMixedCompositionLayer::DmaBuf {
                image_id, frame, ..
            } = layer
            else {
                continue;
            };
            let planes = std::array::from_fn(|index| {
                frame.planes[index].as_ref().map(|plane| {
                    sophia_renderer_native_egl::NativeDmaBufPlane {
                        fd: plane.fd.as_fd(),
                        offset: plane.offset,
                        stride: plane.stride,
                    }
                })
            });
            self.inner
                .capture_renderer_image(
                    sophia_renderer_native_egl::NativeRendererImageId::from_raw(image_id.raw()),
                    sophia_renderer_native_egl::NativeMultiPlaneDmaBufFrame {
                        width: frame.width,
                        height: frame.height,
                        format: frame.format,
                        modifier: frame.modifier,
                        plane_count: frame.plane_count,
                        planes,
                    },
                )
                .map_err(|detail| {
                    LiveMixedCompositionError::Renderer(
                        if self.inner.capture_source_refused(detail) {
                            LiveRendererScanoutBufferExportDetail::ClientImageRefused
                        } else {
                            reduced_native_owned_scanout_buffer_export_detail(detail)
                        },
                    )
                })?;
        }
        // Ordinary layers always survive. A revoked panel must not
        // start a new read through a previously queued frame.
        #[cfg_attr(
            not(any(
                feature = "experimental-shell-capture",
                feature = "experimental-panel-loan"
            )),
            allow(clippy::unnecessary_filter_map)
        )]
        let layers = frame
            .layers
            .iter()
            .filter_map(|layer| {
                Some(match layer {
                    #[cfg(all(
                        feature = "experimental-panel-loan",
                        target_os = "linux",
                        target_pointer_width = "64",
                        target_has_atomic = "64"
                    ))]
                    LiveOwnedMixedCompositionLayer::Panel { frame, placement } => {
                        if !frame.visible() {
                            return None;
                        }
                        LiveMixedCompositionLayer::Panel {
                            frame,
                            placement: *placement,
                        }
                    }
                    LiveOwnedMixedCompositionLayer::Cpu { buffer, placement } => {
                        LiveMixedCompositionLayer::Cpu {
                            buffer: LiveCpuBufferSourceRef {
                                pixel_version: buffer.pixel_version,
                                handle: buffer.handle,
                                size: buffer.size,
                                stride: buffer.stride,
                                format: buffer.format,
                                generation: buffer.generation,
                                bytes: buffer.bytes.as_slice(),
                            },
                            placement: *placement,
                        }
                    }
                    LiveOwnedMixedCompositionLayer::DmaBuf {
                        image_id,
                        placement,
                        ..
                    } => LiveMixedCompositionLayer::RendererImage {
                        image_id: *image_id,
                        placement: *placement,
                    },
                    LiveOwnedMixedCompositionLayer::RendererImage {
                        image_id,
                        placement,
                        ..
                    } => LiveMixedCompositionLayer::RendererImage {
                        image_id: *image_id,
                        placement: *placement,
                    },
                    LiveOwnedMixedCompositionLayer::Snapshot {
                        snapshot,
                        placement,
                    } => LiveMixedCompositionLayer::Snapshot {
                        snapshot,
                        placement: *placement,
                    },
                    #[cfg(feature = "experimental-shell-capture")]
                    LiveOwnedMixedCompositionLayer::ManagedCapture { lease, placement } => {
                        let image_id = self.inner.managed_shell_capture_image(lease)?;
                        LiveMixedCompositionLayer::RendererImage {
                            image_id: LiveRendererImageId::from_raw(image_id.raw()),
                            placement: *placement,
                        }
                    }
                    LiveOwnedMixedCompositionLayer::Solid { geometry, color } => {
                        LiveMixedCompositionLayer::Solid {
                            geometry: *geometry,
                            color: *color,
                        }
                    }
                })
            })
            .collect::<Vec<_>>();
        self.export_mixed_owned_scanout_buffer_with_modifiers_and_trace(
            target,
            &layers,
            request,
            frame.trace,
            frame_slot,
            repaint,
            snapshot,
        )
    }
}
