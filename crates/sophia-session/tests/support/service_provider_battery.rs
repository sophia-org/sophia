//! Which power files a battery provider gets, and what it sees of them from
//! inside its real sandbox.
#![cfg(test)]
use super::*;
use sophia_runtime::{ProtectionDomainRole, SupervisedProcessKind, SupervisorCommand};

/// A made-up `/sys/class/power_supply`, removed with the test.
struct Supplies(PathBuf);

impl Supplies {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!("supplies-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn supply(self, name: &str, files: &[(&str, &str)]) -> Self {
        let directory = self.0.join(name);
        std::fs::create_dir(&directory).unwrap();
        for (file, text) in files {
            std::fs::write(directory.join(file), format!("{text}\n")).unwrap();
        }
        self
    }

    fn files(&self) -> Vec<String> {
        let name = |path: &PathBuf| path.strip_prefix(&self.0).unwrap().display().to_string();
        files(&self.0).unwrap().iter().map(name).collect()
    }

    /// What a shell script prints inside a provider's sandbox.
    fn inside(&self, script: &str) -> String {
        let domain = ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::ServiceProvider])
            .unwrap()
            .bubblewrap_path(sophia_runtime::DEFAULT_BUBBLEWRAP_PATH);
        let output = self.0.with_extension("output");
        std::fs::write(&output, "").unwrap();
        let domain = grant(domain, &self.0)
            .unwrap()
            .path(ProtectionPath::read_write(&output))
            .unwrap();
        let process = SupervisedProcessKind::ServiceProvider;
        let mut supervisor = sophia_runtime::ProcessSupervisor::new(
            process,
            sophia_runtime::ProcessLaunchSpec::new("/usr/bin/sh")
                .arg("-c")
                .arg(format!("exec >{} 2>&1; {script}", output.display()))
                .protection_domain(domain),
        );
        supervisor
            .apply(SupervisorCommand::StartProcess {
                process,
                delay: std::time::Duration::ZERO,
            })
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while supervisor.poll().unwrap().is_none() {
            assert!(std::time::Instant::now() < deadline, "the script ends");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let text = std::fs::read_to_string(&output).unwrap();
        std::fs::remove_file(output).unwrap();
        text
    }
}

impl Drop for Supplies {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const MOUSE: [(&str, &str); 3] = [("type", "Battery"), ("scope", "Device"), ("capacity", "40")];

fn laptop(label: &str) -> Supplies {
    Supplies::new(label)
        .supply("AC", &[("type", "Mains"), ("online", "1"), ("uevent", "x")])
        .supply(
            "BAT0",
            &[
                ("type", "Battery"),
                ("energy_now", "44840000"),
                ("serial_number", "secret"),
                ("cycle_count", "812"),
            ],
        )
        .supply("mouse", &MOUSE)
}

#[test]
fn only_the_listed_files_of_the_hosts_own_supplies_are_granted() {
    assert_eq!(
        laptop("laptop").files(),
        ["AC/type", "AC/online", "BAT0/type", "BAT0/energy_now"]
    );
}

#[test]
fn a_charger_or_a_mouse_is_not_a_battery() {
    let desktop = Supplies::new("desktop")
        .supply("AC", &[("type", "Mains"), ("online", "1")])
        .supply("mouse", &MOUSE);
    assert!(desktop.files().is_empty());
    assert!(
        files(Path::new("/nonexistent/power_supply"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn an_unreadable_or_oversized_list_is_an_error_and_not_an_empty_host() {
    let mut many = Supplies::new("many");
    std::fs::write(many.0.join("file"), "").unwrap();
    assert!(files(&many.0.join("file")).is_err());
    std::fs::remove_file(many.0.join("file")).unwrap();
    for index in 0..=MAX_SUPPLIES {
        many = many.supply(&format!("BAT{index}"), &[("type", "Battery")]);
    }
    assert!(files(&many.0).is_err());
}

#[test]
fn the_sandbox_shows_the_files_read_only_and_nothing_else() {
    let text = laptop("inside").inside(&format!(
        "cd {SUPPLIES}; echo *; echo BAT0/*; cat BAT0/energy_now; \
         echo 0 2>/dev/null >AC/online || echo refused; echo /sys/* /sys/class/*"
    ));
    let expected =
        format!("AC BAT0\nBAT0/energy_now BAT0/type\n44840000\nrefused\n/sys/class {SUPPLIES}\n");
    assert_eq!(text, expected);
}

#[test]
fn a_host_without_a_battery_shows_an_empty_directory() {
    let text = Supplies::new("none").inside(&format!("ls -A {SUPPLIES} && echo listed"));
    assert_eq!(text, "listed\n");
}
