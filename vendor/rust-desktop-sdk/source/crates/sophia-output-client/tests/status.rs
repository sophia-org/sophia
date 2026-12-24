//! The status line reader on its own, with no wire (Sophia t257).
use sophia_9p_client::pipeline::Reply;
use sophia_9p_records::{Errno, Fid, Qid, QidKind};
use sophia_output_client::status::{Error, Fetch, Operation, STATUS_BYTES, Status, parse};
use sophia_output_protocol::output_files::OutputFileLimits;

const EPOCH: u64 = 7;
const SELECTED: u64 = 3;

fn line(records: u32, bytes: u32) -> Vec<u8> {
    format!(
        "sophia-output-status version=1 epoch={EPOCH} selected={SELECTED} journal_records={records} journal_bytes={bytes}\n"
    )
    .into_bytes()
}
fn file() -> Qid {
    Qid {
        kind: QidKind::File,
        version: 0,
        path: 9,
    }
}
fn fetch() -> Fetch {
    Fetch::new(EPOCH, SELECTED, OutputFileLimits::default())
}
/// Walk and open, the server advertising `iounit`.
fn opened(iounit: u32) -> Fetch {
    let mut fetch = fetch();
    assert_eq!(fetch.operation(8192), Ok(Some(Operation::Walk)));
    fetch.issued(8192, Fid(5)).unwrap();
    assert_eq!(fetch.operation(8192), Ok(None));
    assert_eq!(fetch.reply(Reply::Walk(vec![file()])), Ok(None));
    assert_eq!(fetch.operation(8192), Ok(Some(Operation::Open(Fid(5)))));
    fetch.issued(8192, Fid::NOFID).unwrap();
    assert_eq!(
        fetch.reply(Reply::Lopen {
            qid: file(),
            iounit
        }),
        Ok(None)
    );
    fetch
}
/// Serve `text` as a server that refuses any read above `limit`, and return
/// the result with the size of each read asked for.
fn read(fetch: &mut Fetch, text: &[u8], limit: usize) -> (Result<Option<Status>, Error>, Vec<u32>) {
    let mut counts = vec![];
    loop {
        let Some(Operation::Read { fid, offset, count }) = fetch.operation(8192).unwrap() else {
            panic!("expected a read")
        };
        assert_eq!(fid, Fid(5));
        assert!(count as usize <= limit, "read of {count} above {limit}");
        counts.push(count);
        fetch.issued(8192, Fid::NOFID).unwrap();
        let start = (offset as usize).min(text.len());
        let end = (start + count as usize).min(text.len());
        match fetch.reply(Reply::Read(text[start..end].to_vec())) {
            Ok(None) if start != end => (),
            result => return (result, counts),
        }
    }
}

#[test]
fn every_read_stays_within_the_iounit_and_the_result_follows_the_clunk() {
    let text = line(2, 112);
    let mut fetch = opened(7);
    let (result, counts) = read(&mut fetch, &text, 7);
    assert_eq!(result, Ok(None));
    // The whole line in sevens, then one read that finds the end.
    assert_eq!(counts.len(), text.len().div_ceil(7) + 1);
    assert_eq!(fetch.operation(8192), Ok(Some(Operation::Clunk(Fid(5)))));
    fetch.issued(8192, Fid::NOFID).unwrap();
    assert_eq!(
        fetch.reply(Reply::Clunk),
        Ok(Some(Status::Available {
            epoch: EPOCH,
            selected_capabilities: SELECTED,
            journal_records: 2,
            journal_bytes: 112,
        }))
    );
    // Without an iounit one read takes the line and one finds the end.
    let mut fetch = opened(0);
    assert_eq!(
        read(&mut fetch, &text, STATUS_BYTES).1,
        [160, (STATUS_BYTES - text.len()) as u32]
    );
}

