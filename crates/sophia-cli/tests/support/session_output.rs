use std::io::{self, LineWriter, Write};

const PEER: &[u8] = b"gpu_bar_prepare schema=1 arm=owned_ring generation=266\n";

#[derive(Default)]
struct SharedLog {
    bytes: Vec<u8>,
    writes: usize,
}

impl Write for SharedLog {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.writes += 1;
        self.bytes.extend_from_slice(bytes);
        self.bytes.extend_from_slice(PEER);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn peer_cannot_split_long_stdout_record_from_its_newline() {
    for size in [0, 15, 1023, 1024, 2048, 8192] {
        let line = "x".repeat(size);
        let mut log = SharedLog::default();
        {
            let mut stdout = LineWriter::with_capacity(1024, &mut log);
            super::write_line(&mut stdout, &line).unwrap();
            stdout.flush().unwrap();
        }
        assert_eq!(log.writes, 1, "record length {size}");
        assert_eq!(log.bytes, [line.as_bytes(), b"\n", PEER].concat());
    }
}

#[test]
fn unbuffered_stderr_also_receives_the_whole_record() {
    let mut log = SharedLog::default();
    super::write_line(&mut log, "session error").unwrap();
    assert_eq!(log.writes, 1);
    assert_eq!(log.bytes, [b"session error\n".as_slice(), PEER].concat());
}

#[test]
fn output_errors_are_not_swallowed() {
    let mut empty = &mut [][..];
    assert_eq!(
        super::write_line(&mut empty, "error").unwrap_err().kind(),
        io::ErrorKind::WriteZero
    );
}

#[cfg(target_os = "linux")]
#[test]
fn panel_evidence_with_installed_capture() {
    use std::os::unix::fs::DirBuilderExt;

    const TRIAL: &str = "sophia_panel_trial schema=1 status=start slot=0";
    const STORAGE: &str = "sophia_panel_storage schema=1 status=locked epoch=1 images=2 extent=184320 required=589824 queue=212992 charged=589824";
    const DISPOSAL: &str = "sophia_panel_disposal schema=1 status=disabled epoch=1 cause=unmap";
    const CHILD: &str = "SOPHIA_TEST_PANEL_CAPTURE_CHILD";
    // Capture installs a process-wide sink. Keep it out of the other tests
    // and read the same stderr stream as the guest supervisor.
    if std::env::var_os(CHILD).is_some() {
        let dir = std::env::temp_dir().join(format!("sophia-stderr-{}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let capture = sophia_session::diagnostics::Capture::start(&dir).unwrap();
        for line in [
            TRIAL,
            STORAGE,
            DISPOSAL,
            "sophia_panel_unknown schema=1 ",
            "sophia_panel_storage schema=10 ",
        ] {
            crate::session_stderr(line);
        }
        #[cfg(feature = "experimental-panel-default")]
        let recovery = [
            "sophia_panel_trial schema=1 status=cause slot=0 stage=Trial cause=outputs_changed next=Rollback connection_epoch=1",
            "sophia_panel_trial schema=1 status=rollback transport=ordinary slot=0 connection_epoch=3 content_grant_epoch=4",
        ];
        #[cfg(feature = "experimental-panel-default")]
        for line in recovery {
            crate::session_stderr(line);
        }
        drop(capture);
        #[cfg(feature = "experimental-panel-default")]
        {
            let notable = std::fs::read_to_string(dir.join("notable.log")).unwrap();
            let records: Vec<_> = notable
                .lines()
                .map(|line| line.splitn(4, '\t').nth(3).unwrap())
                .collect();
            assert_eq!(
                records,
                [TRIAL, STORAGE, DISPOSAL, recovery[0], recovery[1]]
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "session_output::tests::panel_evidence_with_installed_capture",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    let expected = if cfg!(feature = "experimental-panel-transfer")
        && !cfg!(feature = "experimental-panel-default")
        && option_env!("SOPHIA_T533_DISPOSABLE") == Some("1")
    {
        format!("{TRIAL}\n{STORAGE}\n{DISPOSAL}\n")
    } else {
        String::new()
    };
    assert_eq!(String::from_utf8(output.stderr).unwrap(), expected);
}
