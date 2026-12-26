//! Focused-window labels (Sophia t043): fetched and delivered only at
//! revision 10 with bit 22.
use super::*;

fn label_bar(revision: u16, extra: u64) -> Profile {
    Profile {
        revision,
        ..bar(SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS | extra)
    }
}

fn labels(generation: u64, text: Option<&str>) -> ShellFocusedLabels {
    ShellFocusedLabels {
        connection_epoch: EPOCH,
        generation,
        labels: text
            .map(|text| ShellFocusedLabel {
                output: OutputId::from_raw(1),
                output_generation: 2,
                label: Some(DisplayLabel {
                    text: text.into(),
                    redacted: false,
                }),
            })
            .into_iter()
            .collect(),
    }
}

fn announce(peer: &mut Peer, value: &ShellFocusedLabels, qid: u64) -> u64 {
    let bytes = encode_shell_file_focused_labels(
        object_header(ShellFileKind::FocusedLabels, EPOCH),
        &ShellFileFocusedLabels {
            transaction: tx(70),
            labels: value.clone(),
        },
    )
    .unwrap();
    publish(peer, "focused-labels", qid, bytes, usize::MAX);
    let sequence = peer.next_sequence();
    let event = peer.published(ShellFileKind::FocusedLabels, value.generation, qid);
    peer.push(event);
    sequence
}

#[test]
fn a_set_then_a_clear_are_delivered_and_acknowledged() {
    let (mut connection, mut peer) = connect(label_bar(10, SOPHIA_SHELL_CAPABILITY_FOCUSED_LABEL));
    for (generation, text) in [(1, Some("Editor")), (2, None)] {
        let value = labels(generation, text);
        let sequence = announce(&mut peer, &value, generation + 4);
        let delivered = next(
            &mut connection,
            &mut peer,
            ShellConnection::take_focused_labels,
        );
        assert_eq!(delivered, (tx(70), value));
        drive(&mut connection, &mut peer, |_, peer| {
            peer.acks.iter().any(|ack| ack.sequence == sequence)
        })
        .unwrap();
        assert_eq!(connection.take_focused_labels(), Ok(None));
    }
}

/// A bar that has not taken the old label must never see it after a clear.
#[test]
fn a_clear_replaces_an_undelivered_set() {
    let (mut connection, mut peer) = connect(label_bar(10, SOPHIA_SHELL_CAPABILITY_FOCUSED_LABEL));
    for (generation, text) in [(1, Some("Editor")), (2, None)] {
        let sequence = announce(&mut peer, &labels(generation, text), generation + 4);
        drive(&mut connection, &mut peer, |_, peer| {
            peer.acks.iter().any(|ack| ack.sequence == sequence)
        })
        .unwrap();
    }
    assert_eq!(
        connection.take_focused_labels(),
        Ok(Some((tx(70), labels(2, None))))
    );
    assert_eq!(connection.take_focused_labels(), Ok(None));
}

#[test]
fn labels_without_the_bit_or_at_another_revision_are_refused() {
    // The peer announces with the raw kind, as a faulty server would.
    for (revision, extra) in [
        (10, 0),
        (9, SOPHIA_SHELL_CAPABILITY_FOCUSED_LABEL),
        (6, SOPHIA_SHELL_CAPABILITY_FOCUSED_LABEL),
    ] {
        let (mut connection, mut peer) = connect(label_bar(revision, extra));
        let body = encode_shell_file_object_published_body_at_revision(
            ShellFileObjectPublished {
                object: ShellFileKind::FocusedLabels,
                generation: 1,
                qid: 5,
            },
            10,
        )
        .unwrap();
        let event = peer.event(ShellFileKind::ObjectPublished, &body);
        peer.push(event);
        fail(&mut connection, &mut peer);
        assert!(peer.opens.is_empty(), "revision {revision}: fetched");
        assert!(peer.acks.is_empty(), "revision {revision}: acknowledged");
    }
}
