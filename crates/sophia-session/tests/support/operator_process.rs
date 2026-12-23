//! Extra transports for the disposable operator and signer checks.
#[cfg(feature = "operator-trial")]
pub(super) use super::operator_launch::bounded;
pub(super) use super::operator_launch::send_stream;
use super::operator_launch::{self, WAIT, check_time};
use crate::launch_authentication::{
    LaunchCoordinator, LaunchPolicy, Registration, WorkerAuthority,
};
use sophia_runtime::{ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainSpec};
use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::time::Instant;

pub(super) fn launch(
    launches: &mut LaunchCoordinator,
    policy: LaunchPolicy,
    domain: ProtectionDomainSpec,
    spec: ProcessLaunchSpec,
    offers: bool,
) -> io::Result<(
    Registration,
    ProcessSupervisor,
    WorkerAuthority,
    UnixStream,
    Option<UnixStream>,
)> {
    operator_launch::launch(launches, policy, domain, spec, offers, "/run/fixture")
}

pub(super) fn read<const N: usize>(wire: &mut UnixStream) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    wire.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub(super) fn read_proof(wire: &mut UnixStream) -> io::Result<Vec<u8>> {
    let len = u32::from_le_bytes(read(wire)?) as usize;
    if !(1..=sophia_factotum::operator::MAX_PROOF_BYTES).contains(&len) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut armor = vec![0; len];
    wire.read_exact(&mut armor)?;
    Ok(armor)
}

pub(super) fn wait_success(mut supervisor: ProcessSupervisor) -> io::Result<()> {
    let deadline = Instant::now() + WAIT;
    while supervisor.poll().map_err(io::Error::other)?.is_none() {
        check_time(deadline)?;
    }
    if !supervisor
        .exit_status()
        .is_some_and(|status| status.success())
    {
        return Err(io::Error::other("operator agent failed"));
    }
    Ok(())
}
