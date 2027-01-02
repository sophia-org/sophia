#[derive(Debug)]
pub struct NativeGbmRendererWorkerScanoutLease {
    #[cfg(feature = "experimental-panel-overlay-flip")]
    pub(crate) panel: Option<crate::drm::panel_flip::PanelBuffers>,
    pub(super) capture: Option<super::LiveNativeFrameCapture>,
    descriptor: LiveRendererScanoutBufferDescriptor,
    correlation: LiveRendererFrameCorrelation,
    output: LiveRendererWorkerOutputKey,
    lease_id: LiveRendererWorkerLeaseId,
    slot_token: LiveRendererFrameSlotToken,
    command_sender: CommandSender,
    release_enqueue_failures: Arc<AtomicUsize>,
    /// Only for an output whose card did not draw the frame.
    files: Option<WorkerFrameFiles>,
}

impl NativeGbmRendererWorkerScanoutLease {
    pub(crate) fn capture_for(
        &self,
        expected: super::LiveNativeFrameIdentity,
    ) -> Option<super::LiveNativeFrameCapture> {
        let capture = self.capture.as_ref()?;
        (self.correlation.native == Some(expected) && capture.identity() == expected)
            .then(|| capture.clone())
    }
    pub const fn correlation(&self) -> LiveRendererFrameCorrelation {
        self.correlation
    }

    pub const fn descriptor(&self) -> LiveRendererScanoutBufferDescriptor {
        self.descriptor
    }

    pub const fn lease_id(&self) -> LiveRendererWorkerLeaseId {
        self.lease_id
    }

    pub const fn slot_token(&self) -> LiveRendererFrameSlotToken {
        self.slot_token
    }

    /// None on the card that drew the frame: it uses the GEM handle, and must
    /// not import its own buffer.
    pub fn export_scanout_dma_buf_fds(
        &self,
    ) -> io::Result<Option<(u8, [Option<std::os::fd::OwnedFd>; 4])>> {
        self.files
            .as_ref()
            .map(WorkerFrameFiles::duplicate)
            .transpose()
    }
}

impl Drop for NativeGbmRendererWorkerScanoutLease {
    fn drop(&mut self) {
        if self
            .command_sender
            .try_send(WorkerCommand::Release {
                output: self.output,
                lease_id: self.lease_id,
                slot_token: self.slot_token,
            })
            .is_err()
        {
            self.release_enqueue_failures
                .fetch_add(1, Ordering::Relaxed);
        }
    }
}
