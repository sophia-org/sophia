#![cfg(test)]
use super::*;
#[test]
fn lib64_uses_only_the_two_supported_usr_targets() {
    for link in ["usr/lib64", "/usr/lib64"] {
        assert_eq!(lib64_target(Some(Path::new(link))), c"usr/lib64");
    }
    for link in ["usr/lib", "/usr/lib", "/private", "usr/../etc"] {
        assert_eq!(lib64_target(Some(Path::new(link))), c"usr/lib");
    }
    assert_eq!(lib64_target(None), c"usr/lib");
}
