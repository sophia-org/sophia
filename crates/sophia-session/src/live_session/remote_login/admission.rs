//! One local decision, followed on resume by at most one covered lock.
use super::*;

type Opening = (Box<remote::Attempt<'static>>, LiveSessionNotice);

impl Admission {
    /// Local input always wins. Before lock the user still needs the ordinary
    /// lock gesture. During lock deliver the first local key to the locker.
    pub(super) fn local_input(
        &mut self,
        held: &mut BTreeSet<(DeviceId, u32)>,
        events: &mut Vec<InputEventPacket>,
    ) -> bool {
        let reviewing = matches!(self.step, Step::Confirm(..) | Step::Review(_));
        let ordinary = matches!(
            self.step,
            Step::Waiting(..) | Step::Armed(..) | Step::Acknowledging(..)
        ) && self.input_epoch.is_none();
        let mut keep = true;
        events.retain(|event| match event.kind {
            InputEventKind::Key {
                keycode: 119,
                pressed: true,
            } => {
                keep = false;
                held.insert((event.device, 119));
                false
            }
            InputEventKind::Key {
                keycode: 88,
                pressed,
            } if reviewing => {
                let key = (event.device, 88);
                if !pressed && !held.remove(&key) {
                    keep = false;
                    return true;
                }
                keep &= (!pressed || held.insert(key))
                    && self
                        .keyboard
                        .as_mut()
                        .is_some_and(|k| k.key(event.seat, event.device, pressed, event.time_msec));
                false
            }
            InputEventKind::DeviceRemoved => {
                keep = false;
                true
            }
            InputEventKind::Key { keycode, pressed }
                if let Step::Armed(_, down) = &mut self.step =>
            {
                // The lock can take effect before the shortcut is released.
                // Only releases paired with pre-lock presses may follow it.
                let key = (event.device, keycode);
                if pressed {
                    keep &= ordinary;
                    down.insert(key);
                } else {
                    keep &= down.remove(&key) || ordinary;
                }
                true
            }
            _ => {
                keep &= ordinary;
                true
            }
        });
        keep
    }

    fn confirmed(&mut self) -> io::Result<bool> {
        Ok(self.keyboard.as_mut().ok_or_else(denied)?.presented())
    }

    pub(super) fn advance(
        &mut self,
        display: &mut dyn OperatorDisplay,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        cover: Option<Cover>,
    ) -> io::Result<Option<Opening>> {
        if self.input_epoch.is_some() != lock.holds_input() || !self.exchange.launcher_live() {
            return Err(denied());
        }
        let now = Instant::now();
        self.step = match std::mem::replace(&mut self.step, Step::Ended) {
            Step::Waiting(registration, None) => {
                let end = now + Duration::from_secs(30);
                self.exchange.start(end)?;
                Step::Enroll(registration, end)
            }
            Step::Enroll(mut registration, end) if now < end => match self.exchange.next()? {
                None => Step::Enroll(registration, end),
                Some(Response::Connected(peer)) => {
                    registration.enroll(self.selection, peer, lock, catalog)?;
                    Step::Signing(registration, end, None)
                }
                _ => return Err(denied()),
            },
            Step::Signing(mut registration, end, mut attempt) if now < end => {
                registration.check_device()?;
                match self.exchange.next()? {
                    None => (),
                    Some(Response::Answer(remote::Reply::Signature(proof))) => registration
                        .submit_proof(attempt.take().ok_or_else(denied)?, proof.as_bytes())?,
                    _ => return Err(denied()),
                }
                match registration.poll(lock, catalog)? {
                    Some(Progress::Challenge(ch)) => {
                        match ch.statement.policy.principal {
                            crate::operator::Principal::HumanDevice(_) => {
                                self.exchange
                                    .challenge(&ch.statement, None, &ch.nonce, end)?
                            }
                            crate::operator::Principal::ConfinedAgent(_) => {
                                self.exchange.agent(None, &ch.statement, ch.nonce, end)?
                            }
                        }
                        Step::Signing(registration, end, Some(ch.statement.attempt))
                    }
                    Some(Progress::Verified(s)) => Step::Confirm(registration, s.policy.principal),
                    None => Step::Signing(registration, end, attempt),
                }
            }
            Step::Confirm(mut registration, principal) => {
                registration.check_device()?;
                registration.observe(lock, catalog.generation);
                self.installed = true;
                match registration.present_on(display)? {
                    Some(shown) if self.confirmed()? => {
                        registration.confirm_enrollment(shown, lock, catalog)?;
                        display.set_notice(None)?;
                        self.installed = false;
                        if let Some(agent) = &self.agent
                            && matches!(principal, crate::operator::Principal::HumanDevice(_))
                        {
                            self.keyboard.as_mut().ok_or_else(denied)?.reset();
                            registration.enroll_agent(
                                self.selection,
                                agent.worker.clone(),
                                lock,
                                catalog,
                            )?;
                            Step::Signing(registration, now + Duration::from_secs(30), None)
                        } else {
                            self.exchange.finish(None)?;
                            Step::Acknowledging(registration, now + Duration::from_secs(1))
                        }
                    }
                    _ => Step::Confirm(registration, principal),
                }
            }
            Step::Acknowledging(registration, end) if now < end => match self.exchange.next()? {
                None => Step::Acknowledging(registration, end),
                Some(Response::Enrolled) => {
                    registration.acknowledge(self.selection)?;
                    self.exchange.cancel();
                    if let Some(agent) = &self.agent {
                        agent.disconnect();
                    }
                    Step::Ended
                }
                _ => return Err(denied()),
            },
            Step::Waiting(registration, Some(verifier)) => {
                let review = registration.review(
                    self.selection,
                    lock,
                    catalog.generation,
                    std::mem::take(&mut self.user),
                    *verifier,
                    self.agent.as_ref().map(|a| a.worker.clone()),
                )?;
                self.installed = true;
                display.set_notice(Some(review.notice()))?;
                Step::Review(Box::new(review))
            }
            Step::Review(mut review) => {
                if review.presented(display)? && self.confirmed()? {
                    let approval = review.confirm(lock, display.presented().ok_or_else(denied)?)?;
                    display.set_notice(None)?;
                    self.installed = false;
                    Step::Armed(Box::new(approval), BTreeSet::new())
                } else {
                    Step::Review(review)
                }
            }
            Step::Armed(mut approval, down) => {
                let end = approval.armed_until()?;
                match (lock.phase(), cover) {
                    (SessionLockPhase::Unlocked, None)
                    | (SessionLockPhase::Locking { attempt: None, .. }, _) => {
                        Step::Armed(approval, down)
                    }
                    (SessionLockPhase::Locked { attempt: None, .. }, Some(_))
                        if !down.is_empty() =>
                    {
                        Step::Armed(approval, down)
                    }
                    (SessionLockPhase::Locked { attempt: None, .. }, Some(cover)) => {
                        self.exchange.start(end)?;
                        Step::Connecting(approval, cover)
                    }
                    _ => return Err(denied()),
                }
            }
            Step::Connecting(mut approval, pinned) if Some(pinned) == cover => {
                approval.armed_until()?;
                match self.exchange.next()? {
                    None => Step::Connecting(approval, pinned),
                    Some(Response::Connected(peer)) => {
                        Step::Verify(Box::new(approval.begin(peer, lock, pinned, catalog)?))
                    }
                    _ => return Err(denied()),
                }
            }
            Step::Verify(mut attempt) => {
                let answer = match self.exchange.next()? {
                    Some(Response::Answer(reply)) => Some(reply),
                    None => None,
                    _ => return Err(denied()),
                };
                match attempt.turn(lock, cover, catalog.generation, answer)? {
                    Some(remote::Event::Challenge(ch)) => {
                        match ch.signer {
                            remote::Signer::Human => self.exchange.challenge(
                                &ch.statement,
                                ch.agent.as_ref(),
                                &ch.nonce,
                                attempt.expires(),
                            )?,
                            remote::Signer::Agent => self.exchange.agent(
                                Some(&ch.statement),
                                ch.agent.as_ref().ok_or_else(denied)?,
                                ch.nonce,
                                attempt.expires(),
                            )?,
                        }
                        Step::Verify(attempt)
                    }
                    Some(remote::Event::Prompt(binding)) => {
                        self.exchange.verify(binding)?;
                        Step::Verify(attempt)
                    }
                    Some(remote::Event::Authenticated(notice)) => {
                        self.installed = true;
                        display.set_notice(Some(notice.clone()))?;
                        Step::Presenting(attempt, notice)
                    }
                    None => Step::Verify(attempt),
                }
            }
            Step::Presenting(mut attempt, notice) => {
                attempt.turn(lock, cover, catalog.generation, None)?;
                if let Some(shown) = display.presented() {
                    let cover = cover.ok_or_else(denied)?;
                    if !shown.confirms(&notice)
                        || !shown.locked_on(cover.owner.get(), cover.presented)
                    {
                        return Err(denied());
                    }
                    self.step = Step::Active;
                    return Ok(Some((attempt, notice)));
                }
                Step::Presenting(attempt, notice)
            }
            _ => return Err(denied()),
        };
        Ok(None)
    }
}
