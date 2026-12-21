#![cfg(test)]
use super::*;
use std::fs::{self, File};
use std::os::unix::fs::{DirBuilderExt, symlink};

#[test]
fn owner_keyboard_requires_current_node_and_positive_bus_evidence() {
    let root = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("sophia-owner-keyboard-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let class = root.join("class/input");
    fs::create_dir_all(&class).unwrap();
    let make = |name: &str| {
        let node = root.join("devices").join(name);
        fs::create_dir_all(node.join("device/id")).unwrap();
        symlink(&node, class.join(node.file_name().unwrap())).unwrap();
        let held = File::from(
            rustix::fs::open(
                &node,
                rustix::fs::OFlags::PATH | rustix::fs::OFlags::CLOEXEC,
                rustix::fs::Mode::empty(),
            )
            .unwrap(),
        );
        (node, held)
    };
    let (node, held) = make("pci/input3/event7");
    assert!(match_keyboard_node(&root, &held, &node).is_none());
    let bus = node.join("device/id/bustype");
    for invalid in ["", "wrong", "0000", "0006", "10000"] {
        fs::write(&bus, invalid).unwrap();
        assert!(match_keyboard_node(&root, &held, &node).is_none());
    }
    fs::write(&bus, "0003\n").unwrap();
    assert_eq!(
        match_keyboard_node(&root, &held, &node).as_deref(),
        Some("event7")
    );
    // A modeled sysfs must not satisfy the real filesystem check.
    assert!(owner_keyboard_name(&held).is_none());
    let (other, other_held) = make("pci/input4/event8");
    fs::write(other.join("device/id/bustype"), "0003").unwrap();
    assert!(match_keyboard_node(&root, &held, &other).is_none());
    assert!(match_keyboard_node(&root, &other_held, &node).is_none());
    for name in [
        "virtual/input9/event9",
        "pci/input5/event",
        "pci/input6/mouse1",
    ] {
        let (path, file) = make(name);
        fs::write(path.join("device/id/bustype"), "0003").unwrap();
        assert!(match_keyboard_node(&root, &file, &path).is_none());
    }
    fs::rename(&node, node.with_file_name("removed")).unwrap();
    fs::create_dir_all(node.join("device/id")).unwrap();
    fs::write(&bus, "0003").unwrap();
    assert!(match_keyboard_node(&root, &held, &node).is_none());
    fs::remove_dir_all(root).unwrap();
}
