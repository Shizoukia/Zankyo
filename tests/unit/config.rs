use super::*;

#[test]
fn track_colors_follow_scenes_and_survive_deleting_a_neighbor() {
    let mut cfg = Config::default();
    let first = cfg.add_track();
    let second = cfg.add_microphone();
    cfg.track_colors.insert(0, 0x225566);
    cfg.track_colors.insert(first, 0x999900);
    cfg.track_colors.insert(second, 0x446688);
    cfg.scenes.insert("colors".into(), cfg.scene());
    cfg.remove_track(first);
    assert_eq!(cfg.track_colors[&first], 0x446688);
    assert!(!cfg.track_colors.contains_key(&second));
    cfg.apply(cfg.scenes["colors"].clone());
    assert_eq!(cfg.track_colors[&second], 0x446688);
    assert_eq!(cfg.track_colors[&first], 0x999900);
    assert_eq!(cfg.track_colors[&0], 0x225566);
}

#[test]
fn master_stays_first() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("mixer.json");
    let c = Config {
        order: vec![3, 5, 0, 1, 4, 2],
        ..Config::default()
    };
    save(&p, &c).unwrap();
    let mut loaded = load(&p).unwrap();
    loaded.move_card(0, 4);
    loaded.move_card(2, 0);
    assert_eq!(loaded.order, [0, 3, 5, 1, 4, 2]);
}
#[test]
fn theme_follows_system() {
    let mut cfg = Config::default();
    let (light, dark) = cfg.themes();
    let mut ctx = cpui::Context::new(light);
    ctx.set_themes(light, dark);
    ctx.set_appearance(cfg.appearance());
    ctx.set_system_dark(true);
    assert!(ctx.theme().is_dark());
    ctx.set_system_dark(false);
    assert!(!ctx.theme().is_dark());
    cfg.mode = 1;
    ctx.set_appearance(cfg.appearance());
    ctx.set_system_dark(true);
    assert!(!ctx.theme().is_dark());
    cfg.mode = 2;
    ctx.set_appearance(cfg.appearance());
    ctx.set_system_dark(false);
    assert!(ctx.theme().is_dark());
}
#[test]
fn custom_devices_and_microphones_survive_track_deletion() {
    let mut c = Config::default();
    let software = c.add_track();
    let mic = c.add_microphone();
    c.microphone_mut(mic).devices.insert("usb".into());
    let device = c.add_track();
    c.system_tracks.insert(device, c.free_channel().unwrap());
    assert!(c.add(true));
    for b in c.outputs.iter().chain([&c.stream, &c.virtual_bus]) {
        assert!(b.level.iter().all(|&v| v == 100));
    }
    assert!(c.outputs.iter().all(|b| b.mute[mic]));
    assert!(c.stream.mute[mic]);
    assert!(!c.virtual_bus.mute[mic]);
    c.remove_track(software);
    c.remove_track(5);
    assert!(c.microphone(5).is_some());
    assert!(c.microphone(mic - 1).unwrap().devices.contains("usb"));
    assert_eq!(c.channel(device - 1), Some(Channel::Custom01));
    assert_eq!(c.free_channel(), Some(Channel::Custom02));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mixer.json");
    c.scenes.insert("a".into(), c.scene());
    save(&file, &c).unwrap();
    let mut saved = load(&file).unwrap();
    assert!(c == saved);
    saved.remove_track(mic - 1);
    assert_eq!(saved.mic_tracks().count(), 1);
    saved.apply(c.scenes["a"].clone());
    assert!(saved.scene() == c.scene());
}

#[test]
fn custom_tracks_roundtrip() {
    let mut c = Config::default();
    let first = c.add_track();
    let second = c.add_track();
    c.apps.insert("player".into(), second);
    c.chains[second] = preset(2);
    c.outputs[0].level[second] = 42;
    c.balances[0].pair = [1, second];
    c.move_card(second, 1);
    let snapshot = c.scene();
    c.remove_track(first);
    assert_eq!(c.apps["player"], first);
    assert_eq!(c.balances[0].pair, [1, first]);
    assert_eq!(c.outputs[0].level[first], 42);
    assert!(c.chains[first] == preset(2));
    assert_eq!(c.order[0], 0);
    c.apply(snapshot);
    assert_eq!(c.apps["player"], second);
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("mixer.json");
    save(&p, &c).unwrap();
    let loaded = load(&p).unwrap();
    assert_eq!(loaded.chains.len(), 8);
    assert_eq!(loaded.stream.level.len(), 8);
}
#[test]
fn restores_legacy_output_switches_in_scenes() {
    let mut c = Config::default();
    c.virtual_bus.device.clear();
    c.stream.device = "cable".into();
    c.outputs[1].device = "speakers".into();
    c.scenes.insert("live".into(), c.scene());
    let mut doc = serde_json::to_value(c).unwrap();
    for path in ["", "/scenes/live"] {
        let mix = doc.pointer_mut(path).unwrap();
        mix["live"] = (!path.is_empty()).into();
        for bus in ["/stream", "/virtual_bus", "/outputs/0", "/outputs/1"] {
            mix.pointer_mut(bus)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove("enabled");
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mixer.json");
    save(&file, &doc).unwrap();
    let cfg = load(&file).unwrap();
    assert!(!cfg.stream.connected());
    assert_eq!(cfg.stream.device, Channel::Stream.name());
    assert!(cfg.scenes["live"].stream.connected());
    assert!(cfg.outputs.iter().all(Bus::connected));
    assert!(!cfg.virtual_bus.enabled);
}
#[test]
fn config_roundtrip() {
    let mut c = Config::default();
    assert_eq!(c.outputs.len(), 2);
    assert!(!c.stream.enabled);
    assert!(!c.add(false));
    assert!(c.add(true));
    assert_eq!(c.outputs.len(), 3);
    c.chains[5] = preset(1);
    c.chains[5].reverse();
    c.move_card(1, 3);
    assert_eq!(c.order, [0, 2, 3, 1, 4, 5]);
    assert_eq!(c.balances[0].pair, [1, 2]);
    c.collapsed = true;
    assert!(serde_json::from_slice::<Config>(&serde_json::to_vec(&c).unwrap()).unwrap() == c);
}
