use sophia_application_client::{PATH, available};
use sophia_namespace_client::Discovery;

#[test]
fn only_an_available_application_v1_on_its_own_9p_path_matches() {
    assert_eq!(PATH, "roles/application");
    let matches = |row: &str| {
        let text = format!("sophia-namespace\t1\t1\t1\nendpoint\t{row}\n");
        available(&Discovery::parse(text.as_bytes()).unwrap())
    };
    let good = "roles/application\t9p2000.L\tapplication\t1\t2\t3\tavailable";
    assert!(matches(good));
    for (old, new) in [
        ("roles/application", "roles/shell"),
        ("9p2000.L", "x11"),
        ("\tapplication\t", "\tshell\t"),
        ("\t1\t", "\t2\t"),
        ("available", "waiting"),
        ("available", "recovering"),
    ] {
        let row = good.replace(old, new);
        assert!(!matches(&row), "{row}");
    }
}
