//! Check both selections against complete request records. Decoding a
//! retained scene alone grants no stream credit or resource lease.
use super::*;

#[test]
fn retained_layout_does_not_enable_ring_offers() {
    let cases = include_str!("../../../../protocol/golden/sophia-shell-transfer-frames-v1.tsv");
    for mask in [0x0800_0783, 0x0804_0783] {
        let mut files = ShellFiles::awaiting_negotiation(
            1,
            "bar",
            false,
            JournalBounds {
                bytes: 65536,
                reserve_bytes: 512,
            },
            100,
            Instant::now(),
        );
        let limits = ContentLimits::prototype(ContentGrant {
            connection_epoch: 1,
            content_grant_epoch: 1,
        });
        files
            .complete_negotiation_with_image_revision(Some((vec![], limits)), mask, 18)
            .unwrap();
        assert_eq!(files.image_revision, 0);
        assert!(!files.image_disclosed());
        let mut counts = [0; 2];
        for row in cases.lines().skip(1) {
            let mut fields = row.split('\t');
            let allowed = fields.next().unwrap() == "allow";
            let name = fields.next().unwrap();
            let hex = fields.nth(1).unwrap();
            let bytes: Vec<_> = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect();
            let decoded = files.decode_sft_input(&bytes);
            if mask == 0x0804_0783 && allowed {
                assert!(matches!(decoded, Ok(Inbound::Frame(_))), "{name}");
                counts[0] += 1;
            } else {
                assert!(matches!(decoded, Err(Errno::EACCES)), "{name}");
                counts[1] += 1;
            }
        }
        assert_eq!(counts, if mask == 0x0804_0783 { [4, 2] } else { [0, 6] });
    }
}
