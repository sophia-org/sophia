//! Transfer uses the window's own delivered Configure history. Nothing
//! here creates a ring for a transfer or gives the peer a destination.
use super::*;

#[test]
fn only_a_sent_size_on_the_open_grant_can_be_answered() {
    let mut export = WindowExport::new();
    let mut peer = Peer::new(&mut export, ID.0, ImagePath::Granted(grant()));
    let name = peer.window(&mut export, 1);
    peer.events(&mut export, EVENTS_FID, name).unwrap();
    assert!(export.configure(ID, name, (101, 99), 180));
    assert!(export.channel_opened(ID));
    assert_eq!(export.transfer_configure(ID, name, grant(), 1), None);
    let serial = width(peer.event(&mut export, EVENTS_FID)).0;
    assert_eq!(
        export.transfer_configure(ID, name, grant(), serial),
        Some((152, 149))
    );
    let mut other = *grant().channel();
    other.epochs.channel_generation += 1;
    assert!(!export.accept_transfer(ID, name, PixelGrant::new(other).unwrap(), serial));
    assert!(!export.accept_transfer(ConnectionId(2), name, grant(), serial));
    assert!(export.accept_transfer(ID, name, grant(), serial));
    export.end_images(ID, ChannelClosedReason::GrantRevoked);
    assert_eq!(export.transfer_configure(ID, name, grant(), serial), None);
    assert!(!export.accept_transfer(ID, name, grant(), serial));
}

#[test]
fn accepting_a_new_size_retires_the_old_one_and_a_ring_excludes_transfer() {
    let mut app = App::new();
    let first = app.configure;
    app.configure((401, 299));
    let name = app.name;
    assert_eq!(
        app.export.transfer_configure(ID, name, grant(), first),
        Some(SIZE)
    );
    assert!(app.export.accept_transfer(ID, name, grant(), app.configure));
    assert!(!app.export.accept_transfer(ID, name, grant(), first));
    app.control(app.request(7)).unwrap();
    assert!(!app.export.accept_transfer(ID, name, grant(), app.configure));
}
