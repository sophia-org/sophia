/// Who hears a key press, as Xvfb 21.1 sent it: three nested windows, a > b >
/// c, and what each selects (p core, P XI2, n core do-not-propagate); a fourth
/// selection is on the root, r. One
/// string for the focus on a, b, c and PointerRoot; in it, one answer for the
/// pointer in c, b, a and outside them all.
#[cfg(unix)]
const KEYS_AS_XVFB_SENDS_THEM: [(&str, [&str; 4]); 15] = [
    ("p - -", ["pa pa pa pa", "- - - -", "- - - -", "pa pa pa -"]),
    ("- p -", ["pb pb - -", "pb pb pb pb", "- - - -", "pb pb - -"]),
    ("- - p", ["pc - - -", "pc - - -", "pc pc pc pc", "pc - - -"]),
    ("P - -", ["Pa Pa Pa Pa", "- - - -", "- - - -", "Pa Pa Pa -"]),
    ("- P -", ["Pb Pb - -", "Pb Pb Pb Pb", "- - - -", "Pb Pb - -"]),
    ("- - P", ["Pc - - -", "Pc - - -", "Pc Pc Pc Pc", "Pc - - -"]),
    ("p P -", ["Pb Pb pa pa", "Pb Pb Pb Pb", "- - - -", "Pb Pb pa -"]),
    ("P p -", ["pb pb Pa Pa", "pb pb pb pb", "- - - -", "pb pb Pa -"]),
    ("p - pP", ["Pc pa pa pa", "Pc - - -", "Pc Pc Pc Pc", "Pc pa pa -"]),
    ("p n -", ["pa pa pa pa", "- - - -", "- - - -", "- - pa -"]),
    ("p - n", ["pa pa pa pa", "- - - -", "- - - -", "- pa pa -"]),
    ("P - n", ["Pa Pa Pa Pa", "- - - -", "- - - -", "- Pa Pa -"]),
    ("- - - p", ["- - - -", "- - - -", "- - - -", "pr pr pr pr"]),
    ("- n - p", ["- - - -", "- - - -", "- - - -", "- - pr pr"]),
    ("p n - p", ["pa pa pa pa", "- - - -", "- - - -", "- - pa pr"]),
];

#[cfg(unix)]
#[test]
fn a_key_goes_to_the_window_a_real_server_picks() {
    let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
    let window = |name: char| XResourceId::new(0x20_0000 + u64::from(name), 1);
    let geometry = Rect { x: 0, y: 0, width: 100, height: 100 };
    let mut wrong = Vec::new();
    for (selections, answers) in KEYS_AS_XVFB_SENDS_THEM {
        let mut state = XCoreEventSelectionState::default();
        let mut parent = root;
        let mut xi = Vec::new();
        for (name, letters) in "abc".chars().zip(selections.split(' ')) {
            state.register(window(name), parent, geometry);
            state.observe_mapped(window(name));
            state.update(
                window(name),
                Some(u32::from(letters.contains('p'))),
                Some(u32::from(letters.contains('n'))),
            );
            if letters.contains('P') {
                xi.push(window(name));
            }
            parent = window(name);
        }
        if selections.split(' ').nth(3).is_some() {
            state.update(root, Some(1), None);
        }
        let pointer_root = XResourceId::new(u64::from(crate::X_FOCUS_POINTER_ROOT), 1);
        for (focus, answers) in [window('a'), window('b'), window('c'), pointer_root]
            .into_iter()
            .zip(answers)
        {
            for (pointer, wanted) in "cba-".chars().zip(answers.split(' ')) {
                let at = if pointer == '-' { root } else { window(pointer) };
                state.observe_pointer(window('a'), at, 0, 0, 0, 0, 0);
                let xi_selected = |window| xi.contains(&window);
                let name = |heard| "abc".chars().find(|name| window(*name) == heard).unwrap_or('r');
                let heard = match state.key_delivery(focus, true, &xi_selected) {
                    XKeyDelivery::Window(heard) => format!("p{}", name(heard)),
                    XKeyDelivery::Xi(heard) => format!("P{}", name(heard)),
                    XKeyDelivery::Discard(_) | XKeyDelivery::Unselected => "-".into(),
                };
                if heard != wanted {
                    wrong.push(format!("{selections}: focus {focus:?} pointer {pointer}: {heard}, not {wanted}"));
                }
                // No key of a client that has made its selections waits for more.
                if !state.keyboard_selection_decided(focus, &xi_selected) {
                    wrong.push(format!("{selections}: focus {focus:?} pointer {pointer}: waits"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
}
