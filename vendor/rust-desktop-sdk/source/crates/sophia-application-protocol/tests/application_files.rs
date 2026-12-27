use sophia_application_protocol::{Record, Stream};

#[test]
fn every_row_in_the_draft() {
    let rows = include_str!("../../../spec/golden/sophia-application-files-v1.tsv");
    let mut count = (0, 0);
    for row in rows.lines().filter(|r| !r.starts_with('#')) {
        let parts: Vec<_> = row.split('\t').collect();
        let [name, file, writer, verdict, hex] = parts[..] else {
            panic!("{row}")
        };
        let stream = match (file, writer) {
            ("app-v1", "client") => Stream::Request,
            ("app-v1", "session") => Stream::Answer,
            ("events", "client") => Stream::Ack,
            ("events", "session") => Stream::Event,
            _ => panic!("{row}"),
        };
        let hex = if hex == "-" { "" } else { hex };
        let bytes: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        match (verdict, Record::decode(stream, &bytes)) {
            ("ok", Ok(record)) => {
                assert_eq!(stream, record.stream(), "{name}");
                assert_eq!(record.encode().unwrap().as_slice(), &bytes, "{name}");
                count.0 += 1;
            }
            ("reject", Err(_)) => count.1 += 1,
            (_, got) => panic!("{name}: expected {verdict}, got {got:?}"),
        }
    }
    assert_eq!(count, (78, 319));
}
