use std::fs;
use std::sync::mpsc::TryRecvError;
use std::thread;
use std::time::{Duration, Instant};

use sophia_config::{ConfigWatchEvent, ConfigWatcher};

#[test]
fn watches_parent_directory_across_atomic_replacement() {
    let root = std::env::temp_dir().join(format!("sophia-config-watch-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).expect("remove stale watch test directory");
    }
    fs::create_dir(&root).expect("create watch test directory");
    let path = root.join("config.kdl");
    fs::write(&path, "schema 2\n").expect("write initial config");
    let watcher = ConfigWatcher::spawn(&path).expect("start watcher");

    let replacement = root.join(".config.kdl.next");
    fs::write(&replacement, "schema 2\ndiagnostics verbose=#true\n").expect("write replacement");
    fs::rename(&replacement, &path).expect("atomically replace config");

    wait_for_change(&watcher);
    drop(watcher);
    fs::remove_dir_all(root).expect("remove watch test directory");
}

fn wait_for_change(watcher: &ConfigWatcher) {
    let deadline = Instant::now() + Duration::from_secs(3);
    let event = loop {
        match watcher.try_recv() {
            Ok(event) => break event,
            Err(TryRecvError::Empty) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(error) => panic!("watcher failed before event: {error}"),
        }
    };

    assert!(matches!(
        event,
        ConfigWatchEvent::Changed | ConfigWatchEvent::Overflow
    ));
}

#[cfg(target_os = "linux")]
mod sources {
    use super::*;
    use std::path::PathBuf;

    fn folder(case: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("watch-{case}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        root
    }

    fn quiet(watcher: &ConfigWatcher) {
        thread::sleep(Duration::from_millis(250));
        assert_eq!(watcher.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn first_save_and_file_replacement_do_not_need_a_preexisting_profile() {
        let root = folder("first");
        let parent = root.join(".config/sophia");
        let path = parent.join("desktop.kdl");
        assert!(ConfigWatcher::spawn(&path).is_err());
        let watcher = ConfigWatcher::spawn_user_profile(&path).unwrap();
        assert!(!root.join(".config").exists());
        fs::write(root.join("desktop.kdl"), "unrelated").unwrap();
        quiet(&watcher);
        fs::create_dir_all(&parent).unwrap();
        fs::write(&path, "first").unwrap();
        wait_for_change(&watcher);
        let next = parent.join("desktop.tmp");
        fs::write(&next, "second").unwrap();
        quiet(&watcher);
        fs::rename(&next, &path).unwrap();
        wait_for_change(&watcher);
        fs::remove_file(&path).unwrap();
        wait_for_change(&watcher);
        fs::write(&path, "third").unwrap();
        wait_for_change(&watcher);
        drop(watcher);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn follows_recreated_parents_and_drops_the_moved_directory() {
        let root = folder("parents");
        let parent = root.join("config/sophia");
        let path = parent.join("desktop.kdl");
        fs::create_dir_all(&parent).unwrap();
        let watcher = ConfigWatcher::spawn_user_profile(&path).unwrap();
        assert!(!path.exists());
        fs::write(&path, "first").unwrap();
        wait_for_change(&watcher);
        fs::rename(root.join("config"), root.join("old")).unwrap();
        wait_for_change(&watcher);
        fs::write(root.join("old/sophia/desktop.kdl"), "stale").unwrap();
        quiet(&watcher);
        fs::create_dir_all(&parent).unwrap();
        fs::write(&path, "second").unwrap();
        wait_for_change(&watcher);
        fs::remove_dir_all(&parent).unwrap();
        wait_for_change(&watcher);
        let ready = root.join("ready");
        fs::create_dir(&ready).unwrap();
        fs::write(ready.join("desktop.kdl"), "third").unwrap();
        fs::rename(ready, &parent).unwrap();
        wait_for_change(&watcher);
        fs::write(&path, "fourth").unwrap();
        wait_for_change(&watcher);
        drop(watcher);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn one_group_matches_the_directory_and_name_and_coalesces_saves() {
        let root = folder("sources");
        let main = root.join("desktop.kdl");
        let part = root.join("parts/theme.kdl");
        let other = root.join("keys.kdl");
        let paths = [main.clone(), part.clone(), other.clone(), main.clone()];
        let watcher = ConfigWatcher::spawn_sources(&paths).unwrap();
        fs::create_dir(root.join("parts")).unwrap();
        fs::write(&part, "included").unwrap();
        wait_for_change(&watcher);
        fs::write(root.join("theme.kdl"), "wrong directory").unwrap();
        fs::write(root.join("parts/desktop.kdl"), "wrong directory").unwrap();
        quiet(&watcher);
        for path in [&main, &part, &other] {
            fs::write(path, "save").unwrap();
            wait_for_change(&watcher);
        }
        for _ in 0..10 {
            fs::write(&main, "main").unwrap();
            fs::write(&part, "theme").unwrap();
        }
        wait_for_change(&watcher);
        quiet(&watcher);
        fs::remove_file(&part).unwrap();
        wait_for_change(&watcher);
        // Leave one notification unread while a directory disappears and
        // returns. The worker must rearm even if its queue is already full.
        fs::write(&main, "queued").unwrap();
        thread::sleep(Duration::from_millis(250));
        fs::rename(root.join("parts"), root.join("old-parts")).unwrap();
        fs::create_dir(root.join("parts")).unwrap();
        fs::write(&part, "recreated").unwrap();
        thread::sleep(Duration::from_millis(250));
        wait_for_change(&watcher);
        quiet(&watcher);
        for path in [&part, &main] {
            fs::write(path, "after rearm").unwrap();
            wait_for_change(&watcher);
        }
        drop(watcher);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn source_count_is_bounded_before_starting_a_worker() {
        let path = PathBuf::from("/tmp/desktop.kdl");
        assert!(ConfigWatcher::spawn_sources(&[]).is_err());
        let mut paths = vec![path.clone(); sophia_config::DESKTOP_PROFILE_MAX_FILES + 1];
        drop(ConfigWatcher::spawn_sources(&paths).unwrap());
        paths.push(path);
        assert!(ConfigWatcher::spawn_sources(&paths).is_err());
    }
}
