use super::*;

impl ShellComponentConnections {
    pub fn begin_negotiation(
        &mut self,
        key: ComponentConnectionKey,
        evidence: &ProtectionDomainEvidence,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<(), ComponentConnectionError> {
        self.begin_admitted_negotiation(key, evidence, timeout, policy, None)
    }

    pub fn begin_authenticated_negotiation(
        &mut self,
        key: ComponentConnectionKey,
        evidence: &ProtectionDomainEvidence,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
        factory: Box<dyn sophia_runtime::authenticated_files::FileAuthenticationFactory>,
    ) -> Result<(), ComponentConnectionError> {
        self.begin_admitted_negotiation(key, evidence, timeout, policy, Some(factory))
    }

    fn begin_admitted_negotiation(
        &mut self,
        key: ComponentConnectionKey,
        evidence: &ProtectionDomainEvidence,
        timeout: Duration,
        policy: ShellContentAdmissionPolicy,
        factory: Option<Box<dyn sophia_runtime::authenticated_files::FileAuthenticationFactory>>,
    ) -> Result<(), ComponentConnectionError> {
        self.require_phase(key, ComponentConnectionPhase::Reserved)?;
        let connection = &mut self.connections[key.slot];
        let authenticated = factory.is_some();
        let admission = match factory {
            Some(factory) => connection
                .transport
                .authorize_authenticated_peer(evidence, factory),
            None => connection.transport.authorize_protected_peer(evidence),
        };
        #[cfg(feature = "experimental-shell-capture")]
        let capture = self.capture_config(key.slot);
        #[cfg(not(feature = "experimental-shell-capture"))]
        let capture = None;
        let connection = &mut self.connections[key.slot];
        let result = admission.and_then(|()| {
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            if connection.sheet != sheet::Sheet::Ordinary {
                if connection.sheet != sheet::Sheet::Selected(key.grant) {
                    return Err(ShellTransportError::WrongContentGrant);
                }
                return connection.transport.begin_sheet_file_negotiation(
                    &self.epochs,
                    key.grant.connection_epoch,
                    timeout,
                    policy,
                );
            }
            #[cfg(all(feature = "experimental-output-bindings", target_os = "linux", target_arch = "x86_64"))]
            if let Some(pointer) = connection.output_bar {
                if connection.role != ShellComponentRole::Bar || !connection.trial.as_ref()
                    .and_then(|trial| trial.pull.as_ref()).is_some_and(|panel| panel.each_output()) {
                    return Err(ShellTransportError::WrongContentGrant);
                }
                return connection.transport.begin_output_bar_negotiation(
                    &self.epochs, key.grant.connection_epoch, timeout, policy,
                    pointer,
                );
            }
            #[cfg(all(
                feature = "experimental-target-pointer",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            if self.shell_r20.is_some()
                && connection.role == ShellComponentRole::Bar
                && !connection
                    .trial
                    .as_ref()
                    .and_then(|trial| trial.pull.as_ref())
                    .is_some_and(|panel| panel.supports_popout())
            {
                // Its limits were reserved for 20. Never serve them at another.
                return Err(ShellTransportError::UnsupportedRevision);
            }
            #[cfg(feature = "experimental-panel-transfer")]
            if connection.trial.is_some() {
                crate::session_eprintln!(
                    "sophia_panel_trial schema=1 status=protected slot={} connection_epoch={} expected_pid={}",
                    key.slot,key.grant.connection_epoch,evidence.peer_pid
                );
                #[cfg(all(any(test,feature="native-pixel-pull"),target_os="linux",target_arch="x86_64",feature="experimental-resident-transfer",feature="experimental-native-frame-transaction"))]
                if let Some(trial)=connection.trial.as_ref().filter(|t| t.pull.is_some()) {
                    #[cfg(feature="native-pixel-pull")]
                    if trial.pull.as_ref().is_some_and(|panel| panel.supports_popout()) {
                        #[cfg(feature = "experimental-target-pointer")]
                        if let Some(pointer) = self.shell_r20.filter(|_| connection.role == ShellComponentRole::Bar) {
                            return connection.transport.begin_r20_negotiation(&self.epochs,key.grant.connection_epoch,timeout,policy,pointer);
                        }
                        return connection.transport.begin_popout_negotiation(&self.epochs,key.grant.connection_epoch,timeout,policy);
                    }
                    return connection.transport.begin_pull_negotiation(&self.epochs,key.grant.connection_epoch,timeout,policy,trial.retained);
                }
                #[cfg(all(test, feature = "experimental-native-frame-transaction"))]
                if connection.trial.as_ref().is_some_and(|trial| trial.retained) {
                    return connection.transport.begin_retained_panel_file_negotiation(
                        &self.epochs,
                        key.grant.connection_epoch,
                        timeout,
                        policy,
                    );
                }
                return connection.transport.begin_panel_file_negotiation(
                    &self.epochs,
                    key.grant.connection_epoch,
                    timeout,
                    policy,
                );
            }
            if authenticated && matches!(policy, ShellContentAdmissionPolicy::Granted { .. }) {
                images::configure(connection, capture)?;
            }
            if self.frame_transactions && connection.role == ShellComponentRole::Bar {
                #[cfg(feature = "experimental-native-frame-transaction")]
                return if self.frame_lean {
                    connection.transport.begin_lean_frame_file_negotiation(
                        &self.epochs,
                        key.grant.connection_epoch,
                        timeout,
                        policy,
                    )
                } else if self.frame_terminal_only {
                    connection.transport.begin_terminal_frame_file_negotiation(
                        &self.epochs,
                        key.grant.connection_epoch,
                        timeout,
                        policy,
                    )
                } else {
                    connection.transport.begin_frame_file_negotiation(
                        &self.epochs,
                        key.grant.connection_epoch,
                        timeout,
                        policy,
                    )
                };
                #[cfg(not(feature = "experimental-native-frame-transaction"))]
                return Err(ShellTransportError::UnsupportedRevision);
            }
            connection.transport.begin_file_negotiation(
                &self.epochs,
                key.grant.connection_epoch,
                timeout,
                policy,
            )
        });
        if let Err(error) = result {
            let _ = self.close(key);
            return Err(error.into());
        }
        connection.attempt = Some((key.grant, ComponentConnectionPhase::Negotiating));
        Ok(())
    }

    /// Rotates first visit and gives each pending connection its own bounded
    /// nonblocking handshake budget. An error is emitted once for its exact
    /// owner; it does not stop the other visit. This is negotiation fairness,
    /// not a claim about process spawning or ordinary role-specific dispatch.
    pub fn poll_negotiations(
        &mut self,
        byte_budget_per_connection: usize,
    ) -> [Option<ComponentNegotiationEvent>; MAX_SHELL_COMPONENTS] {
        let mut events = std::array::from_fn(|_| None);
        let count = self.connections.len();
        if count == 0 {
            return events;
        }
        let first = self.cursor;
        self.cursor = (first + 1) % count;
        for (offset, event) in events.iter_mut().take(count).enumerate() {
            let slot = (first + offset) % count;
            let connection = &mut self.connections[slot];
            let Some((grant, ComponentConnectionPhase::Negotiating)) = connection.attempt else {
                continue;
            };
            match connection
                .transport
                .poll_negotiation(&mut self.epochs, byte_budget_per_connection)
            {
                Ok(None) => {}
                Ok(Some(welcome)) => {
                    #[cfg(all(
                        feature = "experimental-panel-loan",
                        target_os = "linux",
                        target_pointer_width = "64",
                        target_has_atomic = "64"
                    ))]
                    if connection.sheet == sheet::Sheet::Selected(grant)
                        && let Err(stop) = connection.transport.arm_panel_sheet(&self.epochs)
                    {
                        let key = ComponentConnectionKey { slot, grant };
                        let _ = self.close(key);
                        *event = Some((
                            key,
                            Err(ShellTransportError::Io(format!(
                                "panel sheet: {}",
                                stop.label()
                            ))),
                        ));
                        continue;
                    }
                    #[cfg(feature = "experimental-panel-transfer")]
                    if let Err(error) = connection.arm_trial(ComponentConnectionKey { slot, grant })
                    {
                        let _ = connection.transport.disconnect(&mut self.epochs);
                        connection.attempt = Some((grant, ComponentConnectionPhase::Revoked));
                        *event = Some((ComponentConnectionKey { slot, grant }, Err(error)));
                        continue;
                    }
                    connection.attempt = Some((grant, ComponentConnectionPhase::Connected));
                    *event = Some((ComponentConnectionKey { slot, grant }, Ok(welcome)));
                }
                Err(error) => {
                    #[cfg(all(
                        any(test, feature = "native-pixel-pull"),
                        target_os = "linux",
                        target_arch = "x86_64",
                        feature = "experimental-resident-transfer",
                        feature = "experimental-native-frame-transaction"
                    ))]
                    if let Some(trial) = connection.trial.as_mut() {
                        drop(trial.pull.take())
                    }
                    #[cfg(all(
                        feature = "experimental-panel-loan",
                        target_os = "linux",
                        target_pointer_width = "64",
                        target_has_atomic = "64"
                    ))]
                    {
                        connection.sheet = sheet::Sheet::Ordinary;
                    }
                    connection.attempt = Some((grant, ComponentConnectionPhase::Revoked));
                    *event = Some((ComponentConnectionKey { slot, grant }, Err(error)));
                }
            }
        }
        events
    }
}
