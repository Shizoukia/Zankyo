use super::*;

#[test]
fn groups_move_and_mix_independently() {
    let mut c = Config::default();
    c.balances[0].balance = 30;
    c.balances.push(Balance {
        pair: [3, 4],
        balance: -100,
    });
    assert_eq!(dsp::balance(&c, 4), 0.);
    assert!((dsp::balance(&c, 1) - 35. / 65.).abs() < 0.001);
    assert_eq!(dsp::balance(&c, 2), 1.);
    assert_eq!(layout(&c.order, &c.balances, 0).len(), 1);
    c.move_card(2, 1);
    let g = layout(&c.order, &c.balances, 0);
    assert!(g[0][0].reverse);
    assert_eq!((g[0][0].start, g[0][0].end), (1, 3));
    let n = c.add_track();
    c.balances.push(Balance {
        pair: [n, 1],
        balance: 20,
    });
    assert_eq!(layout(&c.order, &c.balances, 1).len(), 1);
    c.remove_track(n);
    assert_eq!(c.balances.len(), 2);
    c.balances.clear();
    assert_eq!(dsp::balance(&c, 4), 1.);
}
#[test]
fn legacy_balance_in_settings_and_scenes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mixer.json");
    let mut c = Config::default();
    c.scenes.insert("old".into(), c.scene());
    let mut doc = serde_json::to_value(&c).unwrap();
    for path in ["", "/scenes/old"] {
        let item = doc.pointer_mut(path).unwrap();
        item.as_object_mut().unwrap().remove("balances");
        item["pair"] = serde_json::json!([2, 4]);
        item["balance"] = 28.into();
    }
    save(&file, &doc).unwrap();
    let mut cfg = load(&file).unwrap();
    assert_eq!(
        cfg.balances[0],
        Balance {
            pair: [2, 4],
            balance: 28
        }
    );
    let expected = cfg.balances.clone();
    cfg.apply(cfg.scenes["old"].clone());
    assert_eq!(cfg.balances, expected);
}
