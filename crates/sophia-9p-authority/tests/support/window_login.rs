//! The export behind the login wrapper that Session uses. The verdicts are
//! supplied here: this is no evidence of launch authentication.
use super::*;
use sophia_9p::{Fid, authentication::Attempt};
use sophia_file_authentication::{AuthenticatedFiles, FileAuthentication, ProtectedFiles};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

const ID: ConnectionId = ConnectionId(1);

#[path = "window_application.rs"]
mod application;
use application::Application;

impl Application {
    fn epoch(&self) -> Option<Epoch> {
        self.files.files().clients.get(&ID).map(|c| c.epoch)
    }
}

#[test]
fn only_a_verified_login_attaches_an_application_and_only_once() {
    let mut app = Application::new(ImagePath::TestProducer);
    assert_eq!(app.attach(0, u32::MAX), Err(EACCES), "no login");
    let qid = app.auth(9).unwrap();
    let path = u64::from_le_bytes(qid[5..13].try_into().unwrap());
    assert!(path & 7 == 7, "no file has this number");

    app.verified.store(false, Relaxed);
    assert_eq!(app.attach(0, 9), Err(EACCES));
    assert_eq!(app.epoch(), None, "a refused login leaves nothing behind");

    app.verified.store(true, Relaxed);
    app.attach(0, 9).unwrap();
    app.open_app(0, 1).unwrap();
    assert_eq!(app.attach(5, 9), Err(EACCES));
    assert_eq!(app.attach(5, u32::MAX), Err(EACCES));
}

#[test]
fn a_reset_ends_the_windows_and_asks_for_a_new_login() {
    let mut app = Application::new(ImagePath::TestProducer);
    app.auth(9).unwrap();
    app.attach(0, 9).unwrap();
    app.open_app(0, 1).unwrap();
    let before = app.epoch().unwrap();

    app.version();
    assert_eq!(app.epoch(), None);
    assert_eq!(app.attach(0, u32::MAX), Err(EACCES));
    app.auth(9).unwrap();
    app.attach(0, 9).unwrap();
    assert_ne!(app.epoch(), Some(before));
    app.open_app(0, 1).unwrap();
}

#[test]
fn an_ended_login_or_a_revoked_connection_reaches_no_file() {
    let mut app = Application::new(ImagePath::TestProducer);
    app.auth(9).unwrap();
    app.attach(0, 9).unwrap();
    app.verified.store(false, Relaxed);
    assert_eq!(app.open_app(0, 1), Err(ESTALE));

    app.verified.store(true, Relaxed);
    assert!(app.files.files_mut().revoke(ID));
    assert_eq!(app.open_app(0, 1), Err(ESTALE));
    assert_eq!(app.attach(5, 9), Err(EACCES), "revoked for good");
    app.version();
    app.auth(9).unwrap();
    assert_eq!(app.attach(0, 9), Err(EACCES));
}

#[test]
fn the_first_keymap_is_there_from_the_login_on_and_after_a_reset() {
    let mut app = Application::new(ImagePath::TestProducer);
    let files = app.files.files_mut();
    let long = vec![b' '; crate::windows::MAX_KEYMAP_BYTES + 1];
    assert!(!files.start_with_keymap(long.into()) && !files.start_with_keymap(Arc::from([])));
    assert!(files.start_with_keymap(Arc::from(&b"keymap"[..])));
    for _ in 0..2 {
        app.auth(9).unwrap();
        app.attach(0, 9).unwrap();
        let client = &app.files.files().clients[&ID];
        assert_eq!(client.keymap, Some((1, Arc::from(&b"keymap"[..]))));
        app.version();
    }
}

#[test]
fn login_numbers_run_out_before_they_repeat() {
    let mut files = WindowExport::new();
    files.logins = (u64::MAX >> 3) - 1;
    assert_eq!(files.allocate_auth_qid(), Ok(u64::MAX));
    for _ in 0..2 {
        assert_eq!(files.allocate_auth_qid(), Err(Errno::ENOSPC));
    }
}

#[test]
fn a_reset_drops_an_open_window_the_keymap_and_an_unread_answer() {
    let mut app = Application::new(ImagePath::TestProducer);
    app.auth(9).unwrap();
    app.attach(0, 9).unwrap();
    app.open_app(0, 1).unwrap();
    let keymap = Arc::from(&b"keymap"[..]);
    assert!(app.files.files_mut().publish_keymap(ID, keymap));
    let create = AppRequest::Create {
        request: 1,
        width: 0,
        height: 0,
    };
    let mut body = 1u32.to_le_bytes().to_vec();
    body.extend(0u64.to_le_bytes());
    body.extend((APPLICATION_RECORD_BYTES as u32).to_le_bytes());
    body.extend(create.encode().unwrap());
    app.ask(118, &body).unwrap();
    let client = &app.files.files().clients[&ID];
    assert_eq!((client.windows.len(), client.replies.len()), (1, 1));

    app.version();
    app.auth(9).unwrap();
    app.attach(0, 9).unwrap();
    let client = &app.files.files().clients[&ID];
    assert!(client.windows.is_empty() && client.replies.is_empty());
    assert!(client.keymap.is_none() && !client.app_open && !client.creating);
}
