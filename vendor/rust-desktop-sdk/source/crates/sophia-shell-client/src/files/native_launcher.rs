//! Launcher admission at r7 or r9 ISB. The role and exact mask are required.
use super::FileWire;
use crate::{ShellClientError, ShellClientOptions};
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::*;

const NATIVE_CAPS: u64 = SOPHIA_SHELL_CAPABILITY_APPLICATION_CATALOG
    | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
    | SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
    | SOPHIA_SHELL_CAPABILITY_NATIVE_LAUNCHER;

pub(super) fn validate_negotiated(
    native: bool,
    options: &ShellClientOptions,
    value: &ShellFileNegotiated,
) -> Result<(), ShellClientError> {
    if native {
        let ring = options.required_capabilities & crate::IMAGE_CAPABILITY_OWNED_RING != 0;
        let image = options.required_capabilities & crate::IMAGE_CAPABILITY_SEALED != 0;
        let (revision, capabilities) = if ring {
            (
                if options.required_capabilities & SHELL_FRAME_CAPABILITY != 0 {
                    SHELL_FRAME_REVISION
                } else {
                    sophia_shell_protocol::SOPHIA_SHELL_OWNED_RING_REVISION
                },
                NATIVE_CAPS
                    | crate::IMAGE_CAPABILITY_OWNED_RING
                    | (options.required_capabilities
                        & (SHELL_FRAME_CAPABILITY
                            | SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
                            | SHELL_FRAME_LEAN_CAPABILITY))
                    | (options.required_capabilities & crate::IMAGE_CAPABILITY_DMA_BUF),
            )
        } else if image {
            (9, NATIVE_CAPS | crate::IMAGE_CAPABILITY_SEALED)
        } else if cfg!(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "panel-pull"
        )) && options.required_capabilities & (1 << 28) != 0
        {
            // Admitted only as the exact shared pixel profile, see pull.rs.
            (19, NATIVE_CAPS | 1 << 28)
        } else {
            (7, NATIVE_CAPS)
        };
        if value.welcome.selected_revision != revision {
            return Err(ShellClientError::UnsupportedRevision);
        }
        if options.required_capabilities != capabilities
            || value.welcome.capabilities != capabilities
        {
            return Err(ShellClientError::MissingCapability);
        }
        if !value.limits_published {
            return Err(ShellClientError::Protocol(
                "native launcher requires Limits",
            ));
        }
    } else if value.welcome.capabilities & SOPHIA_SHELL_CAPABILITY_NATIVE_LAUNCHER != 0 {
        return Err(ShellClientError::MissingCapability);
    }
    Ok(())
}

impl FileWire {
    pub(crate) fn require_native_launcher(&self) -> Result<(), ShellClientError> {
        if !self.native_launcher {
            return Err(ShellClientError::MissingCapability);
        }
        Ok(())
    }

    pub(super) fn encode_native_record(
        &mut self,
        value: &ShellFileNativeLauncherRecord,
    ) -> Result<Vec<u8>, ShellClientError> {
        self.require_native_launcher()?;
        let kind = shell_file_native_launcher_kind(&value.record)
            .ok_or(ShellClientError::WrongDirection)?;
        if shell_file_class(kind) != ShellFileClass::Candidate {
            return Err(ShellClientError::WrongDirection);
        }
        let header = self.next_header(kind);
        Ok(encode_shell_file_native_launcher_transaction(
            header, value,
        )?)
    }
}

#[cfg(all(
    test,
    not(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))
))]
#[path = "../../tests/support/launcher_without_pull.rs"]
mod tests;
