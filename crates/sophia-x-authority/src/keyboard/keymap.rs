//! What clients read of the keymap: every layout group and level, the key
//! types that choose a level, the modifier map and the names.
//!
//! Core X11 and XKB replies must describe the same map the per-seat state
//! machines use, so both are made from one reading of the compiled keymap.
//! What a key does is asked of xkbcommon. Only names and the modifier map,
//! which it has no call for, are read from its text form.

use std::collections::BTreeMap;

use xkbcommon::xkb;

use super::{XkbKeyboardError, XkbRmlvoConfig, compile_keymap};

/// XKB has room for four groups in a key.
const MAX_GROUPS: u32 = 4;
/// The first types of every XKB map, in the protocol's order.
const ONE_LEVEL: u8 = 0;
const TWO_LEVEL: u8 = 1;
const ALPHABETIC: u8 = 2;
const KEYPAD: u8 = 3;

const SHIFT: u8 = 1;
const LOCK: u8 = 2;
const MOD2: u8 = 1 << 4;

/// The level a type gives for one exact set of its modifiers. A set without
/// an entry gives level 0.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XkbTypeEntry {
    pub modifiers: u8,
    pub level: u8,
    /// Modifiers the type looked at and still leaves to the application.
    pub preserve: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct XkbKeyType {
    pub name: String,
    /// One name for each level.
    pub levels: Vec<String>,
    pub modifiers: u8,
    pub entries: Vec<XkbTypeEntry>,
}

impl XkbKeyType {
    fn new(name: &str, levels: &[&str], modifiers: u8, entries: &[(u8, u8)]) -> Self {
        Self {
            name: name.to_owned(),
            levels: levels.iter().map(|&level| level.to_owned()).collect(),
            modifiers,
            entries: entries
                .iter()
                .map(|&(modifiers, level)| XkbTypeEntry {
                    modifiers,
                    level,
                    preserve: 0,
                })
                .collect(),
        }
    }

    fn canonical() -> Vec<Self> {
        vec![
            Self::new("ONE_LEVEL", &["Any"], 0, &[]),
            Self::new("TWO_LEVEL", &["Base", "Shift"], SHIFT, &[(SHIFT, 1)]),
            Self::new(
                "ALPHABETIC",
                &["Base", "Caps"],
                SHIFT | LOCK,
                &[(SHIFT, 1), (LOCK, 1)],
            ),
            Self::new("KEYPAD", &["Base", "Number"], MOD2, &[(MOD2, 1)]),
        ]
    }

    fn acts_like(&self, other: &Self) -> bool {
        self.levels.len() == other.levels.len()
            && self.modifiers == other.modifiers
            && self.entries == other.entries
    }

    /// What xkbcommon does with one group of one key.
    fn observed(state: &mut xkb::State, key: xkb::Keycode, group: u32, levels: u32) -> Self {
        state.update_mask(0, 0, 0, 0, 0, group);
        let modifiers = (state.key_get_consumed_mods(key) & 0xff) as u8;
        Self {
            name: format!("LEVELS_{levels}_{modifiers:02X}"),
            levels: (1..=levels).map(|level| format!("Level {level}")).collect(),
            modifiers,
            entries: subsets(modifiers)
                .filter_map(|held| {
                    state.update_mask(u32::from(held), 0, 0, 0, 0, group);
                    let level = u8::try_from(state.key_get_level(key, group)).unwrap_or(0);
                    let consumed = (state.key_get_consumed_mods(key) & 0xff) as u8;
                    let preserve = modifiers & !consumed;
                    (level != 0 || preserve != 0).then_some(XkbTypeEntry {
                        modifiers: held,
                        level,
                        preserve,
                    })
                })
                .collect(),
        }
    }
}

/// Every set of these modifiers, by rising mask.
fn subsets(modifiers: u8) -> impl Iterator<Item = u8> {
    (0..=u8::MAX).filter(move |held| held & !modifiers == 0)
}

/// One group of a key: its type and one keysym for each level.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct XkbKeyGroup {
    pub key_type: u8,
    pub keysyms: Vec<u32>,
}

/// The groups of one key. A key without symbols has none.
pub type XkbKeyGroups = Vec<XkbKeyGroup>;

