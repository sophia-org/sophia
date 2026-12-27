//! An application's window files through the real recipe launch and login. No
//! host has a proved pixel path, so the application is refused its window.
#![cfg(test)]
use super::*;
use sophia_9p_authority::windows::{ImagePath, LinkEnded};
use sophia_9p_client::pipeline::{Pipeline, PipelineError, Reply};
use sophia_9p_client::records::{Fid, Tag};
use sophia_protocol::application_files::{AppReply, AppRequest, CreateRefusal};

const LIMIT: Duration = Duration::from_secs(10);

struct Bootstrap(PathBuf);
impl Drop for Bootstrap {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn a_launched_application_logs_in_is_refused_a_window_and_loses_access_on_revocation() {
    let mut f = Fixture::new();
    std::fs::write(
        f.root.join("recipe"),
        "namespace-recipe 1\nmount application roles/application\n",
    )
    .unwrap();
    let executable = std::env::current_exe().unwrap();
    let bootstrap = Bootstrap(
        executable.with_file_name(format!("recipe-window-bootstrap-{}", std::process::id())),
    );
    let status = std::process::Command::new("/usr/bin/cc")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-O2"])
        .arg(
            "-DSOPHIA_TEST_CHILD=\"namespace_launch::tests::window_dispatch::recipe_window_child\"",
        )
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/support/lock_rust_bootstrap.c"
        ))
        .arg("-o")
        .arg(&bootstrap.0)
        .status()
        .unwrap();
    assert!(status.success());
    let reports = f.root.join("reports");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&reports)
        .unwrap();
    let report = reports.join("progress");
    let mut request = f.request();
    let mut policy = request.recipe.policy().clone();
    policy.profile = NamespaceRecipeProfile::Native;
    request.recipe = LoadedNamespaceRecipe::load(&policy, &f.root)
        .unwrap()
        .into();
    let mut endpoint = request.approved.remove("inspection").unwrap();
    endpoint.service.interface = "application".into();
    endpoint.audience = 8;
    let reference = endpoint.service.clone();
    request.approved.insert("application".into(), endpoint);
    request.launch = ProcessLaunchSpec::new(&bootstrap.0)
        .arg(&executable)
        .arg("unused")
        .arg(&report)
        .protection_domain(
            ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])
                .unwrap()
                .path(ProtectionPath::read_only(&executable))
                .unwrap()
                .path(ProtectionPath::read_write(&reports))
                .unwrap(),
        );
    let mut pending = f
        .service
        .start(
            request,
            &mut f.auth.coordinator,
            f.wake.notifier(),
            Instant::now(),
        )
        .unwrap();
    let deadline = Instant::now() + LIMIT;
    let mut running = loop {
        assert!(Instant::now() < deadline, "application startup deadline");
        f.auth.tick();
        if let Some(running) = pending
            .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
            .unwrap()
        {
            break running;
        }
    };
    let (links, linked) = std::sync::mpsc::channel();
    let windows = ApplicationWindows {
        images: ImagePath::Unproved,
        links,
    };
    let mut other = reference.clone();
    other.interface = "portal-client".into();
    assert!(
        running
            .serve_application(&other, windows.clone(), f.wake.notifier())
            .is_err()
    );
    running
        .serve_application(&reference, windows, f.wake.notifier())
        .unwrap();
    while std::fs::read_to_string(&report).ok().as_deref() != Some("waiting\n") {
        assert!(
            Instant::now() < deadline,
            "the application waits for a reply"
        );
        f.auth.tick();
        assert!(running.poll(&f.auth.coordinator).unwrap().is_none());
    }
    let mut link = linked.try_recv().expect("one link for the connection");
    assert_eq!(link.notice(), Ok(None));
    running.names.as_mut().unwrap().revoke_grants();
    loop {
        assert!(Instant::now() < deadline, "the application ends");
        f.auth.tick();
        let supervisor = running.supervisor.as_mut().unwrap();
        supervisor.poll().unwrap();
        if let Some(status) = supervisor.take_exit_status() {
            assert!(status.success());
            break;
        }
    }
    assert_eq!(std::fs::read_to_string(&report).unwrap(), "revoked\n");
    drop(running);
    assert_eq!(link.notice(), Err(LinkEnded));
    assert!(linked.try_recv().is_err(), "and no other");
    f.reclaimed();
}

fn reply(pipe: &mut Pipeline, tag: Tag) -> Reply {
    pipe.wait(tag, Instant::now() + LIMIT).unwrap()
}

fn walk(pipe: &mut Pipeline, root: Fid, name: &[u8]) -> (Reply, Fid) {
    let (tag, fid) = pipe.walk(root, &[name]).unwrap();
    (reply(pipe, tag), fid)
}

#[test]
#[ignore = "parent launches this application through the recipe scheduler"]
fn recipe_window_child() {
    let report = std::env::var_os("SOPHIA_TEST_LOCK_REPORT").unwrap();
    let directory = std::env::var_os(NAMESPACE_DIRECTORY_ENV).unwrap();
    let stdin = std::io::stdin();
    rustix::io::fcntl_setfd(&stdin, rustix::io::FdFlags::CLOEXEC).unwrap();
    let relay =
        std::os::unix::net::UnixStream::from(rustix::io::fcntl_dupfd_cloexec(&stdin, 3).unwrap());
    let names = sophia_namespace_client::Namespace::open(std::path::Path::new(&directory)).unwrap();
    let mut client = sophia_launch_client::Client::over(
        names.connect("roles/application").unwrap(),
        relay,
        NAMESPACE_CLIENT_UNAME,
        b"application",
    )
    .unwrap();
    let deadline = Instant::now() + LIMIT;
    while !client.ready() {
        assert!(Instant::now() < deadline);
        client.poll().unwrap();
        client.wait_for_io(Duration::from_millis(20)).unwrap();
    }
    let mut admitted = client.into_authenticated().unwrap();
    let pipe = &mut admitted.role;

    let absent = walk(pipe, admitted.root, b"pixel-channel-v1").0;
    assert!(matches!(absent, Reply::Error(errno) if errno.0 == 2));
    let (walked, app) = walk(pipe, admitted.root, b"app-v1");
    assert!(matches!(walked, Reply::Walk(qids) if qids.len() == 1));
    let tag = pipe.lopen(app, 2).unwrap();
    assert!(matches!(reply(pipe, tag), Reply::Lopen { .. }));

    let create = AppRequest::Create {
        request: 1,
        width: 640,
        height: 480,
    };
    let tag = pipe.write(app, 0, &create.encode().unwrap()).unwrap();
    assert!(matches!(reply(pipe, tag), Reply::Write(48)));
    let tag = pipe.read(app, 0, 48).unwrap();
    let Reply::Read(bytes) = reply(pipe, tag) else {
        panic!("an answer to Create");
    };
    assert!(matches!(
        AppReply::decode(&bytes).unwrap(),
        AppReply::Refused {
            request: 1,
            cause: CreateRefusal::NoPixelPath,
            ..
        }
    ));

    let pending = pipe.read(app, 0, 48).unwrap();
    pipe.poll().unwrap();
    std::fs::write(&report, "waiting\n").unwrap();
    match pipe.wait(pending, Instant::now() + LIMIT) {
        Ok(Reply::Error(errno)) => assert_eq!(errno.0, 116),
        Err(PipelineError::Io(
            std::io::ErrorKind::UnexpectedEof
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::BrokenPipe,
        )) => {}
        other => panic!("a revoked read returned {other:?}"),
    }
    std::fs::write(report, "revoked\n").unwrap();
}
