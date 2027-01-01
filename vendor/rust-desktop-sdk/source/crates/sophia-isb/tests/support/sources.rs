use super::*;
use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
use std::{
    fs::File,
    os::{fd::AsRawFd, unix::fs::FileExt},
};

fn source(size: usize) -> File {
    let file = File::from(memfd_create("source", MemfdFlags::ALLOW_SEALING).unwrap());
    file.set_len(size as u64).unwrap();
    let seals = SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL;
    fcntl_add_seals(&file, seals).unwrap();
    file
}

fn mappings() -> usize {
    let maps = fs::read_to_string("/proc/self/maps").unwrap();
    maps.matches("/memfd:source").count()
}

#[test]
fn a_list_has_one_spelling() {
    assert_eq!(parse("3"), Some(vec![3]));
    assert_eq!(parse("9,3,2147483647"), Some(vec![9, 3, i32::MAX]));
    for bad in [
        "",
        ",",
        "3,",
        ",3",
        "3,,4",
        "3 ,4",
        " 3",
        "3, 4",
        "+3",
        "-3",
        "03",
        "0x3",
        "2",
        "0",
        "3,3",
        "3,4,3",
        "3,4,5,6",
        "2147483648",
        "3;4",
        "3\n",
        "a",
    ] {
        assert_eq!(parse(bad), None, "{bad:?}");
    }
}

/// One test for every mapping, because it counts those of the process.
#[test]
fn every_source_is_mapped_once_or_none_is() {
    let [one, two] = [(); 2].map(|()| source(ExclusivePanel::CAPACITY));
    let list = format!("{},{}", two.as_raw_fd(), one.as_raw_fd());
    // SAFETY: nothing else maps these files.
    let mut sources = unsafe { inherit(&list) }.unwrap();
    assert_eq!((sources.len(), mappings()), (2, 2));
    for (at, source) in sources.iter_mut().enumerate() {
        source.pixels_mut()[ExclusivePanel::CAPACITY - 1] = at as u8 + 1;
    }
    for (file, expected) in [(&two, 1), (&one, 2)] {
        let mut last = [0];
        let at = ExclusivePanel::CAPACITY as u64 - 1;
        file.read_exact_at(&mut last, at).unwrap();
        assert_eq!(last, [expected]);
    }
    drop(sources);
    assert_eq!(mappings(), 0);

    let again = one.try_clone().unwrap();
    // The picture limit is smaller than a source, and is no size for one.
    let small = source(2 << 20);
    for bad in [&again, &small, &File::open("/dev/null").unwrap()] {
        let list = format!("{},{}", one.as_raw_fd(), bad.as_raw_fd());
        // SAFETY: as above.
        assert!(unsafe { inherit(&list) }.is_err());
        assert_eq!(mappings(), 0);
    }
}

/// Runs itself again with each environment.
#[test]
fn the_launch_names_the_list_and_no_single_source() {
    const CHILD: &str = "SOURCES_TEST_CHILD";
    if let Ok(expected) = env::var(CHILD) {
        assert_eq!(env::var(LIST).ok().is_some(), expected != "absent");
        // SAFETY: as above.
        let sources = unsafe { ExclusivePanel::inherit_sources() };
        assert_eq!(sources.map(|s| s.len()).ok(), expected.parse().ok());
        return;
    }
    let file = source(ExclusivePanel::CAPACITY);
    let fd = file.as_raw_fd();
    rustix::io::fcntl_setfd(&file, rustix::io::FdFlags::empty()).unwrap();
    for (list, single, expected) in [
        (Some(fd), None, "1"),
        (Some(fd), Some(fd), "both"),
        (None, Some(fd), "absent"),
        (None, None, "absent"),
    ] {
        let mut child = std::process::Command::new(env::current_exe().unwrap());
        child
            .env_remove(LIST)
            .env_remove(SINGLE)
            .env(CHILD, expected);
        for (name, fd) in [(LIST, list), (SINGLE, single)] {
            if let Some(fd) = fd {
                child.env(name, fd.to_string());
            }
        }
        let name = "the_launch_names_the_list_and_no_single_source";
        let output = child.args([name, "--nocapture"]).output().unwrap();
        assert!(output.status.success(), "{expected}: {output:?}");
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains("1 passed"), "{text}");
    }
}
