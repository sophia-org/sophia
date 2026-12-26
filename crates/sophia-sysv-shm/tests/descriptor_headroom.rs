//! Alone in its process, because it lowers the descriptor limit.
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use sophia_sysv_shm::{AccessError, ClientFile};

#[test]
fn attached_files_leave_descriptors_for_everything_else() {
    let maximum = getrlimit(Resource::Nofile).maximum;
    setrlimit(
        Resource::Nofile,
        Rlimit {
            current: Some(80),
            maximum,
        },
    )
    .unwrap();
    let source = rustix::fs::memfd_create("client", rustix::fs::MemfdFlags::empty()).unwrap();
    rustix::fs::ftruncate(&source, 64).unwrap();
    let mut kept = Vec::new();
    let refusal = loop {
        match ClientFile::attach(source.try_clone().unwrap(), true) {
            Ok(file) => kept.push(file),
            Err(refusal) => break refusal,
        }
    };
    assert_eq!(refusal, AccessError::TooManyFiles);
    assert!(kept.len() > 40, "{}", kept.len());
    let others: Vec<_> = (0..16).map(|_| source.try_clone().unwrap()).collect();
    drop((others, kept));
    assert!(ClientFile::attach(source, true).is_ok());
}
