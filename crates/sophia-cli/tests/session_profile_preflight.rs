use std::fs;
use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "sophia-session-preflight-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        fs::create_dir(root.join("config")).unwrap();
        let fixture = Self(root);
        fixture.profile("schema 1\npolicy { layout scroller; }\n");
        fixture.executable(
            "policy checker",
            r#"#!/bin/sh
set -eu
test "$#" = 1
policy=$1
test "$(stat -c %a "$policy")" = 600
test "$(stat -c %a "$(dirname "$policy")")" = 700
cp "$policy" "$SOPHIA_TEST_CAPTURE"
printf '%s' "$policy" > "$SOPHIA_TEST_POLICY_PATH"
exit "${SOPHIA_TEST_STATUS:-0}"
"#,
        );
        fixture.executable("wm", "#!/bin/sh\nexit 99\n");
        fixture
    }

    fn profile(&self, text: &str) {
        let path = self.0.join("desktop profile.kdl");
        fs::write(&path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn executable(&self, name: &str, source: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, source).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    fn command(&self) -> Command {
        let mut command = self.command_with_policy(false);
        command.arg(format!(
            "--policy-checker={}",
            self.0.join("policy checker").display()
        ));
        command
    }

    fn command_with_policy(&self, deferred: bool) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sophia"));
        command
            .args(["config", "check-session-profile"])
            .arg(format!(
                "--desktop-profile={}",
                self.0.join("desktop profile.kdl").display()
            ))
            .arg(format!("--default-wm={}", self.0.join("wm").display()))
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("TMPDIR", &self.0)
            .env("SOPHIA_TEST_CAPTURE", self.0.join("captured.kdl"))
            .env("SOPHIA_TEST_SHELL_RAN", self.0.join("shell-ran"))
            .env("SOPHIA_TEST_POLICY_PATH", self.0.join("policy-path"));
        if deferred {
            command.arg("--allow-deferred-policy");
        }
        command
    }

    fn component_command(&self, deferred: bool) -> Command {
        if deferred {
            self.command_with_policy(true)
        } else {
            self.command()
        }
    }

    fn assert_cleaned_policy(&self) {
        let path = fs::read_to_string(self.0.join("policy-path")).unwrap();
        assert!(!Path::new(&path).exists());
        assert!(!Path::new(&path).parent().unwrap().exists());
    }

    fn component_profile(&self, deferred: bool) {
        for name in ["bar", "launcher"] {
            self.executable(
                name,
                "#!/bin/sh\ntouch \"$SOPHIA_TEST_SHELL_RAN\"\nexit 99\n",
            );
        }
        fs::write(self.0.join("bar.kdl"), "opaque private asset\n").unwrap();
        let wm = if deferred {
            let path = self.executable("different wm", "#!/bin/sh\nexit 99\n");
            format!("window-manager {:?};", path.to_str().unwrap())
        } else {
            String::new()
        };
        self.profile(&format!(
            r#"schema 1
shell {{ enabled #true; content #true; content-input #true; panel 24; }}
session {{
    {wm}
    shell-component "panel" "bar" {{ executable "{0}/bar"; config "{0}/bar.kdl"; gpu "direct"; reservation "top" 24; }}
    shell-component "menu" "application-launcher" {{ executable "{0}/launcher"; gpu "denied"; }}
}}
"#,
            self.0.display()
        ));
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn assert_success(output: Output) {
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn preflight_sends_only_private_policy_and_removes_the_staged_fragment() {
    let fixture = Fixture::new();
    fixture.profile("schema 1\npolicy { layout scroller; }\nsession { application \"private\" { exec \"secret-program\" \"secret-argument\"; }; }\n");
    assert_success(fixture.command().output().unwrap());
    let policy = fs::read_to_string(fixture.0.join("captured.kdl")).unwrap();
    assert!(policy.contains("layout"));
    assert!(!policy.contains("secret"));
    assert!(!policy.contains("session"));
    fixture.assert_cleaned_policy();
}

#[test]
fn rejected_policy_fails_preflight_and_releases_its_private_file() {
    let fixture = Fixture::new();
    let output = fixture
        .command()
        .env("SOPHIA_TEST_STATUS", "7")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("policy validation failed"));
    fixture.assert_cleaned_policy();
}

#[test]
fn another_window_manager_keeps_its_own_policy_vocabulary() {
    let fixture = Fixture::new();
    let wm = fixture.executable("different wm", "#!/bin/sh\nexit 99\n");
    fixture.profile(&format!(
        "schema 1\nsession {{ window-manager {:?}; }}\npolicy {{ other-wm-value 3; }}\n",
        wm.to_str().unwrap()
    ));
    fs::remove_file(fixture.0.join("policy checker")).unwrap();
    assert_success(fixture.command_with_policy(true).output().unwrap());
    assert!(!fixture.0.join("policy-path").exists());
}

#[test]
fn missing_selected_shell_or_window_manager_is_refused_before_the_checker() {
    let fixture = Fixture::new();
    for selection in [
        format!("window-manager {:?};", fixture.0.join("missing")),
        format!(
            "shell-component \"metadata\" \"descriptor\" {{ executable {:?}; }};",
            fixture.0.join("missing")
        ),
    ] {
        fixture.profile(&format!(
            "schema 1\nshell {{ enabled #true; }}\nsession {{ {selection} }}\n"
        ));
        assert!(!fixture.command().output().unwrap().status.success());
        assert!(!fixture.0.join("policy-path").exists());
    }
}

#[test]
fn descriptor_preflight_checks_the_executable_without_running_it() {
    let fixture = Fixture::new();
    let marker = fixture.0.join("descriptor-ran");
    let executable = fixture.executable(
        "descriptor",
        &format!("#!/bin/sh\ntouch '{}'\nexit 99\n", marker.display()),
    );
    fixture.profile(&format!(
        "schema 1\nshell {{ enabled #true; }}\nsession {{ shell-component \"metadata\" \"descriptor\" {{ executable {executable:?}; }}; }}\n"
    ));
    let output = fixture.command().output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(!marker.exists());
    fs::remove_file(executable).unwrap();
    let output = fixture.command().output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("metadata (descriptor)"));
}

#[test]
fn edge_preflight_checks_its_own_executable_without_a_panel() {
    let fixture = Fixture::new();
    let executable = fixture.executable(
        "strip",
        "#!/bin/sh\ntouch \"$SOPHIA_TEST_SHELL_RAN\"\nexit 99\n",
    );
    fixture.profile(&format!(
        "schema 1\nshell {{ enabled #true; content #true; content-input #true; }}\nsession {{ shell-component \"strip\" \"edge\" {{ executable {executable:?}; reservation \"right\" 32; }}; }}\n"
    ));
    assert_success(fixture.component_command(false).output().unwrap());
    assert!(!fixture.0.join("shell-ran").exists());
    fs::remove_file(executable).unwrap();
    let output = fixture.component_command(false).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("strip (edge)"));
}

#[test]
fn missing_two_component_artifacts_must_not_pass_package_preflight() {
    let mut incorrectly_accepted = vec![];
    for deferred in [false, true] {
        for role in ["bar", "launcher"] {
            for missing in [false, true] {
                let fixture = Fixture::new();
                fixture.component_profile(deferred);
                let victim = fixture.0.join(role);
                if missing {
                    fs::remove_file(victim).unwrap();
                } else {
                    fs::set_permissions(victim, fs::Permissions::from_mode(0o600)).unwrap();
                }
                let output = fixture.component_command(deferred).output().unwrap();
                if output.status.success() {
                    incorrectly_accepted.push(format!(
                        "deferred={deferred} role={role} missing={missing}: {}",
                        String::from_utf8_lossy(&output.stdout)
                    ));
                } else {
                    assert!(
                        String::from_utf8_lossy(&output.stderr)
                            .contains("selected shell component")
                    );
                    assert!(!fixture.0.join("policy-path").exists());
                }
            }
        }
    }
    assert!(
        incorrectly_accepted.is_empty(),
        "invalid component artifacts were accepted: {incorrectly_accepted:#?}"
    );
}

#[test]
fn component_config_resolution_is_opaque_and_never_executes_components() {
    for deferred in [false, true] {
        for symlink in [false, true] {
            let fixture = Fixture::new();
            fixture.component_profile(deferred);
            if symlink {
                fs::rename(fixture.0.join("bar.kdl"), fixture.0.join("opaque")).unwrap();
                std::os::unix::fs::symlink("opaque", fixture.0.join("bar.kdl")).unwrap();
            }
            let output = fixture.component_command(deferred).output().unwrap();
            assert_success(output);
            assert!(!fixture.0.join("shell-ran").exists());
            assert_eq!(fixture.0.join("policy-path").exists(), !deferred);
            if !deferred {
                let policy = fs::read_to_string(fixture.0.join("captured.kdl")).unwrap();
                assert!(!policy.contains("shell-component"));
                assert!(!policy.contains("bar.kdl"));
                fixture.assert_cleaned_policy();
            }
        }
    }
}

#[test]
fn component_config_that_is_a_directory_is_refused() {
    for symlink in [false, true] {
        let fixture = Fixture::new();
        fixture.component_profile(true);
        let config = fixture.0.join("bar.kdl");
        fs::remove_file(&config).unwrap();
        if symlink {
            fs::create_dir(fixture.0.join("settings")).unwrap();
            std::os::unix::fs::symlink("settings", &config).unwrap();
        } else {
            fs::create_dir(&config).unwrap();
        }
        let output = fixture.component_command(true).output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("config is not a regular file"));
    }
}

#[test]
fn unresolved_component_config_refuses_before_policy_validation() {
    for deferred in [false, true] {
        let fixture = Fixture::new();
        fixture.component_profile(deferred);
        fs::remove_file(fixture.0.join("bar.kdl")).unwrap();
        let output = fixture.component_command(deferred).output().unwrap();
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("private config cannot be resolved")
        );
        assert!(!fixture.0.join("policy-path").exists());
        assert!(!fixture.0.join("shell-ran").exists());
    }
}

