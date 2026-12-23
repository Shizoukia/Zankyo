use super::*;

#[test]
fn rate_conversion() {
    let (mut w, mut r) = pipe();
    w.write(&[0.5f32; 441], 44100, 1);
    assert!(r.slots().abs_diff(480) <= 1);
    r.pop().unwrap();
    assert_eq!(r.pop().unwrap(), [0.5; 2]);
}
