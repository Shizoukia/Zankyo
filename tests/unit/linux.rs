use super::*;

#[test]
fn session_devices_follow_tracks_and_stream() {
    let mut cfg = Config::default();
    let standard = desired(&cfg);
    assert_eq!(standard.len(), 12);
    assert!(standard.contains_key("zankyo_global"));
    assert!(standard.contains_key("zankyo_microphone_in"));
    assert!(!standard.contains_key("zankyo_stream_in"));
    let track = cfg.add_track();
    assert_eq!(desired(&cfg), standard);
    cfg.custom[track - 6] = "音乐 🎵".into();
    cfg.system_tracks.insert(track, Channel::Custom01);
    cfg.stream.enabled = true;
    let names = desired(&cfg);
    assert_eq!(names.len(), 16);
    assert!(names["zankyo_custom01"].contains("Zankyo - 音乐 🎵"));
    assert!(names["zankyo_custom01_in"].contains("master=zankyo_custom01.monitor"));
    assert!(names["zankyo_stream_in"].contains("master=zankyo_stream.monitor"));
}

#[test]
fn cleanup_requires_owner_marker_and_namespaced_device() {
    let mut module = Module {
        index: 10,
        kind: SINK.into(),
        args: sink_args("zankyo_chat", "test"),
    };
    assert_eq!(module.owned(), Some("zankyo_chat"));
    module.args = "sink_name=zankyo_chat channels=2".into();
    assert!(module.owned().is_none());
    module.args = sink_args("unrelated", "speaker");
    assert!(module.owned().is_none());
}

#[test]
fn custom_labels_cannot_close_the_property_list() {
    let props = properties("a' \"b\\c\n\0");
    assert_eq!(props.matches('\'').count(), 2);
    assert_eq!(props.matches('"').count(), 2);
    assert!(!props.contains(['\n', '\0', '\\']));
}
