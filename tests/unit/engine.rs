use super::*;

#[test]
fn cable_endpoints_are_distinct_and_optional() {
    use crate::{cable::Cable, channels::Pair};
    let mut cfg = Config {
        running: true,
        ..Default::default()
    };
    cfg.apps.insert("player".into(), 3);
    let apps = [Source {
        pid: 42,
        name: "Player".into(),
        id: "player".into(),
        channels: BTreeSet::new(),
    }];
    let mut state = Status {
        default_device: "speakers".into(),
        ..Default::default()
    };
    state.bind_cables(&cfg);
    let plan = routes(&cfg, &mut state, &apps);
    assert!(state.errors.is_empty());
    assert_eq!(plan["a:42:player"], Route::App(42, 3));
    assert_eq!(plan["0"], Route::Output("speakers".into()));
    assert!(!plan.contains_key("channel:0"));
    assert!(!plan.contains_key("virtual"));
    cfg.stream.enabled = true;
    cfg.mic.devices.insert("mic-rec".into());
    for (line, ch, label) in [
        (Cable::A, Channel::Microphone, "mic"),
        (Cable::B, Channel::Stream, "obs"),
        (Cable::Standard, Channel::Global, "global"),
    ] {
        let pair = Pair {
            playback: format!("{label}-play"),
            recording: format!("{label}-rec"),
        };
        state.outputs.push((pair.playback.clone(), label.into()));
        state.inputs.push((pair.recording.clone(), label.into()));
        state.cables.0.insert(line, pair);
        cfg.cables.insert(line, ch);
    }
    state.bind_cables(&cfg);
    assert!(state.outputs.is_empty() && state.inputs.is_empty());
    assert_eq!(state.send_label(Channel::Microphone), "CABLE-A");
    assert_eq!(state.channel_label(&cfg, Channel::Global), "CABLE Input");
    let plan = routes(&cfg, &mut state, &[]);
    assert_eq!(plan["virtual"], Route::Output("mic-play".into()));
    assert_eq!(plan["stream"], Route::Output("obs-play".into()));
    assert!(plan.contains_key("channel:0"));
    assert!(!plan.contains_key("mic:mic-rec"));
    state.channels.0.clear();
    state.cables.0.get_mut(&Cable::B).unwrap().recording.clear();
    state.bind_cables(&cfg);
    let plan = routes(&cfg, &mut state, &[]);
    assert!(!plan.contains_key("stream"));
    assert_eq!(plan["virtual"], Route::Output("mic-play".into()));
    cfg.cables.remove(&Cable::A);
    state.channels.0.clear();
    state.bind_cables(&cfg);
    cfg.virtual_bus.device = "mic-play".into();
    assert!(!routes(&cfg, &mut state, &[]).contains_key("mic:mic-rec"));
}

