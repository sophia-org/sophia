//! The `agent-access` entry of the desktop's session block. A wrong entry
//! leaves access off and says why. It never keeps the person from logging in.
use kdl::KdlNode;

use crate::DesktopShortcutChord;
use crate::shortcut_candidate::parse_key_chord;

/// How long access lasts when the entry does not say.
const DEFAULT_MINUTES: u8 = 15;
const MINUTES: std::ops::RangeInclusive<i128> = 1..=60;
const APPLICATIONS: usize = 16;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentAccessConfig {
    pub chord: DesktopShortcutChord,
    pub minutes: u8,
    pub applications: Vec<String>,
}

pub(crate) fn parse(node: &KdlNode) -> Result<AgentAccessConfig, String> {
    let mut chord = None;
    let mut minutes = None;
    for entry in node.entries() {
        let slot = match entry.name().map(|name| name.value()) {
            Some("chord") => &mut chord,
            Some("minutes") => &mut minutes,
            Some(other) => return Err(format!("unknown property {other:?}")),
            None => return Err("only chord and minutes are properties".into()),
        };
        if entry.ty().is_some() || slot.replace(entry.value()).is_some() {
            return Err("a property is typed or repeated".into());
        }
    }
    let chord = chord
        .and_then(|value| value.as_string())
        .ok_or("chord must name a key, such as \"Super+F12\"")?;
    let chord = parse_key_chord(chord).map_err(|error| error.to_string())?;
    let shift = crate::DesktopShortcutModifiers::SHIFT.bits();
    if chord.modifiers.bits() & !shift == 0 {
        return Err("chord needs Super, Ctrl or Alt".into());
    }
    if crate::desktop_shortcut_evdev_keycode(&chord.trigger).is_none() {
        return Err(format!("unknown key {:?}", chord.trigger));
    }
    let minutes = match minutes {
        None => DEFAULT_MINUTES,
        Some(value) => value
            .as_integer()
            .filter(|minutes| MINUTES.contains(minutes))
            .and_then(|minutes| u8::try_from(minutes).ok())
            .ok_or("minutes must be 1 to 60")?,
    };
    let mut applications = Vec::new();
    for child in node.children().map_or(&[][..], |list| list.nodes()) {
        if child.name().value() != "application" {
            return Err(format!("unknown entry {:?}", child.name().value()));
        }
        let name = crate::session_candidate::application_name(child, "agent-access")
            .map_err(|error| error.to_string())?;
        if applications.contains(&name) {
            return Err(format!("application {name:?} is listed twice"));
        }
        applications.push(name);
    }
    if !(1..=APPLICATIONS).contains(&applications.len()) {
        return Err(format!("list 1 to {APPLICATIONS} applications"));
    }
    Ok(AgentAccessConfig {
        chord,
        minutes,
        applications,
    })
}
