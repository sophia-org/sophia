#![cfg(test)]
//! Which leaf a native launch gets, and that none starts without one. Ordinary
//! directories stand in for groups, which `LaunchLimit` refuses. The ignored
//! test needs the real tree of a disposable guest.
use super::*;
use crate::namespace_launch::{ClientLaunchRequest, PendingNamespaceClient, tests::Fixture};
use sophia_config::namespace_policy::LoadedNamespaceRecipe;
use sophia_protocol::NamespaceProfile;
use std::time::{Duration, Instant};

struct Tree(PathBuf);

impl Tree {
    /// Leaves with these `pids.peak`.
    fn new(name: &str, peaks: &[&str]) -> Self {
        let root = std::env::temp_dir().join(format!("native-{}-{name}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let tree = Self(root);
        tree.group("", "512", "64", "9");
        for (n, peak) in peaks.iter().enumerate() {
            tree.group(&format!("p{}", n + 1), "32", "6", peak);
        }
        tree
    }

    fn group(&self, name: &str, memory: &str, tasks: &str, peak: &str) {
        let group = self.0.join(name);
        fs::create_dir_all(&group).unwrap();
        for (file, text) in [
            ("memory.max", memory),
            ("pids.max", tasks),
            ("pids.peak", peak),
        ] {
            fs::write(group.join(file), format!("{text}\n")).unwrap();
        }
    }

    fn open(&self) -> io::Result<NativeLimits> {
        NativeLimits::open(self.0.clone())
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn native(f: &Fixture) -> ClientLaunchRequest {
    let mut request = f.request();
    let mut policy = request.recipe.policy().clone();
    policy.profile = NamespaceRecipeProfile::Native;
    policy.developer_launch = false;
    fs::write(
        f.root.join("recipe"),
        "namespace-recipe 1\nmount application roles/application\n",
    )
    .unwrap();
    request.recipe = LoadedNamespaceRecipe::load(&policy, &f.root)
        .unwrap()
        .into();
    let mut endpoint = request.approved.remove("inspection").unwrap();
    endpoint.service.interface = "application".into();
    request.approved.insert("application".into(), endpoint);
    request
}

fn start(f: &mut Fixture, request: ClientLaunchRequest) -> Result<PendingNamespaceClient, String> {
    let (wake, now) = (f.wake.notifier(), Instant::now());
    f.service.start(request, &mut f.auth.coordinator, wake, now)
}

/// A service whose policy the test sets, unlike the fixture's own.
fn fixture(limits: Option<io::Result<NativeLimits>>) -> Fixture {
    let mut f = Fixture::with_profile(NamespaceProfile::Confined);
    let service = NamespaceLaunchService::new(f.service.registry.clone(), f.root.clone());
    f.service = match limits {
        Some(limits) => service.limit_native(limits),
        None => service,
    };
    f
}

#[test]
fn a_tree_needs_finite_limits_and_a_first_leaf() {
    let tree = Tree::new("finite", &["0"]);
    tree.open().unwrap();
    for (group, memory, tasks) in [("", "max", "64"), ("", "512", "max"), ("p1", "max", "6")] {
        tree.group(group, memory, tasks, "0");
        assert!(tree.open().is_err(), "{group} {memory} {tasks}");
        tree.group("", "512", "64", "0");
        tree.group("p1", "32", "6", "0");
    }
    let empty = Tree::new("empty", &[]);
    assert_eq!(empty.open().unwrap_err().kind(), io::ErrorKind::NotFound);
}

#[test]
fn used_leaves_are_passed_over_and_a_bad_unused_one_is_not() {
    let tree = Tree::new("order", &["2", "1", "0", "0"]);
    let limits = tree.open().unwrap();
    for _ in 0..2 {
        let error = limits.reserve().unwrap_err();
        assert_eq!(error.to_string(), "expected cgroup v2");
        assert_eq!(*limits.next.lock().unwrap(), 3);
    }
    let spent = Tree::new("spent", &["2", "1"]);
    let error = spent.open().unwrap().reserve().unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert!(
        error
            .to_string()
            .contains("exhausted after 2 single-use groups")
    );
}

#[test]
fn a_native_recipe_never_starts_without_a_leaf() {
    let tree = Tree::new("refused", &["0"]);
    let absent = Err(io::Error::other("not provisioned"));
    for (limits, why) in [
        (None, "Session set no limits"),
        (Some(absent), "not provisioned"),
        (Some(tree.open()), "expected cgroup v2"),
    ] {
        let mut f = fixture(limits);
        let request = native(&f);
        let error = start(&mut f, request).err().expect("no launch");
        assert_eq!(error, format!("native launch limits: {why}"));
        assert_eq!(f.service.occupied(), 0);
        // Another profile needs no leaf.
        let request = f.request();
        drop(start(&mut f, request).unwrap());
        f.reclaimed();
    }
}

/// Two leaves of `SOPHIA_NATIVE_CGROUP_ROOT` serve two launches, one each, and
/// the third is refused.
#[test]
#[ignore = "requires a fresh SOPHIA_NATIVE_CGROUP_ROOT with p1 and p2 in a guest"]
fn guest_each_native_launch_runs_in_its_own_leaf() {
    let root = PathBuf::from(std::env::var_os(NATIVE_CGROUP_ROOT_ENV).unwrap());
    let mut f = fixture(Some(NativeLimits::from_environment(NATIVE_CGROUP_ROOT_ENV)));
    for leaf in ["p1", "p2"] {
        let request = native(&f);
        let mut pending = start(&mut f, request).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let group = root.join(leaf);
        // The gate has opened, and the program runs inside its wrapper.
        while pending.gate.is_some() || number(&group, "pids.current").unwrap() < 2 {
            assert!(Instant::now() < deadline, "{leaf} is occupied");
            f.auth.tick();
            let step = pending.poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now());
            assert!(step.unwrap().is_none(), "sleep never logs in");
        }
        drop(pending);
        f.reclaimed();
        assert_eq!(number(&group, "pids.current").unwrap(), 0);
        assert!(number(&group, "pids.peak").unwrap() >= 2);
    }
    let request = native(&f);
    let error = start(&mut f, request).err().expect("the tree is spent");
    assert!(
        error.contains("exhausted after 2 single-use groups"),
        "{error}"
    );
    assert_eq!(f.service.occupied(), 0);
}