/// Immutable, client-visible description compiled from the session RMLVO.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct XkbKeymapSnapshot {
    config: XkbRmlvoConfig,
    min_keycode: u8,
    max_keycode: u8,
    types: Vec<XkbKeyType>,
    keys: Vec<XkbKeyGroups>,
    group_names: Vec<String>,
    repeatable: Vec<bool>,
    modifier_map: Vec<(u8, u8)>,
}

impl XkbKeymapSnapshot {
    pub fn new(config: &XkbRmlvoConfig) -> Result<Self, XkbKeyboardError> {
        let keymap = compile_keymap(config)?;
        let mut state = xkb::State::new(&keymap);
        let text = keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1);
        let named = named_types(&text, &keymap, &mut state);
        // The X11 setup contract exposes the full 8..=255 core keycode range.
        // xkbcommon may report a narrower range (normally starting at 9), so
        // preserve explicit empty entries at either edge.
        let min_keycode = 8;
        let max_keycode = u8::MAX;
        let mut types = XkbKeyType::canonical();
        let mut keys = Vec::new();
        let mut repeatable = Vec::new();
        for raw in min_keycode..=max_keycode {
            let key = xkb::Keycode::new(u32::from(raw));
            let groups = keymap.num_layouts_for_key(key).min(MAX_GROUPS);
            keys.push(
                (0..groups)
                    .map(|group| {
                        let levels = keymap.num_levels_for_key(key, group);
                        let seen = XkbKeyType::observed(&mut state, key, group, levels);
                        XkbKeyGroup {
                            key_type: type_index(&mut types, &named, seen),
                            keysyms: (0..levels)
                                .map(|level| {
                                    keymap
                                        .key_get_syms_by_level(key, group, level)
                                        .first()
                                        .map_or(0, |keysym| keysym.raw())
                                })
                                .collect(),
                        }
                    })
                    .collect(),
            );
            repeatable.push(keymap.key_repeats(key));
        }
        Ok(Self {
            config: config.clone(),
            min_keycode,
            max_keycode,
            types,
            keys,
            group_names: keymap
                .layouts()
                .take(MAX_GROUPS as usize)
                .map(str::to_owned)
                .collect(),
            repeatable,
            modifier_map: modifier_map(&text, &keymap),
        })
    }

    pub fn config(&self) -> &XkbRmlvoConfig {
        &self.config
    }

    pub fn types(&self) -> &[XkbKeyType] {
        &self.types
    }

    /// The name of each layout group; as many as there are groups.
    pub fn group_names(&self) -> &[String] {
        &self.group_names
    }

    /// The core modifier mapping GetModifierMapping reports, derived from the
    /// same list the XKB map reports: per modifier bit, its keycodes in list
    /// order, padded to the widest.
    pub fn core_modifier_mapping(&self) -> (u8, Vec<u8>) {
        let per_modifier = self.modifier_sets();
        let width = per_modifier
            .iter()
            .map(std::collections::BTreeSet::len)
            .max()
            .unwrap_or(0)
            .max(1);
        let mut keycodes = Vec::with_capacity(width * 8);
        for slot in &per_modifier {
            keycodes.extend(slot.iter().copied());
            keycodes.extend(std::iter::repeat_n(0, width - slot.len()));
        }
        (u8::try_from(width).unwrap_or(u8::MAX), keycodes)
    }

    /// The modifier map as sets, for comparing a SetModifierMapping request
    /// against what is served: zero padding and order are not differences.
    pub fn modifier_sets(&self) -> [std::collections::BTreeSet<u8>; 8] {
        let mut sets: [std::collections::BTreeSet<u8>; 8] = Default::default();
        for (keycode, mask) in &self.modifier_map {
            for (bit, set) in sets.iter_mut().enumerate() {
                if mask & (1 << bit) != 0 {
                    set.insert(*keycode);
                }
            }
        }
        sets
    }

    pub fn modifier_map(&self) -> Vec<(u8, u8)> {
        self.modifier_map.clone()
    }

    pub fn evdev_key_repeats(&self, evdev_keycode: u32) -> bool {
        evdev_keycode
            .checked_add(8)
            .and_then(|keycode| u8::try_from(keycode).ok())
            .and_then(|keycode| keycode.checked_sub(self.min_keycode))
            .and_then(|index| self.repeatable.get(usize::from(index)))
            .copied()
            .unwrap_or(false)
    }

    pub const fn min_keycode(&self) -> u8 {
        self.min_keycode
    }
    pub const fn max_keycode(&self) -> u8 {
        self.max_keycode
    }
}

