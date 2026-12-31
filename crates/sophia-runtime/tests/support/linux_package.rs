//! The package selects precise ABI names before any dependency is opened.
#![cfg(test)]
use super::*;

const OUTPUT: &str = "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-example";
const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn list() -> String {
    format!(
        "program {HASH}\nloader {HASH} {OUTPUT}/lib/ld-linux-x86-64.so.2\nlibrary {HASH} {OUTPUT}/lib/libc.so.6\n"
    )
}

#[test]
fn one_loader_and_unique_absolute_targets_under_the_store() {
    let mut text = list();
    let font = format!("font {HASH} {OUTPUT}/regular/DejaVuSans.ttf\n");
    text.push_str(&font);
    let package = Manifest::parse(&text).unwrap();
    assert_eq!(package.program, HASH);
    assert_eq!(package.libraries.len(), 1);
    assert_eq!(package.fonts.len(), 1);
    assert!(Manifest::parse(&(text.clone() + &font)).is_err());
    assert!(
        Manifest::parse(
            &(text.clone() + &format!("loader {HASH} {OUTPUT}-second/lib/ld-linux-x86-64.so.2\n"))
        )
        .is_err()
    );
    for malformed in [
        text.replace("/lib/libc", "/lib/../lib/libc"),
        text.replace("/lib/libc", "//lib/libc"),
        text.replace("/lib/libc", "/lib/./libc"),
        text.replace("/lib/libc", "/lib/libc *"),
        text.replace(OUTPUT, "/usr"),
        text.replace(OUTPUT, "relative"),
        text.replace("loader ", "binary "),
        text.replace("library ", "font "),
        text.replace(".ttf", ".conf"),
        text.replace(HASH, "0123"),
        text.replace(HASH, &"z".repeat(64)),
        text.trim_end().to_owned(),
        text.lines().take(2).map(|l| format!("{l}\n")).collect(),
    ] {
        assert!(Manifest::parse(&malformed).is_err(), "{malformed}");
    }
}

#[test]
fn limit_each_class_before_pinning_anything() {
    let mut text = list();
    for i in 1..96 {
        text.push_str(&format!("library {HASH} {OUTPUT}/lib/lib{i}.so\n"));
    }
    for i in 0..16 {
        text.push_str(&format!("font {HASH} {OUTPUT}/sans/name{i}.ttf\n"));
    }
    assert!(Manifest::parse(&text).is_ok());
    for more in [
        format!("font {HASH} {OUTPUT}/more/extra.ttf"),
        format!("library {HASH} {OUTPUT}/lib/libextra.so"),
    ] {
        assert!(Manifest::parse(&format!("{text}{more}\n")).is_err());
    }
}

#[test]
#[ignore = "requires the disposable guest's root-installed package and three damaged copies"]
fn a_changed_program_hash_font_hash_or_writable_list_refuses_the_package() {
    let open = |name: &str| image(&Path::new("/usr/bin").join(name), 0).unwrap();
    let valid = load(&open("shell-test"), Scope::Shell).unwrap().unwrap();
    assert!(!valid.fonts.is_empty());
    for name in ["bad-font", "bad-program"] {
        let result = load(&open(name), Scope::Shell);
        assert!(
            matches!(result, Err(Error::Spawn(ref message)) if message.contains("invalid Linux runtime list")),
            "{name}"
        );
    }
    assert!(matches!(
        load(&open("bad-mode"), Scope::Shell),
        Err(Error::InvalidExecutable(path)) if path == Path::new("/usr/bin/bad-mode.sophia-runtime")
    ));
}
