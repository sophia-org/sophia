//! The discovery record of draft shell revision 22, from the bytes that both
//! SDKs share. A script wrote them from the layout, without either codec.
#![cfg(feature = "experimental-shell-r22")]
use sophia_shell_protocol::shell_r22::discovery::*;

fn rows() -> impl Iterator<Item = (&'static str, bool, bool, Vec<u8>)> {
    include_str!("fixtures/shell_r22_discovery.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let cells: Vec<_> = line.split('\t').collect();
            let [name, _, overlay, result, hex] = cells[..] else {
                panic!("{line}")
            };
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
                .collect();
            (name, overlay == "1", result == "accept", bytes)
        })
}

/// The bytes of a row, from the values that were read.
fn written(target: &Target) -> Vec<u8> {
    let role = match target.role {
        TargetRole::Bar => 1,
        TargetRole::Popout => 2,
        TargetRole::Overlay => 4u64,
    };
    [
        target.allocation.id,
        target.allocation.generation,
        target.output.id,
        target.output.generation,
        target.width,
        target.height,
        target.binding_generation,
        u64::from(target.source) | role << 32,
    ]
    .iter()
    .flat_map(|word| word.to_le_bytes())
    .collect()
}

#[test]
fn every_shared_record_is_read_as_the_table_says() {
    let mut seen = [0; 2];
    for (name, overlay, accept, bytes) in rows() {
        seen[usize::from(accept)] += 1;
        let read = decode(&bytes, overlay);
        assert_eq!(read.is_ok(), accept, "{name}: {read:?}");
        let Ok(read) = read else { continue };
        assert!(bytes.len() <= MAX_DISCOVERY_BYTES, "{name}");
        let grant = read.grant;
        let head = [
            grant.connection_epoch,
            grant.content_grant_epoch,
            read.channel,
        ];
        let head: Vec<u8> = head.iter().flat_map(|word| word.to_le_bytes()).collect();
        assert_eq!(head, bytes[8..32], "{name}");
        let same: Vec<u8> = read.targets.iter().flat_map(written).collect();
        assert_eq!(same, bytes[40..], "{name}");
    }
    assert_eq!(seen, [80, 18]);
}