/// The index of a type that acts like the one seen, added under the name the
/// keymap gives it if the list has none yet.
fn type_index(types: &mut Vec<XkbKeyType>, named: &[XkbKeyType], seen: XkbKeyType) -> u8 {
    let index = types
        .iter()
        .position(|known| known.acts_like(&seen))
        .unwrap_or_else(|| {
            let named = named.iter().find(|known| known.acts_like(&seen)).cloned();
            types.push(named.unwrap_or(seen));
            types.len() - 1
        });
    // 248 keys of four groups could in theory need more; no layout comes near.
    u8::try_from(index).unwrap_or(TWO_LEVEL)
}

/// The real modifiers behind a list such as `Shift+LevelThree`.
fn real_modifiers(list: &str, keymap: &xkb::Keymap, state: &mut xkb::State) -> u8 {
    list.split('+').fold(0, |mask, name| {
        let index = keymap.mod_get_index(name.trim());
        if index >= u32::BITS {
            return mask;
        }
        state.update_mask(1 << index, 0, 0, 0, 0, 0);
        mask | (state.serialize_mods(xkb::STATE_MODS_EFFECTIVE) & 0xff) as u8
    })
}

/// The named types in the keymap's text. A line this does not understand
/// costs a type its name, never its behaviour.
fn named_types(text: &str, keymap: &xkb::Keymap, state: &mut xkb::State) -> Vec<XkbKeyType> {
    let mut types = Vec::new();
    for block in text.split("type \"").skip(1) {
        let Some((name, body)) = block.split_once("\" {") else {
            continue;
        };
        let body = body.split("};").next().unwrap_or_default();
        let (mut modifiers, mut levels) = (0, BTreeMap::new());
        let (mut map, mut preserve) = (BTreeMap::new(), BTreeMap::new());
        for statement in body.split(';') {
            let Some((key, value)) = statement.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            let index = key
                .split_once('[')
                .map_or("", |(_, rest)| rest.trim_end_matches(']'));
            if key == "modifiers" {
                modifiers = real_modifiers(value, keymap, state);
            } else if key.starts_with("map[") {
                let level = level_number(value).unwrap_or(1);
                map.entry(real_modifiers(index, keymap, state))
                    .or_insert(level - 1);
            } else if key.starts_with("preserve[") {
                let kept = real_modifiers(value, keymap, state);
                preserve
                    .entry(real_modifiers(index, keymap, state))
                    .or_insert(kept);
            } else if key.starts_with("level_name[")
                && let Some(level) = level_number(index)
            {
                levels.insert(level, value.trim_matches('"').to_owned());
            }
        }
        let count = levels.keys().max().copied().unwrap_or(1);
        types.push(XkbKeyType {
            name: name.to_owned(),
            levels: (1..=count)
                .map(|level| {
                    levels
                        .remove(&level)
                        .unwrap_or_else(|| format!("Level {level}"))
                })
                .collect(),
            modifiers,
            entries: subsets(modifiers)
                .filter_map(|held| {
                    let level = map.get(&held).copied().unwrap_or(0);
                    let preserve = preserve.get(&held).copied().unwrap_or(0);
                    (level != 0 || preserve != 0).then_some(XkbTypeEntry {
                        modifiers: held,
                        level,
                        preserve,
                    })
                })
                .collect(),
        });
    }
    types
}

/// `2`, or `Level2` as older versions write it. Never zero.
fn level_number(text: &str) -> Option<u8> {
    text.trim_start_matches("Level")
        .parse()
        .ok()
        .filter(|&level| level != 0)
}

