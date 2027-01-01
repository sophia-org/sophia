//! Ordinary files only. Never migrate tasks or touch the host hierarchy.
use super::*;

const LEAF: Limits = Limits {
    memory: 32 << 20,
    tasks: 6,
};
const PARENT: Limits = Limits {
    memory: 512 << 20,
    tasks: 64,
};

struct Tree(PathBuf);
impl Drop for Tree {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

impl Tree {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("launch-limit-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let tree = Self(path);
        fs::create_dir(tree.0.join("p1")).unwrap();
        let r = tree.open();
        for group in [&r.parent, &r.leaf] {
            put(group, "memory.max", &group.limits.memory.to_string());
            put(group, "pids.max", &group.limits.tasks.to_string());
            for file in [
                "pids.current",
                "pids.peak",
                "memory.current",
                "memory.peak",
                "memory.swap.max",
                "memory.swap.current",
            ] {
                put(group, file, "0");
            }
            put(
                group,
                "memory.events.local",
                "high 0\nmax 0\noom 0\noom_kill 0\n",
            );
            put(group, "pids.events.local", "max 0\n");
            put(group, "pids.events", "max 0");
            put(group, "memory.events", "max 0\noom 0\noom_kill 0");
            put(group, "memory.swap.events", "max 0\nfail 0\n");
            put(group, "cgroup.type", "domain");
        }
        put(
            &r.leaf,
            "cgroup.stat",
            "nr_descendants 0\nnr_dying_descendants 0\n",
        );
        put(&r.leaf, "cgroup.procs", "");
        put(&r.leaf, "cgroup.events", "populated 0\nfrozen 0\n");
        tree
    }

