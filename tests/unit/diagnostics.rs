use super::*;

#[test]
fn journal_rotation_and_clear() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let engine = Journal {
        dir: dir.into(),
        role: "engine",
    };
    let ui = Journal {
        dir: dir.into(),
        role: "ui",
    };
    let path = dir.join("audio.log");
    File::create(&path).unwrap().set_len(MAX_SIZE - 10).unwrap();
    engine
        .append(
            &Record::builder()
                .level(Level::Error)
                .target("zankyo::audio")
                .args(format_args!("无法打开设备"))
                .build(),
        )
        .unwrap();
    ui.append(
        &Record::builder()
            .level(Level::Info)
            .args(format_args!("重试"))
            .build(),
    )
    .unwrap();
    let rows = recent(dir).unwrap();
    assert!(dir.join("audio.1.log").exists());
    assert!(rows[0].contains("ui:") && rows[0].ends_with("重试"));
    assert!(rows[1].contains("ERROR engine:") && rows[1].ends_with("无法打开设备"));
    clear(dir).unwrap();
    assert!(recent(dir).unwrap().is_empty());
}