#[test]
fn selecting_a_default_wm_alias_still_checks_its_policy() {
    let fixture = Fixture::new();
    let alias = fixture.0.join("wm alias");
    std::os::unix::fs::symlink(fixture.0.join("wm"), &alias).unwrap();
    fixture.profile(&format!(
        "schema 1\nsession {{ window-manager {:?}; }}\n",
        alias.to_str().unwrap()
    ));
    assert!(
        !fixture
            .command()
            .env("SOPHIA_TEST_STATUS", "7")
            .output()
            .unwrap()
            .status
            .success()
    );
    fixture.assert_cleaned_policy();
}

#[test]
fn invalid_envelope_and_duplicate_options_cannot_reach_the_policy_client() {
    let fixture = Fixture::new();
    fixture.profile("not a desktop profile {");
    assert!(!fixture.command().output().unwrap().status.success());
    fixture.profile("schema 1\n");
    assert!(
        !fixture
            .command()
            .arg("--default-wm=/bin/true")
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(!fixture.0.join("policy-path").exists());
}

#[test]
fn policy_validation_cannot_be_silently_deferred() {
    let fixture = Fixture::new();
    for mut command in [fixture.command_with_policy(false), fixture.command()] {
        if command
            .get_args()
            .any(|arg| arg.to_string_lossy().starts_with("--policy-checker="))
        {
            command.arg("--allow-deferred-policy");
        }
        let output = command.output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("choose exactly one"));
    }
    assert!(!fixture.0.join("policy-path").exists());
    let output = fixture.command_with_policy(true).output().unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("policy=deferred"));
}

#[test]
fn mismatched_default_cannot_use_its_checker_for_another_wm() {
    let fixture = Fixture::new();
    fixture.component_profile(true);
    let output = fixture.command().output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("selected WM differs"));
    assert!(!fixture.0.join("policy-path").exists());
}

#[test]
fn a_stalled_policy_checker_is_killed_at_the_preflight_deadline() {
    let fixture = Fixture::new();
    fixture.executable(
        "policy checker",
        "#!/bin/sh\nprintf '%s' \"$1\" > \"$SOPHIA_TEST_POLICY_PATH\"\nsleep 60\n",
    );
    let started = Instant::now();
    let output = fixture.command().output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("exceeded ten seconds"));
    assert!(started.elapsed() < Duration::from_secs(20));
    fixture.assert_cleaned_policy();
}
