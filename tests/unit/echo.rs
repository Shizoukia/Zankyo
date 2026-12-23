use super::*;
use crate::dsp::SILENT;
use rtrb::RingBuffer;

#[test]
fn cancels_delayed_playback_and_preserves_near_end() {
    let mut echo = Canceller::default();
    let (mut render, reference) = RingBuffer::new(N * 2);
    let (mut capture, mut mic) = RingBuffer::new(N * 2);
    echo.microphone("builtin".into());
    assert!(!echo.filter("builtin", true, &mut mic, &mut SILENT.clone()));
    echo.speaker("0".into(), reference);
    assert!(!echo.filter("usb", true, &mut mic, &mut SILENT.clone()));
    assert!(!echo.filter("builtin", false, &mut mic, &mut SILENT.clone()));
    let mut history = [0f32; N * 3 + 51];
    let mut seed = 42u32;
    let mut energy = [0f64; 4];
    for block in 0..500 {
        for n in 0..N {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let sample = if block < 365 {
                (seed as i32) as f32 / i32::MAX as f32 * 0.24
            } else {
                0.
            };
            let pos = (block * N + n) % history.len();
            let leakage = std::mem::replace(&mut history[pos], sample) * 0.42;
            let near = if block >= 380 {
                ((block * N + n) as f32 * 0.061).sin() * 0.12
            } else {
                0.
            };
            render.push([sample; 2]).unwrap();
            capture.push([leakage + near; 2]).unwrap();
            if (270..360).contains(&block) {
                energy[0] += (leakage * leakage) as f64;
            }
            if block >= 410 {
                energy[2] += (near * near) as f64;
            }
        }
        let mut track = SILENT;
        echo.read_speaker();
        assert!(echo.filter("builtin", true, &mut mic, &mut track));
        let power = track.iter().map(|f| (f[0] * f[0]) as f64).sum::<f64>();
        if (270..360).contains(&block) {
            energy[1] += power;
        }
        if block >= 410 {
            energy[3] += power;
        }
    }
    assert!(energy[1] < 0.1 * energy[0]);
    assert!(energy[3] > 0.45 * energy[2]);
    echo.remove("0");
    assert!(!echo.filter("builtin", true, &mut mic, &mut SILENT.clone()));
}
