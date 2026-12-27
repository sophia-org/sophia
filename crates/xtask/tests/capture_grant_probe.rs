use std::process::Command;

#[test]
fn output_probes_refuse_before_login_without_an_admitted_namespace() {
    let expected = if cfg!(target_os = "linux") {
        "admitted namespace required"
    } else {
        "output probes require the Linux SDK namespace client"
    };
    for args in [
        &["capture-grant-probe", "1", "replacement"][..],
        &["output-status-probe", "1"],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env_clear()
            .args(args)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(
            String::from_utf8_lossy(&result.stderr).trim(),
            format!("xtask: {expected}")
        );
    }
}
