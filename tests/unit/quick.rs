use super::*;

#[test]
fn shortcuts_are_distinct_and_clearable() {
    let mut c = Config::default();
    let key = Shortcut::command('1').shift();
    c.bind(0, key).unwrap();
    assert!(c.bind(1, key).is_err());
    assert!(c.bind(1, Shortcut::new('f')).is_err());
    assert!(c.bind(1, Shortcut::command('s').shift()).is_err());
    c.bind(0, Shortcut::new(Key::Backspace)).unwrap();
    assert!(c.shortcuts[0].is_empty());
    c.bind(1, key).unwrap();
}
