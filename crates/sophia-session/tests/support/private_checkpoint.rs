#![cfg(test)]
use super::*;

fn header(transaction: u64, size: u32) -> Vec<u8> {
    [transaction.to_le_bytes().as_slice(), &size.to_le_bytes()].concat()
}

fn save(file: &mut Checkpoint, transaction: u64, bytes: &[u8]) {
    file.outcome(Some(transaction));
    let mut request = file.start().unwrap();
    file.write(&mut request, 0, &header(transaction, bytes.len() as u32))
        .unwrap();
    file.write(&mut request, 12, bytes).unwrap();
    assert_eq!(file.write(&mut request, 12, bytes), Err(Errno::ESTALE));
    file.release(true);
}

#[test]
fn recovery_requires_a_complete_commit_and_matching_recipient() {
    let mut store = Store::default();
    let (mut file, mut receipt) = store.begin(4, [8; 32]);
    assert!(matches!(file.start(), Err(Errno::EACCES)));
    save(&mut file, 1, b"old");
    assert!(receipt.collect(1).unwrap());
    let pinned = file.pin().unwrap();
    assert!(matches!(file.pin(), Err(EBUSY)));
    file.outcome(Some(2));
    let mut pending = file.start().unwrap();
    assert!(matches!(file.start(), Err(EBUSY)));
    file.write(&mut pending, 0, &header(2, 5)).unwrap();
    file.write(&mut pending, 12, b"fir").unwrap();
    assert!(!receipt.collect(2).unwrap());
    file.outcome(None);
    assert_eq!(file.write(&mut pending, 15, b"st"), Err(Errno::ESTALE));
    file.release(true);
    assert_eq!(file.size(), 3);
    save(&mut file, 3, b"next");
    assert_eq!(&*pinned, b"old");
    assert!(receipt.collect(3).unwrap());
    drop(receipt);
    assert_eq!(store.begin(5, [8; 32]).0.size(), 0);
    assert_eq!(store.begin(4, [7; 32]).0.size(), 0);
    let (mut replacement, _receipt) = store.begin(4, [8; 32]);
    assert_eq!(&*replacement.pin().unwrap(), b"next");
    file.outcome(Some(4));
    let mut retired = file.start().unwrap();
    file.write(&mut retired, 0, &header(4, 1)).unwrap();
    assert_eq!(file.write(&mut retired, 12, b"x"), Err(Errno::ESTALE));
}

#[test]
fn malformed_or_cancelled_writes_never_replace_the_last_value() {
    let mut store = Store::default();
    let (mut file, mut receipt) = store.begin(1, [1; 32]);
    save(&mut file, 1, b"previous");
    assert!(receipt.collect(1).unwrap());
    for (index, bytes) in [vec![0], header(1, 3), header(4, 0), header(5, 1048577)]
        .iter()
        .enumerate()
    {
        file.outcome(Some(index as u64 + 2));
        let mut pending = file.start().unwrap();
        assert!(file.write(&mut pending, 0, bytes).is_err());
        file.release(true);
    }
    for (offset, data) in [(11, &b"a"[..]), (12, b"abcd"), (12, b"")] {
        file.outcome(Some(6));
        let mut pending = file.start().unwrap();
        file.write(&mut pending, 0, &header(6, 3)).unwrap();
        assert!(file.write(&mut pending, offset, data).is_err());
        file.release(true);
    }
    file.outcome(Some(7));
    let mut upload = file.start().unwrap();
    file.write(&mut upload, 0, &header(7, 2)).unwrap();
    file.write(&mut upload, 12, b"x").unwrap();
    file.release(true);
    assert!(!receipt.collect(7).unwrap());
    assert_eq!(&*file.pin().unwrap(), b"previous");
}

#[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
#[test]
fn replacement_pins_the_latest_complete_value_and_fences_the_old_writer() {
    let store = LiveStore::default();
    assert!(matches!(store.begin(0), Err(Errno::ESTALE)));
    let mut first = store.begin(1).unwrap();
    save(&mut first, 3, b"first");
    save(&mut first, 4, b"latest");
    first.outcome(Some(5));
    let mut pending = first.start().unwrap();
    first.write(&mut pending, 0, &header(5, 5)).unwrap();
    first.write(&mut pending, 12, b"st").unwrap();

    let mut second = store.begin(2).unwrap();
    let pinned = second.pin().unwrap();
    assert_eq!(&*pinned, b"latest");
    assert_eq!(first.write(&mut pending, 14, b"ale"), Err(Errno::ESTALE));
    assert!(matches!(store.begin(2), Err(Errno::ESTALE)));
    save(&mut second, 3, b"replacement");
    assert_eq!(&*pinned, b"latest");
    assert_eq!(&*store.begin(3).unwrap().pin().unwrap(), b"replacement");
    assert_eq!(LiveStore::default().begin(1).unwrap().size(), 0);
}