#[test]
fn device_routing_overrides_process_capture_and_guards_returns() {
    let mut cfg = Config {
        running: true,
        fallback_silent: true,
        ..Config::default()
    };
    let mut state = Status {
        default_device: "headphones".into(),
        #[cfg(target_os = "macos")]
        mic_authorized: true,
        ..Status::default()
    };
    for ch in Channel::PLAYBACK.into_iter().chain(Channel::SENDS) {
        state.channels.0.insert(
            ch,
            crate::channels::Pair {
                playback: format!("{ch:?}-out"),
                recording: format!("{ch:?}-in"),
            },
        );
    }
    let mut app = Source {
        id: "player".into(),
        name: "Music".into(),
        pid: 17,
        channels: BTreeSet::from([Channel::Media]),
    };
    cfg.apps.insert(app.id.clone(), 1);
    cfg.mic.devices.insert("Media-in".into());
    cfg.mic.devices.insert("Microphone-in".into());
    cfg.mic.devices.insert("physical".into());
    let list = std::slice::from_ref(&app);
    assert!(quiet_targets(&cfg, list).is_empty());
    let plan = routes(&cfg, &mut state, list);
    assert_eq!(plan["0"], Route::Output("headphones".into()));
    assert_eq!(plan["channel:0"], Route::Input("Global-in".into(), 0));
    assert_eq!(plan["virtual"], Route::Output("Microphone-out".into()));
    assert_eq!(plan["mic:physical"], Route::Input("physical".into(), 5));
    assert!(!plan.contains_key("mic:Media-in"));
    assert!(!plan.contains_key("mic:Microphone-in"));
    assert!(!plan.contains_key("stream"));
    assert!(!plan.contains_key("a:17:player"));
    for (i, ch) in Channel::PLAYBACK.iter().enumerate() {
        assert_eq!(
            plan[&format!("channel:{i}")],
            Route::Input(format!("{ch:?}-in"), i)
        );
    }
    app.channels.clear();
    cfg.stream.enabled = true;
    let plan = routes(&cfg, &mut state, &[app]);
    assert!(plan.contains_key("a:17:player"));
    assert_eq!(plan["stream"], Route::Output("Stream-out".into()));
    state.default_device = "Global-out".into();
    assert!(!routes(&cfg, &mut state, &[]).contains_key("0"));
    cfg.outputs[0].device = "headphones".into();
    let plan = routes(&cfg, &mut state, &[]);
    assert_eq!(plan["0"], Route::Output("headphones".into()));
    assert!(
        !plan
            .values()
            .any(|r| matches!(r, Route::Output(id) if id == "Global-out"))
    );
    cfg.running = false;
    assert!(routes(&cfg, &mut state, &[]).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn playback_without_microphone_uses_only_output_taps() {
    let mut cfg = Config {
        running: true,
        ..Config::default()
    };
    cfg.mic.devices.insert("physical".into());
    cfg.apps.insert("music".into(), 3);
    let apps = [Source {
        id: "music".into(),
        name: "Music".into(),
        pid: 17,
        channels: BTreeSet::new(),
    }];
    let mut state = Status {
        default_device: "headphones".into(),
        mic_authorized: true,
        ..Status::default()
    };
    for ch in Channel::PLAYBACK.into_iter().chain(Channel::SENDS) {
        state.channels.0.insert(
            ch,
            crate::channels::Pair {
                playback: format!("{ch:?}-out"),
                recording: format!("{ch:?}-in"),
            },
        );
    }
    cfg.mic.muted = true;
    let plan = routes(&cfg, &mut state, &apps);
    assert!(!plan.values().any(|route| matches!(route, Route::Input(..))));
    assert_eq!(
        plan["channel:0"],
        Route::Playback(Channel::Global, 0, vec![17])
    );
    assert_eq!(
        plan["channel:3"],
        Route::Playback(Channel::Media, 3, vec![])
    );
    assert_eq!(plan["a:17:music"], Route::App(17, 3));
    cfg.mic.muted = false;
    state.mic_authorized = false;
    assert!(matches!(
        routes(&cfg, &mut state, &apps)["channel:0"],
        Route::Playback(..)
    ));
    state.mic_authorized = true;
    assert!(matches!(
        routes(&cfg, &mut state, &apps)["channel:0"],
        Route::Input(..)
    ));
    cfg.virtual_bus.enabled = false;
    assert!(matches!(
        routes(&cfg, &mut state, &apps)["channel:0"],
        Route::Playback(..)
    ));
}

#[cfg(target_os = "macos")]
#[test]
fn stream_can_start_before_its_public_recording_device_exists() {
    let mut cfg = Config {
        running: true,
        ..Config::default()
    };
    cfg.stream.enabled = true;
    let mut state = Status {
        default_device: "headphones".into(),
        ..Status::default()
    };
    state
        .channels
        .0
        .entry(Channel::Stream)
        .or_default()
        .playback = "bridge".into();
    assert_eq!(
        routes(&cfg, &mut state, &[])["stream"],
        Route::Output("bridge".into())
    );
}
#[test]
fn mixer_keeps_voice_out_of_monitor_and_chat_out_of_mic() {
    let mut cfg = Config::default();
    cfg.stream.enabled = true;
    let (tx, rx) = mpsc::channel();
    let (mut chat, c) = audio::pipe();
    let (mut mic, m) = audio::pipe();
    let (monitor, mut speaker) = rtrb::RingBuffer::new(N * 4);
    let (stream, mut obs) = rtrb::RingBuffer::new(N * 4);
    let (send, mut call) = rtrb::RingBuffer::new(N * 4);
    chat.push(&[0.25; N * 2], 48000);
    mic.push(&[0.45; N * 2], 48000);
    tx.send(Command::Config(Box::new(cfg))).unwrap();
    tx.send(Command::Listen("a:12:client".into(), 2, c))
        .unwrap();
    tx.send(Command::Listen("mic:device".into(), 5, m)).unwrap();
    tx.send(Command::Play("0".into(), monitor)).unwrap();
    #[cfg(target_os = "macos")]
    tx.send(Command::SystemGain(0.5)).unwrap();
    tx.send(Command::Play("stream".into(), stream)).unwrap();
    tx.send(Command::Play("virtual".into(), send)).unwrap();
    let meter = tempfile::tempfile().unwrap();
    let thread = thread::spawn(move || render(rx, meter));
    let deadline = Instant::now() + Duration::from_secs(2);
    while call.slots() < N && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(tx);
    thread.join().unwrap();
    let monitor = (0..N).map(|_| speaker.pop().unwrap()).last().unwrap();
    let virtual_mic = (0..N).map(|_| call.pop().unwrap()).last().unwrap();
    let streamed = (0..N).map(|_| obs.pop().unwrap()).last().unwrap();
    let expected = if cfg!(target_os = "macos") {
        0.125
    } else {
        0.25
    };
    assert!((monitor[0] - expected).abs() < 0.0001);
    assert!((streamed[0] - 0.25).abs() < 0.0001);
    assert!((virtual_mic[1] - 0.45).abs() < 0.0001);
}
#[test]
fn global_mic_mute_survives_scene_changes_and_preserves_capture_choices() {
    let mut cfg = Config {
        running: true,
        ..Default::default()
    };
    cfg.mic.muted = true;
    cfg.mic.devices.insert("primary".into());
    let second = cfg.add_microphone();
    cfg.microphone_mut(second).devices.insert("second".into());
    let scene = cfg.scene();
    cfg.mute_all_mics = true;
    cfg.remove_track(second);
    cfg.apply(scene);
    let mut status = Status {
        default_device: "speakers".into(),
        ..Default::default()
    };
    let active = BTreeSet::from(["virtual".into()]);
    assert!(!cfg.voice_destination(second, &active));
    assert!(!routes(&cfg, &mut status, &[]).contains_key(&mic_key(second, "second")));
    let tracks = [[[0.25; 2]; N]; 7];
    assert_eq!(
        dsp::mix(Destination::Microphone, &cfg, &tracks, &mut [0.; 7]),
        SILENT
    );
    cfg.mute_all_mics = false;
    assert!(!cfg.voice_destination(5, &active));
    assert!(cfg.voice_destination(second, &active));
    assert!(routes(&cfg, &mut status, &[]).contains_key(&mic_key(second, "second")));
}
#[test]
fn voice_requires_an_open_audible_destination() {
    let mut cfg = Config::default();
    let mut active = BTreeSet::from(["0".to_owned()]);
    assert!(!cfg.voice_destination(5, &active));
    cfg.outputs[0].mute[5] = false;
    assert!(cfg.voice_destination(5, &active));
    cfg.outputs[0].mute[0] = true;
    assert!(!cfg.voice_destination(5, &active));
    cfg.stream.enabled = true;
    cfg.stream.device = "cable".into();
    cfg.stream.mute[5] = false;
    assert!(!cfg.voice_destination(5, &active));
    active.insert("stream".into());
    assert!(cfg.voice_destination(5, &active));
    cfg.stream.enabled = false;
    assert!(!cfg.voice_destination(5, &active));
    cfg.virtual_bus.enabled = true;
    cfg.virtual_bus.device = "virtual".into();
    active.insert("virtual".into());
    assert!(cfg.voice_destination(5, &active));
    cfg.mic.muted = true;
    assert!(!cfg.voice_destination(5, &active));
    cfg.mic.muted = false;
    cfg.mic.level = 0;
    assert!(!cfg.voice_destination(5, &active));
}
#[test]
fn independent_monitor_and_stream() {
    let mut cfg = Config {
        running: true,
        ..Config::default()
    };
    cfg.outputs[0].device = "headphones".into();
    cfg.outputs[1].device = "extra".into();
    cfg.outputs[1].enabled = true;
    cfg.stream.enabled = true;
    cfg.stream.device = "stream-out".into();
    cfg.stream.mute[5] = false;
    cfg.stream.level[5] = 55;
    let mut state = Status::default();
    let routes = routes(&cfg, &mut state, &[]);
    assert!(matches!(routes.get("stream"),Some(Route::Output(id))if id=="stream-out"));
    let mut tracks = [SILENT; 6];
    tracks[5] = [[0.5; 2]; N];
    let before = dsp::mix(Destination::Stream, &cfg, &tracks, &mut [0.; 6]);
    assert!((before[N - 1][0] - 0.275).abs() < 0.00001);
    assert_eq!(
        dsp::mix(Destination::Monitor(0), &cfg, &tracks, &mut [0.; 6]),
        SILENT
    );
    cfg.outputs[0].mute[5] = false;
    cfg.outputs[0].level[5] = 25;
    assert_eq!(
        before,
        dsp::mix(Destination::Stream, &cfg, &tracks, &mut [0.; 6])
    );
    assert!(
        (dsp::mix(Destination::Monitor(0), &cfg, &tracks, &mut [0.; 6])[N - 1][0] - 0.125).abs()
            < 0.00001
    );
}
#[test]
fn silence_is_opt_in_and_scoped() {
    let mut cfg = Config {
        running: true,
        ..Config::default()
    };
    cfg.apps.insert("game".into(), 1);
    let apps = [
        Source {
            id: "game".into(),
            name: "game".into(),
            channels: BTreeSet::new(),
            pid: 33,
        },
        Source {
            id: "chat".into(),
            name: "chat".into(),
            channels: BTreeSet::new(),
            pid: 34,
        },
    ];
    assert!(quiet_targets(&cfg, &apps).is_empty());
    cfg.fallback_silent = true;
    assert_eq!(quiet_targets(&cfg, &apps), BTreeSet::from([33]));
    cfg.running = false;
    assert!(quiet_targets(&cfg, &apps).is_empty());
}
#[test]
fn idle_and_reassignment() {
    let mut cfg = Config::default();
    let apps = [Source {
        id: "id".into(),
        name: "Test".into(),
        channels: BTreeSet::new(),
        pid: 73,
    }];
    cfg.apps.insert("id".into(), 2);
    cfg.outputs[0].device = "test".into();
    let mut state = Status::default();
    assert!(routes(&cfg, &mut state, &apps).is_empty());
    cfg.running = true;
    assert!(routes(&cfg, &mut state, &apps).contains_key("a:73:id"));
    assert!(!routes(&cfg, &mut state, &[]).contains_key("a:73:id"));
    cfg.apps.clear();
    assert!(!routes(&cfg, &mut state, &apps).contains_key("a:73:id"));
}