    fn open(&self) -> LaunchLimit {
        LaunchLimit {
            parent_events: None,
            parent: Group {
                dir: File::open(&self.0).unwrap(),
                limits: PARENT,
            },
            leaf: Group {
                dir: File::open(self.0.join("p1")).unwrap(),
                limits: LEAF,
            },
            phase: Phase::Reserved,
        }
    }
}

fn put(group: &Group, name: &str, text: &str) {
    fs::write(group.path(name), text).unwrap();
}

#[test]
fn refuse_non_cgroup_and_invalid_names() {
    let tree = Tree::new("ordinary");
    for name in ["p1", "../p1", "p1/", ".", "/p1", ""] {
        assert!(LaunchLimit::reserve(&tree.0, name, PARENT, LEAF).is_err());
        assert!(LaunchLimit::reserve_recovered(&tree.0, name, PARENT, LEAF, [0; 3]).is_err());
    }
}

#[test]
fn one_attempt_even_when_cancelled() {
    let tree = Tree::new("once");
    let mut r = tree.open().claim().unwrap();
    assert!(tree.open().claim().is_err());
    assert!(r.check_member(71).is_err());
    assert!(r.place(0).is_err());
    assert_eq!(r.phase, Phase::Attempted);
    r.retire().unwrap();
    assert!(r.retire().is_err());
    drop(r);
    assert!(tree.open().claim().is_err());
}

#[test]
fn check_each_controller_and_history() {
    let tree = Tree::new("limits");
    let r = tree.open();
    r.fresh().unwrap();
    for group in [&r.parent, &r.leaf] {
        for (name, bad) in [
            ("memory.max", "max"),
            ("memory.swap.max", "1"),
            ("memory.swap.current", "1"),
            ("pids.max", "999"),
            ("pids.events.local", "max 1"),
            ("memory.events.local", "max 0"),
            ("memory.swap.events", "max 0\nfail 1"),
            ("memory.peak", "536870913"),
            ("memory.current", "536870913"),
            ("pids.current", "65"),
            ("pids.peak", "65"),
            ("cgroup.type", "threaded"),
        ] {
            let old = group.read(name).unwrap();
            put(group, name, bad);
            assert!(r.fresh().is_err(), "{name}");
            put(group, name, &old);
        }
    }
    for (name, bad) in [
        ("pids.peak", "1"),
        ("memory.peak", "4096"),
        ("cgroup.stat", "nr_descendants 1\nnr_dying_descendants 0"),
    ] {
        let old = r.leaf.read(name).unwrap();
        put(&r.leaf, name, bad);
        assert!(r.fresh().is_err());
        put(&r.leaf, name, &old);
    }
    r.fresh().unwrap();
}

#[test]
fn membership_and_empty_are_distinct() {
    let tree = Tree::new("member");
    let mut r = tree.open();
    r.fresh().unwrap();
    r.phase = Phase::Attempted;
    put(&r.leaf, "cgroup.events", "populated 1");
    put(&r.leaf, "cgroup.procs", "71\n");
    put(&r.leaf, "pids.current", "1");
    assert!(r.confirm_wrapper("72").is_err());
    r.confirm_wrapper("71").unwrap();
    put(&r.leaf, "cgroup.procs", "71\n172\n");
    put(&r.leaf, "pids.current", "2");
    r.check_member(172).unwrap();
    assert!(r.check_member(72).is_err());
    put(&r.parent, "pids.max", "65");
    assert!(r.check_member(172).is_err());
    put(&r.parent, "pids.max", "64");
    for (file, value) in [
        ("pids.current", "0"),
        ("cgroup.procs", ""),
        ("cgroup.events", "populated 0"),
    ] {
        assert_eq!(r.retire().unwrap_err().kind(), io::ErrorKind::WouldBlock);
        put(&r.leaf, file, value);
    }
    r.retire().unwrap();
    assert!(r.check_member(172).is_err());
    assert!(r.leaf.path("cgroup.procs").exists());
}

#[test]
fn event_after_empty_prevents_clean_receipt() {
    let tree = Tree::new("event");
    let mut r = tree.open();
    r.fresh().unwrap();
    put(&r.leaf, "memory.events.local", "max 1\noom 0\noom_kill 0");
    assert_eq!(
        r.retire().unwrap_err().to_string(),
        "cgroup limit event group=p1 file=memory.events.local counters=[max 1, oom 0, oom_kill 0]"
    );
    assert_ne!(r.phase, Phase::Retired);
}

#[test]
fn sibling_event_is_not_a_parent_violation() {
    let tree = Tree::new("siblings");
    let mut bad = tree.open();
    let mut good = tree.open();
    let sibling = tree.0.join("p2");
    fs::create_dir(&sibling).unwrap();
    for entry in fs::read_dir(tree.0.join("p1")).unwrap() {
        let file = entry.unwrap();
        fs::copy(file.path(), sibling.join(file.file_name())).unwrap();
    }
    good.leaf.dir = File::open(sibling).unwrap();
    for (name, event) in [
        ("memory.events", "max 1\noom 0\noom_kill 0"),
        ("pids.events", "max 1"),
    ] {
        put(&bad.parent, name, event);
        put(&bad.leaf, name, event);
        let local = format!("{name}.local");
        let clean = bad.leaf.read(&local).unwrap();
        put(&bad.leaf, &local, event);
        assert!(bad.retire().is_err());
        good.fresh().unwrap();
        put(&bad.parent, &local, event);
        assert!(good.retire().is_err());
        put(&bad.parent, &local, &clean);
        put(&bad.leaf, &local, &clean);
    }
    good.retire().unwrap();
}

const LOCAL: &str = "memory.events.local";
const HISTORY: &str = "low 0\nhigh 9\nmax 7\noom 3\noom_kill 2\noom_group_kill 0\n";

#[test]
fn recovered_parent_keeps_history() {
    let tree = Tree::new("history");
    let mut r = tree.open();
    put(&r.parent, LOCAL, HISTORY);
    assert!(tree.open().fresh().is_err());
    r.parent_events = Some([7, 3, 2]);
    r.fresh().unwrap();
    put(&r.parent, LOCAL, &HISTORY.replace("high 9", "high 10"));
    r.retire().unwrap();
    assert_eq!(
        r.parent.read(LOCAL).unwrap(),
        HISTORY.replace("high 9", "high 10")
    );
}

#[test]
fn recovered_requires_exact_local_counters_before_claim() {
    let tree = Tree::new("baseline");
    for bad in [
        HISTORY.replace("max 7", "max 6"),
        HISTORY.replace("oom 3", "oom 4"),
        HISTORY.replace("oom_kill 2", "oom_kill 3"),
        HISTORY.replace("oom_group_kill 0", "oom_group_kill 1"),
        HISTORY.replace("low 0", "unknown 1"),
        HISTORY.replace("max 7\n", ""),
        HISTORY.replace("high 9\n", ""),
        HISTORY.replace("high 9", "high invalid"),
        HISTORY.replace("max 7", "max +7"),
        HISTORY.replace("oom 3", "oom 3\noom 3"),
        HISTORY.replace("oom_kill 2", "oom_kill -2"),
    ] {
        let mut r = tree.open();
        r.parent_events = Some([7, 3, 2]);
        put(&r.parent, LOCAL, &bad);
        assert!(r.fresh().is_err(), "{bad}");
        assert!(r.claim().is_err(), "{bad}");
    }
}

#[test]
fn recovered_rechecks_the_original_baseline_through_retirement() {
    let tree = Tree::new("rechecks");
    let mut r = tree.open();
    r.parent_events = Some([7, 3, 2]);
    put(&r.parent, LOCAL, HISTORY);
    r.fresh().unwrap();
    let changed = HISTORY.replace("max 7", "max 8");
    put(&r.parent, LOCAL, &changed);
    let error = r.place(0).unwrap_err().to_string();
    let parent = tree.0.file_name().unwrap().to_str().unwrap();
    assert_eq!(
        error,
        format!(
            "parent memory events changed group={parent} file={LOCAL} counters=[{}]",
            changed.trim().replace('\n', ", ")
        )
    );
    assert_eq!(r.phase, Phase::Attempted);

    // Simulate the wrapper and authenticated inner without migrating any task.
    let mut r = tree.open();
    r.parent_events = Some([7, 3, 2]);
    put(&r.leaf, "pids.current", "1");
    put(&r.leaf, "cgroup.procs", "71\n");
    assert!(r.confirm_wrapper("71").is_err());
    put(&r.parent, LOCAL, HISTORY);
    r.confirm_wrapper("71").unwrap();
    r.check_member(71).unwrap();
    put(&r.parent, LOCAL, &changed);
    assert!(r.check_member(71).is_err());
    put(&r.leaf, "pids.current", "0");
    put(&r.leaf, "cgroup.procs", "");
    assert!(r.retire().is_err());
    assert_ne!(r.phase, Phase::Retired);
}

#[test]
fn recovery_is_local_to_parent_memory_events() {
    let tree = Tree::new("scope");
    let mut r = tree.open();
    r.parent_events = Some([7, 3, 2]);
    put(&r.parent, LOCAL, HISTORY);
    for (group, file, bad) in [
        (&r.leaf, LOCAL, HISTORY),
        (&r.leaf, LOCAL, "high 1\nmax 0\noom 0\noom_kill 0"),
        (&r.parent, "memory.swap.events", "max 1\nfail 0"),
        (&r.parent, "pids.events.local", "max 1"),
        (&r.parent, "memory.peak", "536870913"),
    ] {
        let original = group.read(file).unwrap();
        put(group, file, bad);
        assert!(r.fresh().is_err(), "{file}");
        put(group, file, &original);
    }
    r.fresh().unwrap();
}

const BAR_SAMPLE: &str = "low 0\nhigh 0\nmax 194\noom 0\noom_kill 0\noom_group_kill 0\n";

#[test]
fn a_reaped_shell_reports_max_hits_only_after_the_leaf_empties() {
    let tree = Tree::new("bar-reclaim");
    let mut r = tree.open();
    assert!(r.retire_successful_shell().is_err());
    r.phase = Phase::Placed;
    put(&r.leaf, LOCAL, BAR_SAMPLE);
    assert!(r.check().is_err());
    assert!(tree.open().retire().is_err());
    put(&r.leaf, "cgroup.events", "populated 1");
    assert_eq!(
        r.retire_successful_shell().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    put(&r.leaf, "cgroup.events", "populated 0");
    assert_eq!(r.retire_successful_shell().unwrap(), 194);
    assert_eq!(r.phase, Phase::Retired);
    assert!(r.retire_successful_shell().is_err());
    assert!(tree.open().fresh().is_err());
}

#[test]
fn max_hits_never_hide_other_shell_limit_events() {
    let tree = Tree::new("bar-errors");
    for sample in [
        BAR_SAMPLE.replace("high 0", "high 1"),
        BAR_SAMPLE.replace("oom 0", "oom 1"),
        BAR_SAMPLE.replace("oom_kill 0", "oom_kill 1"),
        BAR_SAMPLE.replace("oom_group_kill 0", "oom_group_kill 1"),
        BAR_SAMPLE.replace("oom_group_kill 0\n", ""),
        BAR_SAMPLE.replace("max 194", "max 194\nmax 194"),
        BAR_SAMPLE.replace("max 194", "max unknown"),
        BAR_SAMPLE.replace("low 0", "unknown 1"),
    ] {
        let mut r = tree.open();
        r.phase = Phase::Placed;
        put(&r.leaf, LOCAL, &sample);
        assert!(r.retire_successful_shell().is_err(), "{sample}");
        assert_ne!(r.phase, Phase::Retired);
    }
    for (parent, file, value) in [
        (true, LOCAL, BAR_SAMPLE),
        (false, "memory.swap.events", "max 1\nfail 0"),
        (false, "pids.events.local", "max 1"),
        (false, "memory.peak", "33554433"),
    ] {
        let mut r = tree.open();
        r.phase = Phase::Placed;
        put(&r.leaf, LOCAL, BAR_SAMPLE);
        let group = if parent { &r.parent } else { &r.leaf };
        let saved = group.read(file).unwrap();
        put(group, file, value);
        assert!(r.retire_successful_shell().is_err(), "{file}");
        let group = if parent { &r.parent } else { &r.leaf };
        put(group, file, &saved);
    }
}
