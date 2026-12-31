use super::*;

#[test]
fn mountinfo_keeps_flags_and_unescapes_the_mount_point() {
    let line = br"36 35 98:0 /mnt1 /mnt\0402\134x ro,noexec,relatime master:1 - ext3 /dev/r rw";
    let flags = MountFlags::RDONLY | MountFlags::NOEXEC | MountFlags::RELATIME;
    assert_eq!(mountinfo(line), [(36, PathBuf::from(r"/mnt 2\x"), flags)]);
    assert_eq!(mountinfo(b"\nshort line\n"), []);
}