#[test]
fn only_a_refused_walk_is_an_older_server() {
    let mut walk = fetch();
    walk.issued(8192, Fid(5)).unwrap();
    assert_eq!(
        walk.reply(Reply::Error(Errno(2))),
        Ok(Some(Status::Unsupported))
    );
    let mut denied = fetch();
    denied.issued(8192, Fid(5)).unwrap();
    assert_eq!(
        denied.reply(Reply::Error(Errno(13))),
        Err(Error::Remote(13))
    );

    let mut open = fetch();
    open.issued(8192, Fid(5)).unwrap();
    open.reply(Reply::Walk(vec![file()])).unwrap();
    open.issued(8192, Fid::NOFID).unwrap();
    assert_eq!(open.reply(Reply::Error(Errno(2))), Err(Error::Remote(2)));

    let mut read = opened(0);
    read.issued(8192, Fid::NOFID).unwrap();
    assert_eq!(read.reply(Reply::Error(Errno(2))), Err(Error::Remote(2)));
}

#[test]
fn a_reply_longer_than_asked_or_past_the_ceiling_is_refused() {
    let mut fetch = opened(7);
    fetch.issued(8192, Fid::NOFID).unwrap();
    assert_eq!(fetch.reply(Reply::Read(vec![b's'; 8])), Err(Error::Invalid));
    // 160 bytes and still no end: the next byte is one too many.
    let mut long = line(0, 0);
    long.pop();
    long.resize(STATUS_BYTES + 1, b' ');
    let mut fetch = opened(0);
    assert_eq!(read(&mut fetch, &long, STATUS_BYTES).0, Err(Error::Invalid));
    // A reply with no request outstanding.
    assert_eq!(opened(0).reply(Reply::Clunk), Err(Error::Invalid));
}

#[test]
fn only_the_exact_negotiated_line_parses() {
    let limits = OutputFileLimits::default();
    let ok = |text: &str| parse(text.as_bytes(), EPOCH, SELECTED, limits).is_some();
    assert!(ok(
        "sophia-output-status version=1 epoch=7 selected=3 journal_records=0 journal_bytes=0\n"
    ));
    assert!(ok(
        "sophia-output-status version=1 epoch=7 selected=3 journal_records=64 journal_bytes=16384\n"
    ));
    assert!(ok(
        "sophia-output-status version=1 epoch=7 selected=3 journal_records=2 journal_bytes=64\n"
    ));
    for bad in [
        "sophia-output-status version=1 epoch=8 selected=3 journal_records=0 journal_bytes=0\n",
        "sophia-output-status version=1 epoch=7 selected=1 journal_records=0 journal_bytes=0\n",
        "sophia-output-status version=1 epoch=7 selected=none journal_records=0 journal_bytes=0\n",
        "sophia-output-status version=2 epoch=7 selected=3 journal_records=0 journal_bytes=0\n",
        "sophia-wm-status version=1 epoch=7 selected=3 journal_records=0 journal_bytes=0\n",
        "sophia-output-status version=1 epoch=07 selected=3 journal_records=0 journal_bytes=0\n",
        "sophia-output-status version=1 epoch=7 selected=3 journal_records=0 journal_bytes=0",
        "sophia-output-status version=1 epoch=7 selected=3 journal_records=0 journal_bytes=0\n\n",
        "sophia-output-status version=1 epoch=7 selected=3  journal_records=0 journal_bytes=0\n",
        "sophia-output-status version=1 epoch=7 selected=3 journal_records=65 journal_bytes=2080\n",
        "sophia-output-status version=1 epoch=7 selected=3 journal_records=1 journal_bytes=16385\n",
        "sophia-output-status version=1 epoch=7 selected=3 journal_records=1 journal_bytes=0\n",
        "sophia-output-status version=1 epoch=7 selected=3 journal_records=0 journal_bytes=32\n",
        "sophia-output-status version=1 epoch=7 selected=3 journal_records=2 journal_bytes=63\n",
        "sophia-output-status version=1 epoch=7 selected=3 journal_records=18446744073709551616 journal_bytes=0\n",
        "",
    ] {
        assert!(!ok(bad), "{bad:?}");
    }
}
