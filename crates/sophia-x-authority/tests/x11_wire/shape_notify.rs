// ShapeNotify is told to the clients that selected it with ShapeSelectInput
// and to no other, whoever set the shape (t454).

#[cfg(unix)]
mod shape_notify {
    use super::colormap_notify::{connected, next_event, routed_service, sync};
    use super::*;
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    fn set_input(order: XByteOrder, client: &mut UnixStream, window: u32, width: i32) {
        let rect = Rect { x: 1, y: 2, width, height: 4 };
        client
            .write_all(&shape_rectangles_request(
                order, X_SHAPE_OP_SET, X_SHAPE_KIND_INPUT, X_SHAPE_ORDERING_UNSORTED, window, 0, 0, &[rect],
            ))
            .unwrap();
    }

    fn select(order: XByteOrder, client: &mut UnixStream, window: u32, enable: bool) {
        client.write_all(&shape_select_input_request(order, window, enable)).unwrap();
        assert!(sync(order, client).is_empty(), "{order:?}: selecting answers nothing");
    }

    /// The window and the width a notice for the input shape carries.
    fn notice(order: XByteOrder, record: &[u8; 32]) -> (u32, u16) {
        assert_eq!((record[0], record[1]), (X_SHAPE_FIRST_EVENT, X_SHAPE_KIND_INPUT), "{order:?}: {record:?}");
        (read_u32(order, &record[4..8]), read_u16(order, &record[12..14]))
    }

    #[test]
    fn a_shape_change_is_told_to_every_client_that_selected_it_and_to_no_other() {
        for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
            let (socket_path, server) = routed_service("shape", 3);
            let (mut owner, base) = connected(&socket_path, order);
            let (mut watcher, _) = connected(&socket_path, order);
            let (mut bystander, _) = connected(&socket_path, order);
            let window = base + 1;
            owner.write_all(&create_window_request(order, window, 0, 0, 40, 40)).unwrap();
            assert!(sync(order, &mut owner).is_empty());
            assert!(sync(order, &mut bystander).is_empty());
            select(order, &mut watcher, window, true);

            // The client that sets the shape did not select the event.
            set_input(order, &mut owner, window, 10);
            assert!(sync(order, &mut owner).is_empty(), "{order:?}: the setter never selected it");
            assert_eq!(notice(order, &next_event(order, &mut watcher)), (window, 10), "{order:?}: watcher");

            // Once it has, it is told in order with its own request.
            select(order, &mut owner, window, true);
            set_input(order, &mut owner, window, 12);
            let records = sync(order, &mut owner);
            assert_eq!(records.len(), 1, "{order:?}: owner: {records:?}");
            assert_eq!(notice(order, &records[0]), (window, 12), "{order:?}: owner");
            assert_eq!(notice(order, &next_event(order, &mut watcher)), (window, 12), "{order:?}: watcher");

            // Another client's change is told to both, and deselecting ends it.
            select(order, &mut watcher, window, false);
            set_input(order, &mut watcher, window, 14);
            assert!(sync(order, &mut watcher).is_empty(), "{order:?}: no longer selected");
            assert_eq!(notice(order, &next_event(order, &mut owner)), (window, 14), "{order:?}: owner");
            assert!(sync(order, &mut bystander).is_empty(), "{order:?}: no selection, no event");

            drop((owner, watcher, bystander));
            server.join().unwrap().unwrap();
            let _ = std::fs::remove_file(&socket_path);
        }
    }
}
