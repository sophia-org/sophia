//! macOS has no sealed image storage or packet channel, so both refuse.
#![cfg(target_os = "macos")]

use sophia_image_producer::{ProducerError, connect, create_isb, create_mapped_isb};

#[test]
fn image_storage_and_channel_are_refused() {
    let refused = Some(ProducerError::Refused);
    assert_eq!(create_isb(1, 1).err(), refused);
    assert_eq!(create_mapped_isb(1, 1, 4).err(), refused);
    assert_eq!(
        connect(std::path::Path::new("/tmp"), "image").err(),
        refused
    );
    assert_eq!(create_isb(0, 1).err(), Some(ProducerError::Argument));
}
