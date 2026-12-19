use xkbcommon::xkb;

/// Each focus owner has independent XKB and composition state.
pub struct TextKeyboard {
    state: xkb::State,
    compose: Option<xkb::compose::State>,
}
/// The launcher continues to use only its semantic edit interface.
pub type LauncherKeyboard = TextKeyboard;

pub struct MappedTextKey {
    pub keysym: u32,
    pub modifiers: u16,
    pub text: Option<String>,
    pub repeatable: bool,
}

impl TextKeyboard {
    pub fn new(
        rules: &str,
        model: &str,
        layout: &str,
        variant: &str,
        options: &str,
        locale: &std::ffi::OsStr,
    ) -> Result<Self, &'static str> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(
            &context,
            rules,
            model,
            layout,
            variant,
            Some(options.to_owned()),
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .ok_or("launcher keymap unavailable")?;
        let compose =
            xkb::compose::Table::new_from_locale(&context, locale, xkb::compose::COMPILE_NO_FLAGS)
                .ok()
                .map(|table| xkb::compose::State::new(&table, xkb::compose::STATE_NO_FLAGS));
        Ok(Self {
            state: xkb::State::new(&keymap),
            compose,
        })
    }
    /// Keep compose state within one opening, including candidate/focus refresh.
    /// Grant/output/opening replacement must not commit a previous dead key.
    pub fn synchronize_native_focus(
        &mut self,
        capture: &mut super::LauncherCapture,
        binding: Option<sophia_protocol::NativeLauncherBinding>,
    ) {
        let owner = |b: sophia_protocol::NativeLauncherBinding| (b.grant, b.output, b.opening);
        if capture.native_binding().map(owner) != binding.map(owner)
            && let Some(compose) = self.compose.as_mut()
        {
            compose.reset();
        }
        capture.present_native(binding);
    }

    pub fn command_modifier_active(&self) -> bool {
        [xkb::MOD_NAME_CTRL, xkb::MOD_NAME_ALT, xkb::MOD_NAME_LOGO]
            .iter()
            .any(|name| {
                self.state
                    .mod_name_is_active(name, xkb::STATE_MODS_EFFECTIVE)
            })
    }

    /// End a keyboard ownership interval whose releases will go elsewhere.
    /// Keep persistent locks and the selected layout, but forget depressed or
    /// latched keys and incomplete composition. A fresh state also removes
    /// XKB's internal press counts, which clearing modifier masks alone cannot.
    pub fn reset_pressed(&mut self) {
        let locked_mods = self.state.serialize_mods(xkb::STATE_MODS_LOCKED);
        let locked_layout = self.state.serialize_layout(xkb::STATE_LAYOUT_LOCKED);
        self.state = xkb::State::new(&self.state.get_keymap());
        self.state
            .update_mask(0, 0, locked_mods, 0, 0, locked_layout);
        if let Some(compose) = self.compose.as_mut() {
            compose.reset();
        }
    }

    /// Observe one physical transition. Repeat uses the resulting mapping
    /// without feeding a second press into XKB or its compose machine.
    pub fn map_text_key(&mut self, keycode: u32, pressed: bool) -> MappedTextKey {
        let key = xkb::Keycode::new(keycode.saturating_add(8));
        let (text, _) = self.observe(keycode, pressed, true);
        let modifiers = [
            xkb::MOD_NAME_SHIFT,
            xkb::MOD_NAME_CTRL,
            xkb::MOD_NAME_ALT,
            xkb::MOD_NAME_LOGO,
            xkb::MOD_NAME_CAPS,
        ]
        .into_iter()
        .enumerate()
        .fold(0, |bits, (bit, name)| {
            bits | (u16::from(
                self.state
                    .mod_name_is_active(name, xkb::STATE_MODS_EFFECTIVE),
            ) << bit)
        });
        MappedTextKey {
            keysym: self.state.key_get_one_sym(key).raw(),
            modifiers,
            text: text.filter(|text| !text.chars().any(char::is_control)),
            repeatable: self.state.get_keymap().key_repeats(key),
        }
    }

    pub fn observe(&mut self, keycode: u32, pressed: bool, active: bool) -> (Option<String>, bool) {
        let key = xkb::Keycode::new(keycode.saturating_add(8));
        self.state.update_key(
            key,
            if pressed {
                xkb::KeyDirection::Down
            } else {
                xkb::KeyDirection::Up
            },
        );
        if !active || !pressed {
            if !active && let Some(compose) = self.compose.as_mut() {
                compose.reset();
            }
            return (None, false);
        }
        let control = self
            .state
            .mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE);
        let alt = self
            .state
            .mod_name_is_active(xkb::MOD_NAME_ALT, xkb::STATE_MODS_EFFECTIVE);
        let logo = self
            .state
            .mod_name_is_active(xkb::MOD_NAME_LOGO, xkb::STATE_MODS_EFFECTIVE);
        if keycode == 1 {
            if let Some(compose) = self.compose.as_mut() {
                compose.reset();
            }
            return (None, false);
        }
        if control || alt || logo {
            return (None, control && !alt && !logo && keycode == 22);
        }
        if let Some(compose) = self.compose.as_mut() {
            compose.feed(self.state.key_get_one_sym(key));
            match compose.status() {
                xkb::compose::Status::Composing => return (None, false),
                xkb::compose::Status::Composed => {
                    let text = compose.utf8();
                    compose.reset();
                    return (text, false);
                }
                xkb::compose::Status::Cancelled => {
                    compose.reset();
                    return (None, false);
                }
                xkb::compose::Status::Nothing => {}
            }
        }
        let text = self.state.key_get_utf8(key);
        ((!text.is_empty()).then_some(text), false)
    }
}
