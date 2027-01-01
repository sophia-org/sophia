use sophia_config::{ConfigParseError, KdlField, replace_kdl_value, set_kdl_property};

const PROFILE: &str = r##"// My desktop. Schöne Grüße, 日本語 🎨
schema 1

session {
    /* the fallback */
    wallpaper "*" color="#05102d"
    // wallpaper "DP-9" color="#000000"
    wallpaper   "DP-2" image = "/home/me/Bilder/Müggelsee 🌊.png" mode=fit \
        color=(rgb)"#203Cff"   // the lake
    /- wallpaper "DP-3" color="#111111"
    wallpaper "DP-4" /- mode="exact" color="#010203" mode="fill";wallpaper "DP-5" color="#040506"
}
shortcut {
    bind "Super+Return" "session:spawn-terminal"
    bind "Super+e" { exec "thunar" "--daemon"; }
    bind "Super+x" "policy:close" hold-ms=500
}
palette {
	accent	"#70b7ff"; warning r="ff" "#ffaa00"
    opacity 0.85
}
shell { enabled #true; panel 24; }
// no newline at the end"##;

/// The edit changes only `old`, which is in the text once.
#[track_caller]
fn changes(path: &[(&str, usize)], field: KdlField<'_>, value: &str, old: &str, new: &str) {
    assert_eq!(PROFILE.matches(old).count(), 1, "{old} is not unique");
    assert_eq!(
        replace_kdl_value(PROFILE, path, field, value).unwrap(),
        PROFILE.replace(old, new)
    );
}

#[track_caller]
fn refuses(text: &str, path: &[(&str, usize)], field: KdlField<'_>, value: &str) {
    let result = replace_kdl_value(text, path, field, value);
    assert!(result.is_err(), "{result:?}");
}

#[test]
fn wallpaper_values_change_in_place() {
    use KdlField::{Argument, Property};
    let lake = &[("session", 0), ("wallpaper", 1)];
    changes(
        lake,
        Property("image"),
        r##""/home/me/Été ☀.webp""##,
        "/home/me/Bilder/Müggelsee 🌊.png",
        "/home/me/Été ☀.webp",
    );
    changes(
        lake,
        Property("mode"),
        r#""stretch""#,
        "mode=fit",
        "mode=\"stretch\"",
    );
    changes(lake, Argument(0), r#""HDMI-A-1""#, "DP-2", "HDMI-A-1");
    // The type annotation, the line continuation and the comment stay.
    changes(
        lake,
        Property("color"),
        r##""#ffffff""##,
        "#203Cff",
        "#ffffff",
    );
    changes(
        &[("session", 0), ("wallpaper", 0)],
        Property("color"),
        r##""#ABCDEF""##,
        "#05102d",
        "#ABCDEF",
    );
}

#[test]
fn disabled_nodes_and_values_do_not_count() {
    let second = &[("session", 0), ("wallpaper", 2)];
    changes(
        second,
        KdlField::Property("mode"),
        "exact",
        "\"fill\"",
        "exact",
    );
    changes(
        &[("session", 0), ("wallpaper", 3)],
        KdlField::Property("color"),
        r##""#999999""##,
        "#040506",
        "#999999",
    );
    refuses(
        PROFILE,
        &[("session", 0), ("wallpaper", 4)],
        KdlField::Property("color"),
        "x",
    );
}

#[test]
fn shortcuts_change_in_place() {
    use KdlField::{Argument, Property};
    changes(
        &[("shortcut", 0), ("bind", 0)],
        Argument(0),
        r#""Super+t""#,
        "Super+Return",
        "Super+t",
    );
    changes(
        &[("shortcut", 0), ("bind", 1), ("exec", 0)],
        Argument(1),
        r##"#"say "hi""#"##,
        "\"--daemon\"",
        r##"#"say "hi""#"##,
    );
    changes(
        &[("shortcut", 0), ("bind", 2)],
        Property("hold-ms"),
        "750",
        "500",
        "750",
    );
}

#[test]
fn palette_and_plain_values_change_in_place() {
    use KdlField::Argument;
    let accent = &[("palette", 0), ("accent", 0)];
    changes(accent, Argument(0), r##""#ff0000""##, "#70b7ff", "#ff0000");
    // The property before it is not an argument.
    let warning = &[("palette", 0), ("warning", 0)];
    changes(warning, Argument(0), r##""#ffbb00""##, "#ffaa00", "#ffbb00");
    changes(
        &[("palette", 0), ("opacity", 0)],
        Argument(0),
        "1",
        "0.85",
        "1",
    );
    changes(
        &[("shell", 0), ("enabled", 0)],
        Argument(0),
        "#false",
        "#true",
        "#false",
    );
    changes(&[("shell", 0), ("panel", 0)], Argument(0), "32", "24", "32");
}

#[test]
fn line_endings_and_a_byte_order_mark_survive() {
    let text = "\u{feff}a {\r\n\tb \"é\" c=1 // é\r\n}\r\n";
    let edit = |field, value| replace_kdl_value(text, &[("a", 0), ("b", 0)], field, value);
    assert_eq!(
        edit(KdlField::Property("c"), "2").unwrap(),
        text.replace('1', "2")
    );
    assert_eq!(
        edit(KdlField::Argument(0), "\"ü\"").unwrap(),
        text.replacen("\"é\"", "\"ü\"", 1)
    );
}

#[test]
fn the_same_value_leaves_the_text_as_it_was() {
    let path = &[("session", 0), ("wallpaper", 1)];
    let same = replace_kdl_value(PROFILE, path, KdlField::Property("mode"), "fit");
    assert_eq!(same.unwrap(), PROFILE);
}

#[test]
fn many_lines_are_one_value() {
    let old = "note \"\"\"\n  one\n  two\n  \"\"\" // kept\nnext 1";
    let field = KdlField::Argument(0);
    let short = replace_kdl_value(old, &[("note", 0)], field, "\"x\"").unwrap();
    assert_eq!(short, "note \"x\" // kept\nnext 1");
    let long = "\"\"\"\n  one\n  two\n  \"\"\"";
    assert_eq!(
        replace_kdl_value(&short, &[("note", 0)], field, long).unwrap(),
        old
    );
}

#[test]
fn quoted_names_are_the_same_names() {
    let text = "\"a b\" 1\n\"node\" \"key\"=1 key2=2\nnode key=3";
    let edit = |path, field| replace_kdl_value(text, path, field, "9").unwrap();
    assert_eq!(
        edit(&[("a b", 0)], KdlField::Argument(0)),
        text.replacen('1', "9", 1)
    );
    assert_eq!(
        edit(&[("node", 0)], KdlField::Property("key")),
        text.replace("\"key\"=1", "\"key\"=9")
    );
    assert_eq!(
        edit(&[("node", 1)], KdlField::Property("key")),
        text.replace('3', "9")
    );
}

#[test]
fn only_one_literal_is_a_value() {
    for bad in [
        "",
        " ",
        " 1",
        "1 ",
        "1 2",
        "1;",
        "1\n",
        "1\nadmin #true",
        "1; admin #true",
        "1 }\nadmin { on",
        "1 // note",
        "1 /* note */",
        "/* note */ 1",
        "/- 1 2",
        "\\\n1",
        "a=1",
        "(rgb)1",
        "{ a; }",
        "1 { a; }",
        "\"open",
        "\"a\"b",
        "\"a\" b=\"c\"",
        "true",
        "null",
        "#maybe",
        "a\"b",
        "\"\u{202e}\"",
        "\"a\nb\"",
    ] {
        for (path, field) in [
            (&[("shell", 0), ("panel", 0)], KdlField::Argument(0)),
            (
                &[("shortcut", 0), ("bind", 2)],
                KdlField::Property("hold-ms"),
            ),
        ] {
            refuses(PROFILE, path, field, bad);
        }
    }
}

#[test]
fn numbers_that_do_not_fit_are_refused() {
    let panel = &[("shell", 0), ("panel", 0)];
    let field = KdlField::Argument(0);
    let most = i128::MAX.to_string();
    assert!(replace_kdl_value(PROFILE, panel, field, &most).is_ok());
    for bad in [
        "170141183460469231731687303715884105728",
        "0xffffffffffffffffffffffffffffffff",
        "1e999",
        "-1e999",
    ] {
        refuses(PROFILE, panel, field, bad);
    }
}

#[test]
fn repeated_properties_are_refused() {
    let text = "a mode=\"fit\" other=1 mode=\"fill\"";
    refuses(text, &[("a", 0)], KdlField::Property("mode"), "\"exact\"");
    assert_eq!(
        replace_kdl_value(text, &[("a", 0)], KdlField::Property("other"), "2").unwrap(),
        text.replace('1', "2")
    );
}

#[test]
fn missing_places_are_refused() {
    use KdlField::{Argument, Property};
    let wallpaper: &[_] = &[("session", 0), ("wallpaper", 0)];
    refuses(PROFILE, &[], Argument(0), "1");
    refuses(PROFILE, &[("session", 1)], Argument(0), "1");
    refuses(PROFILE, &[("session", 0)], Argument(0), "1");
    refuses(PROFILE, &[("wallpaper", 0)], Argument(0), "1");
    refuses(PROFILE, &[("schema", 0), ("a", 0)], Argument(0), "1");
    refuses(
        PROFILE,
        &[("Session", 0), ("wallpaper", 0)],
        Argument(0),
        "1",
    );
    refuses(PROFILE, wallpaper, Argument(1), "1");
    refuses(PROFILE, wallpaper, Argument(usize::MAX), "1");
    refuses(
        PROFILE,
        &[("session", 0), ("wallpaper", usize::MAX)],
        Argument(0),
        "1",
    );
    // Nothing is added, so a property must already be there.
    refuses(PROFILE, wallpaper, Property("mode"), "1");
}

#[test]
fn a_damaged_file_is_not_edited() {
    for text in ["a 1 {", "a 1\nb \"open", "a 1\nb true"] {
        assert!(matches!(
            replace_kdl_value(text, &[("a", 0)], KdlField::Argument(0), "2"),
            Err(ConfigParseError::Syntax(_))
        ));
    }
}

/// Adding `mode="fit"` to the node turns the first text into the second.
#[track_caller]
fn adds(path: &[(&str, usize)], before: &str, after: &str) {
    assert_eq!(
        set_kdl_property(before, path, "mode", "\"fit\"").unwrap(),
        after
    );
}

#[test]
fn a_missing_property_goes_after_the_last_value() {
    let a = &[("a", 0)];
    for (before, after) in [
        ("a", "a mode=\"fit\""),
        ("a 1", "a 1 mode=\"fit\""),
        ("a 1;b 2", "a 1 mode=\"fit\";b 2"),
        ("a 1  // é", "a 1 mode=\"fit\"  // é"),
        ("a // note\nb", "a mode=\"fit\" // note\nb"),
        (
            "a 1 /* note */ { b; }",
            "a 1 mode=\"fit\" /* note */ { b; }",
        ),
        ("a{b}", "a mode=\"fit\"{b}"),
        (
            "a x=(t)\"é\"{\r\n\tb\r\n}\r\n",
            "a x=(t)\"é\" mode=\"fit\"{\r\n\tb\r\n}\r\n",
        ),
        ("(t)\"a\" 1", "(t)\"a\" 1 mode=\"fit\""),
        ("\u{feff}a\t1\t\n", "\u{feff}a\t1 mode=\"fit\"\t\n"),
        (
            "a 1 \\\n  x=2 \\ // more\n  y=3\n",
            "a 1 \\\n  x=2 \\ // more\n  y=3 mode=\"fit\"\n",
        ),
        // A disabled property is not the property.
        ("a 1 /- mode=\"fill\"", "a 1 mode=\"fit\" /- mode=\"fill\""),
        ("a /- 1 /- { b; }", "a mode=\"fit\" /- 1 /- { b; }"),
        ("a /- 1 2 /- 3", "a /- 1 2 mode=\"fit\" /- 3"),
        // Only the named node gets it.
        ("/- a 1\na 2\na 3", "/- a 1\na 2 mode=\"fit\"\na 3"),
    ] {
        adds(a, before, after);
    }
}

#[test]
fn a_wallpaper_row_gains_a_mode_and_an_image() {
    let fallback = &[("session", 0), ("wallpaper", 0)];
    let row = "wallpaper \"*\" color=\"#05102d\"";
    let with_mode = PROFILE.replace(row, &format!("{row} mode=\"fit\""));
    adds(fallback, PROFILE, &with_mode);
    let image = "\"/home/me/Müggelsee 🌊.png\"";
    assert_eq!(
        set_kdl_property(&with_mode, fallback, "image", image).unwrap(),
        PROFILE.replace(row, &format!("{row} mode=\"fit\" image={image}"))
    );
    // The next row starts on the same line.
    let row = "wallpaper \"DP-5\" color=\"#040506\"";
    adds(
        &[("session", 0), ("wallpaper", 3)],
        PROFILE,
        &PROFILE.replace(row, &format!("{row} mode=\"fit\"")),
    );
    let bind = "bind \"Super+e\"";
    assert_eq!(
        set_kdl_property(PROFILE, &[("shortcut", 0), ("bind", 1)], "hold-ms", "500").unwrap(),
        PROFILE.replace(bind, &format!("{bind} hold-ms=500"))
    );
}

#[test]
fn a_present_property_is_replaced_in_place() {
    let lake = &[("session", 0), ("wallpaper", 1)];
    adds(lake, PROFILE, &PROFILE.replace("mode=fit", "mode=\"fit\""));
    assert_eq!(
        set_kdl_property(PROFILE, lake, "color", "\"#ffffff\"").unwrap(),
        PROFILE.replace("#203Cff", "#ffffff")
    );
    adds(&[("a", 0)], "a \"mode\" = 1 2", "a \"mode\" = \"fit\" 2");
}

#[test]
fn a_property_is_not_set_when_anything_is_wrong() {
    let a = &[("a", 0)];
    #[track_caller]
    fn fails(text: &str, path: &[(&str, usize)], name: &str, value: &str) {
        let result = set_kdl_property(text, path, name, value);
        assert!(result.is_err(), "{result:?}");
    }
    fails("a mode=1 mode=2", a, "mode", "3");
    for name in [
        "",
        " ",
        "a b",
        " b",
        "b ",
        "b=1 c",
        "b;c",
        "1 b",
        "/- b",
        "(t)b",
        "\"b\"",
        "true",
        "null",
        "#true",
        "1",
        "b\nc",
        "b{",
        "b//",
        "b\\",
        "b\"",
        "é\u{202e}",
    ] {
        fails("a 1", a, name, "2");
        fails("a b=1 true=1", a, name, "2");
    }
    for value in [
        "",
        " 1",
        "1 ",
        "1 2",
        "1;",
        "1\nadmin #true",
        "1 // x",
        "(t)1",
        "b=1",
        "{ b; }",
        "true",
        "\"b",
        "1e999",
    ] {
        fails("a 1", a, "mode", value);
        fails("a mode=1", a, "mode", value);
    }
    // No node is added.
    fails("a 1", &[], "mode", "1");
    fails("a 1", &[("a", 1)], "mode", "1");
    fails("a 1", &[("b", 0)], "mode", "1");
    fails("a 1", &[("a", 0), ("b", 0)], "mode", "1");
    fails("a {}", &[("a", 0), ("b", 0)], "mode", "1");
    for text in ["a 1 {", "a 1\nb \"open", "a true"] {
        fails(text, a, "mode", "1");
    }
}
