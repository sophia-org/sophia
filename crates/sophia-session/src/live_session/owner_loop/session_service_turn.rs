// The `session` service (t110): what a granted bar may start, the question
// before it ends the session, and both actions. Physical input, lock
// transitions and the operator's notice all precede this turn.
if let Some(host) = services.as_ref().map(|services| services.host().clone()) {
    use crate::session_question::{Choice, SessionQuestion};
    use sophia_protocol::service_files::{ActionOutcome, SessionAction, SessionFacts};

    // The question takes the seat as a lock does, and gives it back clean:
    // no grab, held key or chord crosses either way.
    macro_rules! reset_seat_for_question {
        () => {{
            let _ = advance_application_epoch!()?;
            revoke_floating_pointer_interaction!("session_question");
            revoke_chrome_captures!("session_question");
            launcher_capture.reset_keys(seat);
            keyboard_focus_handoff = KeyboardFocusHandoffState::default();
            deferred_physical_key_timings.clear();
            flush_all_client_keys!("session_question");
            locked::reset_desktop_keyboard_for_lock(
                seat,
                wm_session.as_mut().and_then(|wm| wm.shortcuts.as_mut()),
                &mut modifiers,
                &mut launcher_keyboard,
            );
            keyboard_coverage.forget_all_devices();
        }};
    }

    let ending = logout_requested || session_quiescence.is_some();
    host.state().session.offer(SessionFacts {
        can_lock: !ending
            && session_unlock_authenticator.as_ref().is_some_and(|a| a.available())
            && runtime.as_ref().is_some_and(|r| r.can_show_session_lock(native_scanout.is_some())),
        can_log_out: !ending && config.applications.logout_enabled,
    });
    if let Some(mut open) = scripting.question.take() {
        let action = open.question.action;
        let now = Instant::now();
        let withdrawn = ending || !host.state().session.outstanding(action);
        let screen = runtime.as_mut().zip(native_scanout.as_mut())
            .map(|(runtime, native)| NativeOperatorDisplay { runtime, native, scene });
        let answer = match screen {
            Some(mut screen) if !withdrawn => open.turn(&mut screen, now),
            _ => Some(Choice::Cancel),
        };
        match answer {
            None => scripting.question = Some(open),
            Some(answer) => {
                if answer == Choice::Act {
                    host.state().session.finish(action, ActionOutcome::Done);
                    logout_requested = true;
                } else {
                    host.state().session.cancel(action, now);
                }
                // A later notice in the same place is its owner's to clear.
                if !scripting.operator.as_ref().is_some_and(|o| o.needs_notice())
                    && let (Some(runtime), Some(native)) = (runtime.as_mut(), native_scanout.as_mut())
                    && let Err(error) = runtime.set_session_notice(None, scene, native)
                {
                    crate::session_eprintln!(
                        "sophia_live_session_question schema=1 status=clear_deferred error={error}"
                    );
                }
                // A lock has already taken the seat for itself.
                if !session_lock.holds_input() {
                    reset_seat_for_question!();
                }
                crate::session_println!(
                    "sophia_live_session_question schema=1 status=answered action=log_out answer={}",
                    if answer == Choice::Act { "log_out" } else { "cancel" },
                );
            }
        }
    }
    let taken = host.state().session.take();
    match taken {
        Some((id, SessionAction::Lock)) => {
            begin_session_lock!("session_service");
            // A lock that started has already answered this as done.
            host.state().session.finish(id, ActionOutcome::Refused);
        }
        Some((id, SessionAction::LogOut)) => {
            let free = !ending
                && !scripting.notice_installed
                && !session_lock.holds_input()
                && !scripting.operator.as_ref().is_some_and(|o| o.needs_notice());
            let opened = match runtime.as_mut().zip(native_scanout.as_mut()) {
                Some((runtime, native)) if free => {
                    let screens = runtime.logical_viewports().into_iter().map(|(_, at)| at).collect();
                    open_question::OpenQuestion::open(
                        &mut NativeOperatorDisplay { runtime, native, scene },
                        SessionQuestion::log_out(id, Instant::now(),
                            physical_input.as_ref().map_or_else(BTreeSet::new, |input| input.hardware())),
                        screens,
                    )
                    .map_err(|error| error.to_string())
                }
                _ => Err("the screens are not free".into()),
            };
            match opened {
                Ok(open) => {
                    reset_seat_for_question!();
                    scripting.question = Some(open);
                    crate::session_println!(
                        "sophia_live_session_question schema=1 status=opened action=log_out"
                    );
                }
                Err(error) => {
                    host.state().session.finish(id, ActionOutcome::Refused);
                    crate::session_eprintln!(
                        "sophia_live_session_question schema=1 status=refused action=log_out reason={error}"
                    );
                }
            }
        }
        None => {}
    }
}