/// Each key that is a modifier, by rising keycode: `modifier_map Mod1 {
/// <LALT>, <RALT> };` in the keymap's text.
fn modifier_map(text: &str, keymap: &xkb::Keymap) -> Vec<(u8, u8)> {
    let mut map = BTreeMap::new();
    for line in text.split("modifier_map ").skip(1) {
        let Some((name, rest)) = line.split_once('{') else {
            continue;
        };
        let modifier = keymap.mod_get_index(name.trim());
        if modifier >= u8::BITS {
            continue;
        }
        let keys = rest.split('}').next().unwrap_or_default();
        for key in keys.split(',') {
            let key = key.trim().trim_matches(['<', '>']);
            if let Some(keycode) = keymap
                .key_by_name(key)
                .and_then(|keycode| u8::try_from(keycode.raw()).ok())
            {
                *map.entry(keycode).or_insert(0) |= 1 << modifier;
            }
        }
    }
    map.into_iter().collect()
}

/// The keyboard mapping a client may rewrite (ChangeKeyboardMapping), as core
/// X11 and as XKB see it. Both are made from the same keys, so they agree.
/// Key events carry keycodes only, and modifier state stays xkbcommon's: this
/// is the table a client translates with, which is what the request rewrites.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct XCoreKeyboardMap {
    min_keycode: u8,
    max_keycode: u8,
    width: u8,
    keys: Vec<XkbKeyGroups>,
}

/// Why a ChangeKeyboardMapping was refused: a keycode outside the range,
/// the Value error the protocol names, carrying the first keycode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum XKeyboardMapRefusal {
    KeycodeOutOfRange(u8),
}

impl XCoreKeyboardMap {
    pub fn from_snapshot(snapshot: &XkbKeymapSnapshot) -> Self {
        let mut map = Self {
            min_keycode: snapshot.min_keycode,
            max_keycode: snapshot.max_keycode,
            width: 0,
            keys: snapshot.keys.clone(),
        };
        map.width = map.needed_width();
        map
    }

