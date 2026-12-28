/// What of the desktop profile does not hold, for the person who wrote it, and
/// which monitors are dark.
/// Session shows it as the control file `profile`.
#[derive(Debug, Default)]
struct ProfileReport {
    left_out: Vec<LeftOutShortcut>,
    /// The profile's shortcuts without those.
    shortcuts: Option<sophia_config::DesktopShortcutCandidate>,
    /// Why the last reload was refused, and when.
    refused: Option<String>,
    /// Since when no window manager runs, and why.
    stopped: Option<String>,
    /// Since when it owes the layout for changed monitors.
    silent: Option<String>,
    /// Connected monitors that Session leaves out, with the time since.
    silent_monitors: std::collections::BTreeMap<String, String>,
    revision: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct LeftOutShortcut {
    bind: String,
    action: String,
    /// It leads key sequences, which are out as well.
    sequence: bool,
}

const REPORTED_SHORTCUTS: usize = 64;
const REPORTED_DETAIL: usize = 1024;

impl ProfileReport {
    fn leave_out(
        &mut self,
        shortcuts: sophia_config::DesktopShortcutCandidate,
        left_out: Vec<LeftOutShortcut>,
    ) {
        // A window manager that restarts brings the same ones again.
        let changed = left_out != self.left_out;
        self.shortcuts = (!left_out.is_empty()).then_some(shortcuts);
        self.left_out = left_out;
        if changed {
            crate::session_eprintln!(
                "sophia_live_wm_shortcuts schema=1 status=left_out count={}",
                self.left_out.len()
            );
            // No `sophia_` record, so the stored log keeps none of the names.
            for line in self.left_out_lines() {
                crate::session_eprintln!("Session: {line}");
            }
            self.revision += 1;
        }
    }

    fn refuse(&mut self, reason: &str, detail: &str) {
        let detail = one_line(detail);
        let at = sophia_runtime::utc(std::time::SystemTime::now());
        self.refused = Some(format!("{at} {reason} {detail}").trim_end().to_owned());
        self.revision += 1;
    }

    fn window_manager_stopped(&mut self, restarts: u32, error: &str) {
        let at = sophia_runtime::utc(std::time::SystemTime::now());
        self.stopped = Some(format!("{at} after {restarts} restarts: {}", one_line(error)));
        self.silent = None;
        self.revision += 1;
    }

    fn window_manager_runs(&mut self) {
        if self.stopped.take().is_some() {
            self.revision += 1;
        }
    }

    fn window_manager_silent(&mut self) {
        let at = sophia_runtime::utc(std::time::SystemTime::now());
        self.silent = Some(format!("{at} no layout for the changed monitors"));
        self.revision += 1;
    }

    fn window_manager_answered(&mut self) {
        if self.silent.take().is_some() {
            self.revision += 1;
        }
    }

    fn silent_monitors(&mut self, silent: &std::collections::BTreeMap<String, String>) {
        if self.silent_monitors != *silent {
            self.silent_monitors.clone_from(silent);
            self.revision += 1;
        }
    }

    /// The profile in the file is the one in effect.
    fn unchanged(&mut self) {
        if self.refused.take().is_some() {
            self.revision += 1;
        }
    }

    /// A reload leaves nothing out.
    fn applied(&mut self) {
        *self = Self {
            revision: self.revision + 1,
            silent_monitors: std::mem::take(&mut self.silent_monitors),
            ..Self::default()
        };
    }

    fn left_out_lines(&self) -> Vec<String> {
        let line = |shortcut: &LeftOutShortcut| {
            let LeftOutShortcut { bind, action, sequence } = shortcut;
            let word = if *sequence { "left-out-sequence" } else { "left-out" };
            one_line(&format!("{word} {bind} unknown policy action {action}"))
        };
        let shown = self.left_out.iter().take(REPORTED_SHORTCUTS);
        let mut lines: Vec<_> = shown.map(line).collect();
        let more = self.left_out.len() - lines.len();
        if more != 0 {
            lines.push(format!("left-out-more {more}"));
        }
        lines
    }

    fn text(&self) -> String {
        let mut lines = self.left_out_lines();
        if lines.is_empty() {
            lines.push("complete".to_owned());
        }
        if let Some(refused) = &self.refused {
            lines.push(format!("reload-refused {refused}"));
        }
        if let Some(stopped) = &self.stopped {
            lines.push(format!("no-window-manager {stopped}"));
        }
        if let Some(silent) = &self.silent {
            lines.push(format!("window-manager-silent {silent}"));
        }
        for (connector, since) in &self.silent_monitors {
            lines.push(format!("monitor-silent {since} {connector}"));
        }
        lines.join("\n") + "\n"
    }
}

fn one_line(text: &str) -> String {
    let text = text.chars().take(REPORTED_DETAIL);
    text.map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// The shortcuts whose policy actions this window manager has, and the others.
/// Only names of policy actions: anything else of a profile is right or refused.
fn without_unknown_actions(
    candidate: &sophia_config::DesktopShortcutCandidate,
    configuration: &sophia_protocol::PolicyConfiguration,
) -> (sophia_config::DesktopShortcutCandidate, Vec<LeftOutShortcut>) {
    let known = |name: &str| {
        let mut actions = configuration.actions.iter();
        actions.any(|action| action.session_operation_slot.is_none() && action.name == name)
    };
    let mut kept = candidate.clone();
    let mut left_out = Vec::new();
    // Without its leader nothing of a sequence is left, however far down.
    let mut out: Vec<Vec<sophia_config::DesktopShortcutChord>> = Vec::new();
    let mut leaders = candidate.leaders.iter().collect::<Vec<_>>();
    leaders.sort_by_key(|leader| leader.path().count());
    for leader in leaders {
        let path: Vec<_> = leader.path().cloned().collect();
        if !known(&leader.action) && !out.iter().any(|gone| path.starts_with(gone)) {
            out.push(path);
            left_out.push(LeftOutShortcut {
                bind: leader.display(),
                action: leader.action.clone(),
                sequence: true,
            });
        }
    }
    let gone = |path: Vec<sophia_config::DesktopShortcutChord>| out.iter().any(|out| path.starts_with(out));
    kept.leaders.retain(|leader| !gone(leader.path().cloned().collect()));
    kept.bindings.retain(|binding| {
        if gone(binding.path().cloned().collect()) {
            return false;
        }
        match &binding.target {
            // The pointer gestures are Engine's and in no catalog.
            sophia_config::DesktopShortcutTarget::PolicyAction(action)
                if binding.chord.kind != sophia_config::DesktopShortcutBindingKind::Pointer
                    && !known(action) =>
            {
                left_out.push(LeftOutShortcut {
                    bind: candidate.binding_display(binding),
                    action: action.clone(),
                    sequence: false,
                });
                false
            }
            _ => true,
        }
    });
    (kept, left_out)
}

/// The reason with the first bind that it is about.
fn shortcut_refusal(
    candidate: &sophia_config::DesktopShortcutCandidate,
    configuration: &sophia_protocol::PolicyConfiguration,
    reason: &str,
) -> String {
    match without_unknown_actions(candidate, configuration).1.first() {
        Some(LeftOutShortcut { bind, action, .. }) => {
            format!("{bind} names the unknown policy action {action}")
        }
        None => reason.to_owned(),
    }
}
