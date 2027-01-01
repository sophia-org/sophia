//! Real files, read by Session and seen in the state that readers share. What a
//! reader is then told is covered in `sophia-runtime/tests/service_files`.
#![cfg(test)]
use super::*;
use std::fs;
use std::time::{Duration, Instant};

use sophia_config::{
    ShellComponentConfig, ShellComponentRole, ShellGpuMode, ShellTransportSelection,
};

struct Root(PathBuf);

impl Root {
    fn new(label: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("service-content-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    /// As an editor saves: a new file takes the place of the old one.
    fn replace(&self, name: &str, bytes: &[u8]) {
        let next = self.0.join("next");
        fs::write(&next, bytes).unwrap();
        fs::rename(next, self.0.join(name)).unwrap();
    }

    fn component(&self, id: &str, services: &[ServiceName]) -> ShellComponentConfig {
        ShellComponentConfig {
            id: id.into(),
            role: ShellComponentRole::Bar,
            executable: "/bin/true".into(),
            config: Some(self.0.join(id)),
            reservation: None,
            gpu: ShellGpuMode::Denied,
            transport: ShellTransportSelection::NineP2000L,
            services: services.to_vec(),
            service_actions: Vec::new(),
            pointer: Default::default(),
            each_output: false,
            preferred_output: None,
        }
    }

    /// Two components that read both services, and one that reads neither.
    fn start(&self) -> (HostServices, ServiceContentFiles) {
        let both = [ServiceName::Theme, ServiceName::Settings];
        let components = DesktopComponents {
            shell_components: vec![
                self.component("panel", &both),
                self.component("dock", &both),
                self.component("menu", &[]),
            ],
            theme: Some(self.0.join("theme")),
            ..DesktopComponents::default()
        };
        let host = HostServices::new(false);
        let files = ServiceContentFiles::start(&components, host.clone());
        (host, files)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn theme(host: &HostServices) -> Option<(u64, Vec<u8>)> {
    let state = host.state();
    let current = state.theme().current();
    current.map(|(version, bytes)| (version, bytes.to_vec()))
}

fn settings(host: &HostServices, component: &str) -> Option<(u64, Vec<u8>)> {
    let state = host.state();
    let current = state.settings(component)?.current();
    current.map(|(version, bytes)| (version, bytes.to_vec()))
}

#[test]
fn each_component_has_its_own_settings_and_all_share_the_theme() {
    let root = Root::new("own");
    for name in ["theme", "panel", "dock", "menu"] {
        root.replace(name, name.as_bytes());
    }
    let (host, _files) = root.start();
    assert_eq!(theme(&host), Some((1, b"theme".to_vec())));
    assert_eq!(settings(&host, "panel"), Some((1, b"panel".to_vec())));
    assert_eq!(settings(&host, "dock"), Some((1, b"dock".to_vec())));
    assert_eq!(settings(&host, "menu"), None, "a file nobody may read");
}

#[test]
fn a_reload_publishes_changes_and_keeps_the_last_good_version() {
    let root = Root::new("reload");
    let (host, mut files) = root.start();
    // No watcher, as on a host that has none.
    files.files.iter_mut().for_each(|file| file.watcher = None);
    assert_eq!(theme(&host), None, "there never was one");
    assert_eq!(files.files[0].problem, Some("missing"));

    let path = root.0.join("theme");
    let largest = vec![7; SERVICE_FILE_MAX_CONTENT_BYTES];
    root.replace("theme", &largest);
    files.poll();
    assert_eq!(theme(&host), None, "nothing has asked for a reload");
    files.reload();
    assert_eq!(theme(&host), Some((1, largest.clone())));
    assert_eq!(files.files[0].problem, None);
    files.reload();
    assert_eq!(theme(&host), Some((1, largest.clone())), "the same bytes");

    root.replace("theme", &vec![8; SERVICE_FILE_MAX_CONTENT_BYTES + 1]);
    files.reload();
    assert_eq!(files.files[0].problem, Some("too_large"));
    fs::remove_file(&path).unwrap();
    files.reload();
    assert_eq!(files.files[0].problem, Some("missing"));
    fs::create_dir(&path).unwrap();
    files.reload();
    assert_eq!(files.files[0].problem, Some("not_a_regular_file"));
    fs::remove_dir(&path).unwrap();
    // Nobody writes to this pipe, and opening it must not wait for that.
    let made = std::process::Command::new("mkfifo").arg(&path).status();
    assert!(made.unwrap().success());
    files.reload();
    assert_eq!(files.files[0].problem, Some("not_a_regular_file"));
    assert_eq!(theme(&host), Some((1, largest)), "still the last good one");

    root.replace("theme", b"");
    files.reload();
    assert_eq!(theme(&host), Some((2, Vec::new())), "empty is valid");
    assert_eq!(files.files[0].problem, None);
}

#[cfg(target_os = "linux")]
#[test]
fn a_watched_file_is_read_after_quick_replacements_and_ends_on_the_newest() {
    let root = Root::new("watch");
    root.replace("theme", b"first");
    root.replace("panel", b"mine");
    let (host, mut files) = root.start();
    for next in ["second", "third", "newest"] {
        root.replace("theme", next.as_bytes());
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while theme(&host).unwrap().1 != b"newest" {
        assert!(Instant::now() < deadline, "{:?}", theme(&host));
        files.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        theme(&host).unwrap().0 <= 4,
        "a version for each change at most"
    );
    assert_eq!(settings(&host, "panel"), Some((1, b"mine".to_vec())));
}
