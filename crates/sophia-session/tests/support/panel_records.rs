#![cfg(test)]
use super::super::{notable_record, reduced_record};

#[test]
fn panel_record_keeps_the_reason_without_console_output() {
    for record in [
        "sophia_panel_trial schema=1 status=start transport=session_owned slot=0 connection_epoch=1 content_grant_epoch=2",
        "sophia_panel_storage schema=1 status=locked epoch=1 images=2 extent=184320 required=589824 queue=212992 charged=589824",
        "sophia_panel_storage schema=1 status=registration epoch=1 images=2 extent=184320 required=589824 queue=212992 charged=0 pin_stage=register_buffers pin_errno=12",
        "sophia_panel_trial schema=1 status=cause slot=0 stage=Trial cause=outputs_changed next=Rollback connection_epoch=1",
        "sophia_panel_trial schema=1 status=rollback transport=ordinary slot=0 connection_epoch=3 content_grant_epoch=4",
        "sophia_panel_trial schema=1 status=shown slot=0 stage=Rollback connection_epoch=3 content_grant_epoch=4 output=1 output_generation=2 candidate=1 presentation_epoch=1",
        "sophia_panel_trial schema=1 status=refused cause=program",
        "sophia_panel_disposal schema=1 status=disabled epoch=1 cause=unmap",
        "sophia_panel_disposal schema=1 status=disabled cause=unmap",
    ] {
        let reduced = reduced_record(record).unwrap();
        assert_eq!(reduced, record);
        assert!(notable_record(&reduced));
    }
}

#[test]
fn panel_record_omits_activity_and_payloads() {
    for line in [
        "sophia_panel_trial schema=1 status=request connection_epoch=5 matched_pid=1",
        "sophia_panel_trial schema=1 status=visible output=1",
        "sophia_panel_trial schema=1 status=accepted number=1",
        "sophia_panel_trial schema=1 status=refused cause=/tmp/secret",
        "sophia_panel_trial schema=1 status=shown candidate=garbage",
        "sophia_panel_storage schema=1 status=locked pid=123",
        "sophia_panel_disposal schema=1 status=disabled cause=unmap data=text",
    ] {
        assert_eq!(reduced_record(line), None);
    }
}

#[test]
fn panel_record_preserves_completion_and_redacts_an_unknown_cause() {
    let all = "sophia_panel_trial schema=1 status=all_shown slot=0 connection_epoch=1 content_grant_epoch=2 outputs=2 topology=7";
    assert_eq!(reduced_record(all).as_deref(), Some(all));
    assert!(notable_record(all));
    assert!(reduced_record(&all.replace("outputs=2", "outputs=3")).is_none());
    let new = "sophia_panel_trial schema=1 status=cause slot=0 stage=Trial cause=new_retirement_code next=Rollback connection_epoch=1";
    assert_eq!(
        reduced_record(new),
        Some(new.replace("new_retirement_code", "other"))
    );
    assert!(reduced_record(&format!("{new} private=unexpected")).is_none());
}
