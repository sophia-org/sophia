use super::*;

#[test]
fn only_complete_matching_results_can_handoff_a_relay() {
    let read = |body: &str, op| decode(body.as_bytes(), op, UnixStream::pair().unwrap().0);
    let r = r#"{"version":1,"status":"granted","grant":2,"directory":"/grant","lifetime":9,"grants":null}"#;
    let op = Request::Issue("inspect");
    assert!(matches!(
        read(r, op),
        Ok(ResultRecord::Granted { grant: 2, .. })
    ));
    assert!(matches!(read(r, Request::List), Err(Error::Invalid)));
    for mutant in [
        r.replace(":2,", ":0,"),
        r.replace("/grant", "relative"),
        r.replace(":9,", ":0,"),
        r.replace(":2,", ":18446744073709551616,"),
        format!("{r}x"),
        r[..r.len() - 1].into(),
    ] {
        assert!(matches!(read(&mutant, op), Err(Error::Invalid)));
    }
}
