use super::*;
use Adjustment::*;
use Control::*;

#[test]
fn gains_are_independent_and_keep_mutes() {
    let mut cfg = Config::default();
    cfg.outputs[0].level[0] = 2;
    MonitorGain(Down).apply(&mut cfg);
    StreamGain(Down).apply(&mut cfg);
    MicGain(Mute).apply(&mut cfg);
    MicGain(Down).apply(&mut cfg);
    assert_eq!(cfg.outputs[0].level[0], 0);
    assert_eq!(cfg.stream.level[0], 95);
    assert!(!cfg.stream.enabled);
    assert_eq!(cfg.mic.level, 95);
    assert!(cfg.mic.muted);
    MonitorGain(Up).apply(&mut cfg);
    assert_eq!(cfg.outputs[0].level[0], 5);
    StreamGain(Mute).apply(&mut cfg);
    MicGain(Reset).apply(&mut cfg);
    MicGain(Up).apply(&mut cfg);
    assert!(cfg.stream.mute[0] && cfg.mic.muted && !cfg.outputs[0].mute[0]);
    assert_eq!(cfg.mic.level, 100);
    assert_eq!(cfg.outputs[1].level[0], 100);
}

#[test]
fn controls_persist_without_ui_frames_and_rollback_on_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut mixer = test_mixer(dir.path().join("mixer.json"));
    mixer.cfg.mic.muted = true;
    for action in [Engine, Stream, MuteMics, VirtualMic, MonitorGain(Down)] {
        mixer.tray_change(|cfg| action.apply(cfg));
        assert!(mixer.error.is_empty());
        assert!(load(&mixer.path).unwrap() == mixer.cfg);
    }
    let cfg = &mixer.cfg;
    assert!(cfg.running && cfg.stream.enabled && cfg.mute_all_mics);
    assert!(!cfg.virtual_bus.enabled);
    assert_eq!(cfg.outputs[0].level[0], 95);
    mixer.tray_change(|cfg| MuteMics.apply(cfg));
    assert!(mixer.cfg.mic.muted && !mixer.cfg.mute_all_mics);
    mixer.path = dir.path().join("missing/mixer.json");
    mixer.tray_change(|cfg| Engine.apply(cfg));
    assert!(!mixer.error.is_empty());
    assert!(mixer.cfg.running);
    mixer.stop_for_exit();
    assert!(!mixer.cfg.running);
}

#[test]
fn menu_reflects_language_and_live_audio_state() {
    let mut cfg = Config::default();
    cfg.stream.level[0] = 37;
    cfg.stream.mute[0] = true;
    lang::select("en");
    let entries = menu(&cfg);
    assert!(
        entries
            .iter()
            .any(|e| matches!(e, Entry::Submenu(title, items)
        if title.contains("Stream volume") && title.contains("37%") && items.iter().any(|item|
        matches!(item, Entry::Item(_, Event::Audio(StreamGain(Mute)), Some(true))))))
    );
    for (code, about) in [
        ("zh", "关于"),
        ("zh-Hant", "關於"),
        ("ja", "Zankyo について"),
        ("ko", "정보"),
    ] {
        lang::select(code);
        assert!(
            menu(&cfg).iter().any(
                |e| matches!(e, Entry::Item(label, Event::Visit(7, 3), None) if label == about)
            )
        );
    }
}
