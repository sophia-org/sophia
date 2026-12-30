//! An inherited stream replaces only the named accept in the Darwin probe.
use super::super::{
    ShellComponentTransport, ShellContentAdmissionPolicy, ShellTransportError,
    negotiation_service::Stage,
};
use crate::{
    ContentEpochRegistry, ContentStoreProfile, authenticated_files::FileAuthenticationFactory,
};
use sophia_9p::Errno;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

impl ShellComponentTransport {
    /// The supervisor owns both ends until spawn. No named peer or image channel
    /// is admitted. The export still requires a live authenticated attach.
    pub fn begin_private_launcher_probe(
        &mut self,
        epochs: &ContentEpochRegistry,
        epoch: u64,
        stream: UnixStream,
    ) -> Result<(), ShellTransportError> {
        if !self.authentication_required
            || self.authentication.is_none()
            || self.image_config.is_some()
            || epochs.profile(self.store_grant) != Some(ContentStoreProfile::NativeLauncher)
        {
            return Err(ShellTransportError::WrongContentGrant);
        }
        stream
            .set_nonblocking(true)
            .map_err(|error| ShellTransportError::Io(error.to_string()))?;
        let timeout = Duration::from_secs(5);
        self.begin_file_negotiation(
            epochs,
            epoch,
            timeout,
            ShellContentAdmissionPolicy::Granted {
                discrete_input: true,
            },
        )?;
        let pending = self.negotiation.as_mut().expect("started handshake");
        pending.stage = Stage::Accepted(stream);
        pending.deadline = Instant::now() + timeout;
        Ok(())
    }

    /// Read receipt and current custody on the actual negotiated connection.
    pub fn private_launcher_receipt(
        &mut self,
    ) -> Result<Option<sophia_protocol::ClientAdmissionContext>, Errno> {
        let wire = self.wire.as_mut().ok_or(Errno::ESTALE)?;
        let context = wire
            .server
            .export_mut()
            .check_side_channel(wire.connection, Instant::now())?;
        Ok((wire.export().journal().records() == 0).then_some(context))
    }

    pub fn check_retired_launcher(&self, old: &mut dyn FileAuthenticationFactory) {
        let wire = self.wire.as_ref().expect("replacement connected");
        assert!(matches!(
            old.create(wire.connection, Instant::now(), wire.server.wake()),
            Err(Errno::ESTALE)
        ));
    }
}
