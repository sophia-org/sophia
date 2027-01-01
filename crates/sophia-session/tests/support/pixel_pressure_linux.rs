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
fn a_session_max_event_cannot_keep_funded_reads_paused_after_relief() {
    let root = std::env::temp_dir().join(format!("funded-pixel-pressure-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let session = root.join("owner/session");
    fs::create_dir_all(&session).unwrap();
    let usage = |mib: u64| {
        fs::write(session.join("memory.current"), (mib << 20).to_string()).unwrap();
    };
    let events = |hits| {
        fs::write(
            session.join("memory.events.local"),
            format!("high 0\nmax {hits}\noom 0\noom_kill 0\n"),
        )
        .unwrap();
    };
    fs::write(session.join("memory.max"), (3072_u64 << 20).to_string()).unwrap();
    fs::write(session.join("memory.high"), "max").unwrap();
    let monitor = Arc::new(Monitor::new(Instant::now(), &root));
    let mut observer = Observer {
        monitor: monitor.clone(),
        groups: vec![Group::new("session", session.clone(), None)],
        previous: [None; 2],
        last_sample: Duration::ZERO,
    };
    let check = |admit, pause| {
        for role in [Native, Shell] {
            let i = role as usize;
            let now = monitor.started.elapsed();
            assert_eq!(monitor.views[i].accepts(now, NEW_LANE), admit);
            assert_eq!(monitor.critical[i].accepts(now, 0), pause);
        }
    };

    usage(2566);
    events(0);
    observer.refresh(true);
    check(true, false);
    usage(3072);
    events(1);
    observer.refresh(false);
    check(false, true);
    // The hard counter is cumulative. Usage on x13 stayed at 83–84%,
    // below the warning threshold but above admission's recovery margin.
    for mib in [2566, 2580] {
        usage(mib);
        observer.refresh(true);
        check(false, false);
    }
    for _ in 0..13 {
        observer.refresh(true);
        check(false, false);
    }
    // Renewed hits still stop both roles, even below the warning threshold.
    for hits in 2..=4 {
        events(hits);
        observer.refresh(false);
        check(false, true);
    }
    usage(3000);
    observer.refresh(true);
    check(false, true);
    usage(2700);
    observer.refresh(true);
    check(false, false);
    usage(2200);
    for _ in 1..HEALTHY {
        observer.refresh(true);
        check(false, false);
    }
    observer.refresh(true);
    check(true, false);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn local_pressure_is_scoped_and_an_ancestor_stops_both_roles() {
    let root = std::env::temp_dir().join(format!("pixel-pressure-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let monitor = Arc::new(Monitor::new(Instant::now() - FRESH - PERIOD, &root));
    let groups = [None, Some(Native), Some(Shell)].map(|role| {
        let name = role.map_or("login", Role::name);
        let path = root.join(name);
        fs::create_dir(&path).unwrap();
        for (key, value) in [
            ("current", "24000000"),
            ("max", "100000000"),
            ("high", "max"),
            ("events.local", "high 3\nmax 0\noom 0\noom_kill 0"),
        ] {
            fs::write(path.join(format!("memory.{key}")), value).unwrap();
        }
        Group::new(name, path, role)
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
