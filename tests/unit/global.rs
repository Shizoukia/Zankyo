use super::*;
use crate::channels::Pair;
use std::cell::RefCell;

thread_local! {
    static DEFAULT: RefCell<String> = RefCell::new("headphones".into());
}

fn read() -> Option<String> {
    Some(DEFAULT.with_borrow(Clone::clone))
}

fn set(id: &str) -> Result<(), String> {
    DEFAULT.with_borrow_mut(|current| *current = id.into());
    Ok(())
}

fn devices() -> Status {
    let mut state = Status {
        outputs: vec![
            ("headphones".into(), "USB".into()),
            ("speakers".into(), "Built-in".into()),
        ],
        default_device: read().unwrap(),
        ..Status::default()
    };
    state.channels.0.insert(
        Channel::Global,
        Pair {
            playback: "global".into(),
            recording: "bridge".into(),
        },
    );
    state
}

#[test]
fn global_preserves_monitor_and_restores_on_stop() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("restore-output.json");
    let mut output = DefaultOutput::load(path.clone(), read, set).unwrap();
    output
        .sync(&devices(), |previous| assert_eq!(previous, "headphones"))
        .unwrap();
    assert_eq!(read().unwrap(), "global");
    let mut state = devices();
    output.resolve_monitor(&mut state);
    assert_eq!(state.default_device, "headphones");
    assert!(state.global_default);
    output.sync(&state, |_| panic!()).unwrap();
    assert!(path.exists());
    output.release().unwrap();
    assert_eq!(read().unwrap(), "headphones");
    assert!(!path.exists());
}

#[test]
fn manual_output_change_survives_refresh_and_exit() {
    let dir = tempfile::tempdir().unwrap();
    let mut output = DefaultOutput::load(dir.path().join("output"), read, set).unwrap();
    output.sync(&devices(), |_| {}).unwrap();
    set("speakers").unwrap();
    for _ in 0..2 {
        output.sync(&devices(), |_| panic!()).unwrap();
    }
    drop(output);
    assert_eq!(read().unwrap(), "speakers");
}

#[test]
fn restore_after_interrupted_session() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("output");
    save(
        &path,
        &SavedOutput {
            previous: "headphones".into(),
            global: "global".into(),
        },
    )
    .unwrap();
    set("global").unwrap();
    let output = DefaultOutput::load(path.clone(), read, set).unwrap();
    let mut state = devices();
    output.resolve_monitor(&mut state);
    assert_eq!(state.default_device, "headphones");
    drop(output);
    assert_eq!(read().unwrap(), "headphones");
    assert!(!path.exists());
}

#[test]
fn missing_bridge_and_denied_switch_leave_audio_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("output");
    let mut output = DefaultOutput::load(path.clone(), read, |_| Err("denied".into())).unwrap();
    let mut state = devices();
    state
        .channels
        .0
        .get_mut(&Channel::Global)
        .unwrap()
        .recording
        .clear();
    output.sync(&state, |_| panic!()).unwrap();
    assert!(output.sync(&devices(), |_| {}).is_err());
    assert_eq!(read().unwrap(), "headphones");
    assert!(!path.exists());
}
