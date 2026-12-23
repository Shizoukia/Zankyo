use super::*;

#[test]
fn independent_balance() {
    let mut c = Config {
        balances: vec![crate::balance::Balance {
            pair: [3, 4],
            balance: 100,
        }],
        ..Config::default()
    };
    assert_eq!(balance(&c, 3), 0.);
    assert_eq!(balance(&c, 1), 1.);
    let mut tracks = [SILENT; 6];
    tracks[3] = [[0.5; 2]; N];
    let mut g = [0.; 6];
    assert_eq!(mix(Destination::Monitor(0), &c, &tracks, &mut g), SILENT);
    assert!(mix(Destination::Stream, &c, &tracks, &mut g)[479][0] > 0.3);
    c.balances[0].balance = 30;
    let l = balance(&c, 3);
    let r = balance(&c, 4);
    assert!((r / (l + r) - 0.65).abs() < 0.001);
    c.balances[0].balance = 0;
    assert_eq!(balance(&c, 3), 1.);
}
#[test]
fn mic_gain_applies_to_all_sends() {
    let mut c = Config {
        mic: crate::config::Microphone {
            level: 50,
            ..Default::default()
        },
        ..Config::default()
    };
    let mut tracks = [SILENT; 6];
    tracks[5] = [[0.8; 2]; N];
    c.stream.mute[5] = false;
    c.outputs[0].mute[5] = false;
    for (dest, expected) in [
        (Destination::Stream, 0.4),
        (Destination::Microphone, 0.4),
        (Destination::Monitor(0), 0.4),
    ] {
        let mut gains = [0.; 6];
        let out = mix(dest, &c, &tracks, &mut gains);
        assert!((out[N - 1][0] - expected).abs() < 0.0001);
    }
}
#[test]
fn mute_overrides_stream() {
    let mut c = Config {
        mic: crate::config::Microphone {
            muted: true,
            ..Default::default()
        },
        ..Config::default()
    };
    c.stream.mute[5] = false;
    let mut tracks = [SILENT; 6];
    tracks[5] = [[1.; 2]; N];
    assert_eq!(mix(Destination::Stream, &c, &tracks, &mut [1.; 6]), SILENT);
}
#[test]
fn direct_master_and_optional_music_send() {
    let mut c = Config::default();
    let mut tracks = [SILENT; 6];
    tracks[0] = [[0.5; 2]; N];
    tracks[2] = [[0.1; 2]; N];
    tracks[3] = [[0.25; 2]; N];
    tracks[5] = [[0.2; 2]; N];
    c.virtual_bus.mute[2] = false;
    let last = |dest, cfg: &Config| mix(dest, cfg, &tracks, &mut [0.; 6])[N - 1][0];
    assert!((last(Destination::Monitor(0), &c) - 0.85).abs() < 1e-5);
    assert!((last(Destination::Microphone, &c) - 0.2).abs() < 1e-5);
    c.virtual_bus.mute[3] = false;
    c.virtual_bus.level[3] = 20;
    c.outputs[0].mute[0] = true;
    assert_eq!(last(Destination::Monitor(0), &c), 0.);
    assert!((last(Destination::Stream, &c) - 0.85).abs() < 1e-5);
    assert!((last(Destination::Microphone, &c) - 0.25).abs() < 1e-5);
}
#[test]
fn microphone_monitor_and_stream_are_independent() {
    let mut c = Config::default();
    let i = c.add_microphone();
    c.microphone_mut(i).level = 50;
    let mut tracks = [SILENT; 7];
    tracks[i] = [[0.8; 2]; N];
    let sample = |dest, cfg: &Config| mix(dest, cfg, &tracks, &mut [0.; 7])[N - 1][0];
    c.outputs[0].mute[i] = false;
    assert_eq!(sample(Destination::Monitor(0), &c), 0.4);
    assert_eq!(sample(Destination::Stream, &c), 0.);
    c.outputs[0].mute[i] = true;
    c.stream.mute[i] = false;
    assert_eq!(sample(Destination::Monitor(0), &c), 0.);
    assert_eq!(sample(Destination::Stream, &c), 0.4);
    c.microphone_mut(i).muted = true;
    assert_eq!(sample(Destination::Stream, &c), 0.);
}

#[test]
fn gate_suppresses_quiet_input_and_opens_for_voice() {
    let mut rack = Rack::default();
    let mut chain = vec![Effect {
        plugin: None,
        kind: 1,
        enabled: true,
        amount: 50,
    }];
    rack.prepare(&chain);
    let mut quiet = [[0.001; 2]; N];
    rack.run(&mut quiet, &chain);
    assert_eq!(quiet, SILENT);
    let mut voice = [[0.1; 2]; N];
    rack.run(&mut voice, &chain);
    assert!(voice[N - 1][0] > 0.099);
    chain[0].enabled = false;
    rack.prepare(&chain);
    let mut quiet = [[0.001; 2]; N];
    rack.run(&mut quiet, &chain);
    assert_eq!(quiet, [[0.001; 2]; N]);
}
#[test]
fn inference_and_limiter() {
    let mut rack = Rack::default();
    let chain = crate::preset(1);
    rack.prepare(&chain);
    for _ in 0..5 {
        let mut x = [[0.7; 2]; N];
        rack.run(&mut x, &chain);
        assert!(x.iter().flatten().all(|s| s.abs() <= 0.51));
    }
    rack.prepare(&vec![]);
    assert!(rack.0.is_empty());
}
