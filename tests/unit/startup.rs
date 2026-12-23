use super::*;

#[test]
fn old_config_and_tray_skip_guide() {
    let mut data = serde_json::to_value(Config::default()).unwrap();
    data.as_object_mut().unwrap().remove("setup_done");
    let cfg: Config = serde_json::from_value(data).unwrap();
    assert!(!Startup::new(&cfg, true).visible());
    let mut disabled = cfg.clone();
    disabled.animate_start = false;
    assert!(!Startup::new(&disabled, false).visible());
    assert!(Startup::new(&cfg, false).visible());
}
#[test]
fn only_real_signal_passes_probe() {
    for (sample, expected) in [
        (Ok(0.), Check::Silent),
        (Ok(0.02), Check::Signal),
        (Err(Check::Failed), Check::Failed),
    ] {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut p = Probe {
            status: Check::Waiting,
            receiver: Some(rx),
            peak: 0.,
        };
        tx.send(sample).unwrap();
        drop(tx);
        p.update();
        assert!(p.receiver.is_none() && p.status == expected);
    }
}
