use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
pub fn exchange(s: &mut UnixStream, request: u8, reply: u8, body: impl FnOnce(&[u8]) -> Vec<u8>) {
    let mut h = [0; 7];
    s.read_exact(&mut h).unwrap();
    assert_eq!(h[4], request);
    let n = u32::from_le_bytes(h[..4].try_into().unwrap()) as usize;
    assert!((7..=8192).contains(&n));
    let mut b = vec![0; n - 7];
    s.read_exact(&mut b).unwrap();
    let r = body(&b);
    h[..4].copy_from_slice(&((7 + r.len()) as u32).to_le_bytes());
    h[4] = reply;
    s.write_all(&h).unwrap();
    s.write_all(&r).unwrap();
}