    /// The most groups any key has.
    fn groups(&self) -> usize {
        self.keys.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// As in Xorg: room for the widest key of each group.
    fn needed_width(&self) -> u8 {
        let groups = self.groups();
        let widest = |group: usize| {
            self.keys
                .iter()
                .filter_map(|key| shown_group(key, group))
                .map(|group| group.keysyms.len())
                .max()
                .unwrap_or(0)
        };
        let second = if groups < 2 { 2 } else { widest(1).max(2) };
        let width = widest(0).max(2) + second + (2..groups).map(widest).sum::<usize>();
        u8::try_from(width).unwrap_or(u8::MAX)
    }

    pub const fn keysyms_per_keycode(&self) -> u8 {
        self.width
    }

    pub fn core_mapping(&self, first_keycode: u8, count: u8) -> Vec<u32> {
        let first = usize::from(first_keycode.saturating_sub(self.min_keycode));
        let groups = self.groups();
        (first..first + usize::from(count))
            .flat_map(|index| self.row(index, groups))
            .collect()
    }

    /// Every key from the lowest keycode up, as the XKB map reports it.
    pub fn xkb_keys(&self) -> &[XkbKeyGroups] {
        &self.keys
    }

    /// One key's core row, as wide as the map: the first two levels of group
    /// 1, the first two of group 2, the further levels of each, and then
    /// groups 3 and 4 whole. A key of one group has it as every group.
    fn row(&self, index: usize, groups: usize) -> Vec<u32> {
        let mut row = Vec::new();
        if let Some(key) = self.keys.get(index).filter(|key| !key.is_empty()) {
            let pair = [0, 1].map(|group| shown_group(key, group));
            for group in pair {
                let at = |level| group.and_then(|group| group.keysyms.get(level));
                row.extend((0..2).map(|level| at(level).copied().unwrap_or(0)));
            }
            for group in pair.into_iter().flatten() {
                row.extend(group.keysyms.iter().skip(2));
            }
            for group in (2..groups).filter_map(|group| shown_group(key, group)) {
                row.extend(&group.keysyms);
            }
        }
        row.resize(usize::from(self.width), 0);
        row
    }

    /// ChangeKeyboardMapping: `count` rows from `first_keycode`, each
    /// `per_keycode` keysyms; the map widens to the widest row written.
    pub fn change(
        &mut self,
        first_keycode: u8,
        per_keycode: u8,
        keysyms: &[u32],
    ) -> Result<u8, XKeyboardMapRefusal> {
        let count =
            u8::try_from(keysyms.len() / usize::from(per_keycode.max(1))).unwrap_or(u8::MAX);
        let last = u16::from(first_keycode) + u16::from(count) - u16::from(count > 0);
        if first_keycode < self.min_keycode || last > u16::from(self.max_keycode) {
            return Err(XKeyboardMapRefusal::KeycodeOutOfRange(first_keycode));
        }
        self.width = self.width.max(per_keycode);
        let groups = self.groups();
        for (offset, chunk) in keysyms.chunks(usize::from(per_keycode.max(1))).enumerate() {
            let index = usize::from(first_keycode - self.min_keycode) + offset;
            let mut row = chunk.to_vec();
            row.resize(usize::from(self.width), 0);
            // A row can be too narrow to show a repeated group whole, so one
            // written back as it was read must not be read as new groups. Xorg
            // does read it so.
            if row != self.row(index, groups) {
                self.keys[index] = rewritten_key(&row, &self.keys[index]);
            }
        }
        self.width = self.width.max(self.needed_width());
        Ok(count)
    }
}

/// The group a key shows as the given one in a core row.
fn shown_group(key: &XkbKeyGroups, group: usize) -> Option<&XkbKeyGroup> {
    key.get(if key.len() == 1 { 0 } else { group })
}

/// The key a written core row means. As in Xorg, a group that had more than
/// two levels keeps their number and its type, any other gets two levels and
/// the type its symbols call for.
fn rewritten_key(row: &[u32], before: &XkbKeyGroups) -> XkbKeyGroups {
    let wide = |group: usize| {
        before
            .get(group)
            .filter(|group| group.keysyms.len() > 2)
            .map(|group| (group.key_type, group.keysyms.len()))
    };
    let at = |index: usize| row.get(index).copied().unwrap_or(0);
    let mut rest = 4;
    let mut key: XkbKeyGroups = (0..MAX_GROUPS as usize)
        .map(|group| {
            let levels = wide(group).map_or(2, |(_, levels)| levels);
            let mut keysyms = Vec::with_capacity(levels);
            if group < 2 {
                keysyms.extend([at(group * 2), at(group * 2 + 1)]);
            }
            while keysyms.len() < levels {
                keysyms.push(at(rest));
                rest += 1;
            }
            match wide(group) {
                Some((key_type, _)) => XkbKeyGroup { key_type, keysyms },
                None => two_level_group(keysyms[0], keysyms[1]),
            }
        })
        .collect();
    while key
        .last()
        .is_some_and(|group| group.keysyms.iter().all(|&keysym| keysym == 0))
    {
        key.pop();
    }
    if key.windows(2).all(|pair| pair[0] == pair[1]) {
        key.truncate(1);
    }
    key
}

/// The group two symbols make, by the core protocol's rules: a lone letter
/// stands for both of its cases.
fn two_level_group(base: u32, shifted: u32) -> XkbKeyGroup {
    let (lower, upper) = cases(base);
    let (key_type, keysyms) = if lower != upper && shifted == 0 {
        (ALPHABETIC, vec![lower, upper])
    } else if lower != upper && (base, shifted) == (lower, upper) {
        (ALPHABETIC, vec![base, shifted])
    } else if shifted == 0 {
        (ONE_LEVEL, vec![base])
    } else if [base, shifted].iter().any(|&keysym| is_keypad(keysym)) {
        (KEYPAD, vec![base, shifted])
    } else {
        (TWO_LEVEL, vec![base, shifted])
    };
    XkbKeyGroup { key_type, keysyms }
}

/// The lower and upper case of a keysym; twice itself if it has none.
fn cases(keysym: u32) -> (u32, u32) {
    let letter = char::from_u32(xkb::keysym_to_utf32(xkb::Keysym::new(keysym)));
    let one = |mut mapped: Box<dyn Iterator<Item = char>>| match (mapped.next(), mapped.next()) {
        (Some(only), None) => xkb::utf32_to_keysym(u32::from(only)).raw(),
        _ => keysym,
    };
    match letter.filter(|letter| letter.is_alphabetic()) {
        Some(letter) => (
            one(Box::new(letter.to_lowercase())),
            one(Box::new(letter.to_uppercase())),
        ),
        None => (keysym, keysym),
    }
}

/// KP_Space to KP_Equal, and the vendor keypad block.
fn is_keypad(keysym: u32) -> bool {
    matches!(keysym, 0xff80..=0xffbd | 0x1100_0000..=0x1100_ffff)
}
