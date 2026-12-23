use super::*;

#[test]
fn plugin_chain_roundtrip() {
    let file = tempfile::tempdir().unwrap();
    let path = file.path().join("mixer.json");
    let mut cfg = Config {
        fallback_silent: true,
        ..Default::default()
    };
    cfg.chains[5].push(Effect {
        kind: FX.len(),
        plugin: Some("Gain.vst3".into()),
        enabled: true,
        amount: 65,
    });
    cfg.scenes.insert("voice".into(), cfg.scene());
    save(&path, &cfg).unwrap();
    let mut result = load(&path).unwrap();
    assert!(result.fallback_silent);
    result.apply(result.scenes["voice"].clone());
    assert!(result.chains[5] == cfg.chains[5]);
}
#[test]
fn remember_vst_file_and_folder() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Effect.vst3");
    fs::File::create(&file).unwrap();
    let path = dir.path().join("mixer.json");
    let cfg = Config {
        vst_sources: BTreeSet::from([dir.path().into(), file.clone()]),
        ..Config::default()
    };
    save(&path, &cfg).unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(
        scan(&loaded.vst_sources)
            .iter()
            .filter(|p| *p == &file)
            .count(),
        1
    );
}
