#![cfg(test)]
use super::*;
use std::fs;

#[test]
fn missing_duplicate_and_corrupt_events_are_refused() {
    let good = "low 0\nhigh 2\nmax 50\noom 7\noom_kill 3\noom_group_kill 0";
    assert_eq!(counters(good).unwrap(), [2, 50, 7, 3]);
    for input in [
        good.replace("high 2", "high 2\nhigh 2"),
        good.replace("oom 7", "other 7"),
        good.replace("max 50", "max -1"),
    ] {
        assert!(counters(&input).is_err());
    }
}

#[test]
fn local_pressure_is_scoped_and_an_ancestor_stops_both_roles() {
    let root = std::env::temp_dir().join(format!("pixel-pressure-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let monitor = Arc::new(Monitor::new(Instant::now() - FRESH - PERIOD, &root));
    let groups = [None, Some(Native), Some(Shell)].map(|role| {
        let path = root.join(role.map_or("login", Role::name));
        fs::create_dir(&path).unwrap();
        for (key, value) in [
            ("current", "24000000"),
            ("max", "100000000"),
            ("high", "max"),
            ("events.local", "high 3\nmax 0\noom 0\noom_kill 0"),
        ] {
            fs::write(path.join(format!("memory.{key}")), value).unwrap();
        }
        Group::new(path, role)
    });
    let mut obs = Observer {
        monitor: monitor.clone(),
        groups: groups.into(),
        previous: [None; 2],
        last_sample: Duration::ZERO,
    };
    let allowed = || {
        monitor
            .views
            .each_ref()
            .map(|s| s.accepts(monitor.started.elapsed(), NEW_LANE))
    };
    let paused = || {
        monitor
            .critical
            .each_ref()
            .map(|s| s.accepts(monitor.started.elapsed(), 0))
    };
    // Simulate a delayed first observation. A stale interval needs the
    // same four healthy ticks as a lost sample, even without a new event.
    for _ in 0..3 {
        obs.refresh(true);
        assert_eq!(allowed(), [false, false]);
        assert_eq!(paused(), [false, false]);
    }
    obs.refresh(true);
    assert_eq!(allowed(), [true, true]);
    let path = root.join("native");
    assert_eq!(monitor.baseline(&path).unwrap(), Some([0; 3]));
    assert_eq!(monitor.baseline(&root).unwrap(), None);
    fs::write(
        path.join("memory.events.local"),
        "high 3\nmax 4\noom 1\noom_kill 0",
    )
    .unwrap();
    obs.refresh(false);
    assert!(monitor.baseline(&path).is_err());
    assert_eq!(paused(), [true, false]);
    assert!(
        !monitor.critical[Native as usize].accepts(monitor.started.elapsed() + FRESH + PERIOD, 0)
    );
    for _ in 0..4 {
        obs.refresh(true);
    }
    assert_eq!(monitor.baseline(&path).unwrap(), Some([4, 1, 0]));
    // 61 MB headroom. Each job fits alone. Neither concurrent nor
    // just-completed work may spend the same headroom on another role.
    let first = monitor.hold(Native, 40_000_000).unwrap();
    obs.refresh(true);
    assert!(monitor.hold(Shell, 30_000_000).is_err());
    drop(first);
    assert!(monitor.hold(Shell, 30_000_000).is_err());
    obs.refresh(true);
    drop(monitor.hold(Shell, 30_000_000).unwrap());
    fs::write(root.join("native/memory.high"), "24000000").unwrap();
    obs.refresh(false);
    assert_eq!(allowed(), [false, true]);
    fs::write(root.join("native/memory.high"), "max").unwrap();
    for _ in 0..3 {
        obs.refresh(true);
        assert_eq!(allowed(), [false, true]);
    }
    obs.refresh(true);
    assert_eq!(allowed(), [true, true]);
    fs::write(root.join("login/memory.current"), "90000000").unwrap();
    obs.refresh(false);
    assert_eq!(allowed(), [false, false]);
    fs::write(root.join("login/memory.current"), "0").unwrap();
    fs::write(root.join("shell/memory.events.local"), "").unwrap();
    for _ in 0..4 {
        obs.refresh(true);
    }
    assert_eq!(allowed(), [true, false]);
    assert_eq!(paused(), [false, false]);
    // Losing a different sample cannot hide measured intake pressure.
    fs::write(root.join("login/memory.current"), "100000000").unwrap();
    obs.refresh(false);
    assert_eq!(paused(), [true, true]);
    fs::write(root.join("login/memory.current"), "").unwrap();
    obs.refresh(false);
    assert_eq!(paused(), [false, false]);
    assert_eq!(allowed(), [false, false]);
    fs::remove_dir_all(root).unwrap();
}
