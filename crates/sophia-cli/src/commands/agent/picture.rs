//! Takes the picture that Session has ready, and writes it as PNG.
use super::{LIMIT, Result};
use sophia_linux_peer::{SealedMapping, receive_rights};
use std::{
    io::{ErrorKind, Write},
    os::{
        fd::AsFd,
        unix::{fs::OpenOptionsExt, net::UnixStream},
    },
    path::Path,
    time::{Duration, Instant},
};

pub(super) struct Picture {
    pub width: u32,
    pub height: u32,
    pixels: SealedMapping,
}

impl Picture {
    /// None if Session did not hand it over, such as when access has ended.
    pub fn take(socket: &Path, serial: u64) -> Result<Option<Self>> {
        let stream = UnixStream::connect(socket)?;
        stream.set_nonblocking(true)?;
        let end = Instant::now() + LIMIT;
        let mut record = [0; 32];
        let mut received = loop {
            match receive_rights(stream.as_fd(), &mut record) {
                Ok(received) => break received,
                Err(error) if error.kind() == ErrorKind::WouldBlock && Instant::now() < end => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(error) if error.kind() == ErrorKind::ConnectionReset => return Ok(None),
                Err(error) => return Err(error.into()),
            }
        };
        if received.bytes == 0 {
            return Ok(None);
        }
        let number = |at: usize| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
        let long = |at: usize| u64::from_le_bytes(record[at..at + 8].try_into().unwrap());
        let (width, height) = (number(8), number(12));
        let length = u64::from(width) * 4 * u64::from(height);
        let file = received.descriptors[0].take();
        let (true, Some(file)) = (
            received.bytes == record.len()
                && received.count == 1
                && long(0) == serial
                && u64::from(number(16)) == u64::from(width) * 4
                && &record[20..24] == b"RGBA"
                && long(24) == length,
            file,
        ) else {
            return Err("not the picture that was asked for".into());
        };
        // It refuses a file that anyone could still change.
        let pixels = SealedMapping::map(file, usize::try_from(length)?)?;
        Ok(Some(Self {
            width,
            height,
            pixels,
        }))
    }

    /// Without the fourth byte, which means nothing on a screen.
    pub fn png(&self) -> Vec<u8> {
        png(self.width, self.height, self.pixels.bytes())
    }
}

/// To a file that is not there yet. Session itself writes none.
pub(super) fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    let mut file = options
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(path);
    })
}

fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row = width as usize * 4;
    let mut plain = Vec::with_capacity((row + 1) * height as usize);
    for line in rgba.chunks_exact(row) {
        // This row has no filter.
        plain.push(0);
        plain.extend(line.as_chunks::<4>().0.iter().flat_map(|pixel| &pixel[..3]));
    }
    let mut header = Vec::from(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    // Eight bits, red, green and blue, and nothing special.
    header.extend([8, 2, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    // The fastest level: a picture is looked at once.
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(&plain, 1);
    for (kind, data) in [
        (b"IHDR", &header),
        (b"IDAT", &packed),
        (b"IEND", &Vec::new()),
    ] {
        png.extend((data.len() as u32).to_be_bytes());
        let start = png.len();
        png.extend(kind);
        png.extend(data);
        let sum = crc(&png[start..]);
        png.extend(sum.to_be_bytes());
    }
    png
}

fn crc(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut byte = 0;
        while byte < 256 {
            let (mut value, mut bit) = (byte as u32, 0);
            while bit < 8 {
                value = (value >> 1) ^ (0xedb8_8320 * (value & 1));
                bit += 1;
            }
            table[byte] = value;
            byte += 1;
        }
        table
    };
    let step = |sum: u32, byte: &u8| (sum >> 8) ^ TABLE[usize::from(sum as u8 ^ byte)];
    !bytes.iter().fold(u32::MAX, step)
}

pub(super) fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let at = |index: usize| u32::from(three.get(index).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for place in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * place)) as usize & 63];
            text.push(if place > three.len() {
                '='
            } else {
                letter.into()
            });
        }
    }
    text
}
