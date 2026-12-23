use super::*;

#[test]
fn release_selection_respects_channels_and_ignores_drafts() {
    let data = br#"[
        {"tag_name":"v2.0.0","draft":true,"prerelease":false},
        {"tag_name":"v0.1.0-pre.10","draft":false,"prerelease":true},
        {"tag_name":"v0.1.0-pre.2","draft":false,"prerelease":true},
        {"tag_name":"v0.0.9","draft":false,"prerelease":false},
        {"tag_name":"nightly","draft":false,"prerelease":false}
    ]"#;
    let pre = Version::parse("0.1.0-pre.1").unwrap();
    assert!(matches!(latest(data, &pre), Check::Available(v) if v.to_string()=="0.1.0-pre.10"));
    assert!(matches!(
        latest(data, &Version::new(0, 0, 9)),
        Check::Current
    ));
    assert!(matches!(
        latest(
            br#"[{"tag_name":"v0.1.0","draft":false,"prerelease":false}]"#,
            &pre
        ),
        Check::Available(_)
    ));
    assert!(matches!(latest(b"[]", &pre), Check::Empty));
    assert!(matches!(latest(b"not JSON", &pre), Check::Failed));
}
