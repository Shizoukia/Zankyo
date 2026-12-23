use super::*;
use crate::{
    Channel,
    config::{load, save},
};
#[cfg(not(target_os = "linux"))]
use cpal::{DeviceDescriptionBuilder, DeviceDirection};

#[test]
fn existing_native_driver_keeps_its_own_routes() {
    let mut cfg = Config::default();
    cfg.cables.insert(Cable::A, Channel::Microphone);
    let mut state = Status::default();
    state.channels.0.insert(
        Channel::Microphone,
        Pair {
            playback: "native".into(),
            recording: "native-in".into(),
        },
    );
    state.cables.0.insert(
        Cable::A,
        Pair {
            playback: "other".into(),
            recording: "other-in".into(),
        },
    );
    state.bind_cables(&cfg);
    assert!(state.native_devices());
    assert_eq!(state.channels.send(Channel::Microphone), Some("native"));
}

#[cfg(not(target_os = "linux"))]
#[test]
fn renamed_devices_stay_paired_and_unrelated_devices_are_ignored() {
    let mut state = Status::default();
    let desc = |name: &str, driver: &str, direction| {
        DeviceDescriptionBuilder::new(name)
            .driver(driver)
            .direction(direction)
            .build()
    };
    assert!(!state.cables.observe(
        "speaker",
        &desc("CABLE Input", "Realtek", DeviceDirection::Output)
    ));
    assert!(!state.cables.observe(
        "other",
        &desc("Music", "VB-Audio VoiceMeeter VAIO", DeviceDirection::Input)
    ));
    for (cable, driver) in [
        (Cable::Standard, "VB-Audio Virtual Cable"),
        (Cable::HiFi, "VB-Audio Hi-Fi Cable"),
        (Cable::A, "VB-Audio Cable A"),
        (Cable::B, "VB-Audio Cable B"),
        (Cable::C, "VB-Audio Cable C"),
        (Cable::D, "VB-Audio Cable D"),
    ] {
        let out = format!("{driver}-out");
        let input = format!("{driver}-in");
        assert!(state.cables.observe(
            &out,
            &desc("Zankyo - Music", driver, DeviceDirection::Output)
        ));
        assert!(!state.cables.ready(cable));
        assert!(state.cables.observe(
            &input,
            &desc(&format!("音乐 ({driver})"), "", DeviceDirection::Input)
        ));
        assert!(state.cables.ready(cable));
        assert!(state.cables.feeds_back(&out, &input));
    }
    assert_eq!(state.cables.0.len(), 6);
    state.cables.observe(
        "surround",
        &desc(
            "CABLE In 16ch",
            "VB-Audio Virtual Cable",
            DeviceDirection::Output,
        ),
    );
    assert_ne!(state.cables.0[&Cable::Standard].playback, "surround");
}

#[test]
fn bindings_survive_reload_and_follow_custom_device_lifetime() {
    let mut cfg = Config::default();
    let track = cfg.add_track();
    cfg.system_tracks.insert(track, Channel::Custom01);
    cfg.cables.insert(Cable::C, Channel::Custom01);
    cfg.cables.insert(Cable::D, Channel::Stream);
    cfg.scenes.insert("live".into(), cfg.scene());
    cfg.remove_track(track);
    assert!(!cfg.cables.contains_key(&Cable::C));
    assert_eq!(cfg.cables[&Cable::D], Channel::Stream);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixer.json");
    save(&path, &cfg).unwrap();
    let mut saved = load(&path).unwrap();
    saved.apply(saved.scenes["live"].clone());
    assert_eq!(saved.cables[&Cable::C], Channel::Custom01);
    saved.cables.insert(Cable::A, Channel::Stream);
    save(&path, &saved).unwrap();
    assert!(load(&path).is_err());
}

#[test]
fn rename_checks_both_directions_and_rolls_back_if_recording_fails() {
    use std::cell::RefCell;
    let pair = Pair {
        playback: "play".into(),
        recording: "rec".into(),
    };
    let names = RefCell::new(["CABLE Input".to_string(), "CABLE Output".to_string()]);
    let read = |id: &str, input: bool| {
        assert_eq!(input, id == "rec");
        Ok(names.borrow()[input as usize].clone())
    };
    let write = |id: &str, name: &str| {
        names.borrow_mut()[(id == "rec") as usize] = name.into();
        Ok(())
    };
    for bad in ["   ", "test\nname", "CABLE In 16ch", &"🎧".repeat(33)] {
        assert!(rename_pair(&pair, bad, read, write).is_err());
    }
    let name = "Zankyo - 音乐";
    assert!(
        rename_pair(&pair, name, read, |id, label| {
            if id == "rec" {
                return Err("denied".into());
            }
            write(id, label)
        })
        .is_err()
    );
    assert_eq!(*names.borrow(), ["CABLE Input", "CABLE Output"]);
    assert!(rename_pair(&pair, name, read, |_, _| Ok(())).is_err());
    rename_pair(&pair, name, read, write).unwrap();
    assert_eq!(*names.borrow(), [name, name]);
}

#[test]
fn system_names_follow_the_endpoint_not_the_channel_assignment() {
    let mut state = Status::default();
    let mut cfg = Config::default();
    let pair = Pair {
        playback: "p".into(),
        recording: "r".into(),
    };
    state.cables.0.insert(Cable::Standard, pair);
    state.cable_names.insert("p".into(), "My player".into());
    state.cable_names.insert("r".into(), "My voice".into());
    cfg.cables.insert(Cable::Standard, Channel::Media);
    state.bind_cables(&cfg);
    assert_eq!(state.channel_label(&cfg, Channel::Media), "My player");
    state.channels.0.clear();
    cfg.cables.insert(Cable::Standard, Channel::Microphone);
    state.bind_cables(&cfg);
    assert_eq!(state.send_label(Channel::Microphone), "My voice");
}
