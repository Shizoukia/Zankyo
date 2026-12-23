use crate::dsp::Frame;
use dasp_sample::{FromSample, Sample};
#[cfg(not(target_os = "linux"))]
#[path = "audio/cpal.rs"]
mod backend;
#[cfg(target_os = "linux")]
pub use crate::platform::{Endpoint, default_output, input, output};
#[cfg(not(target_os = "linux"))]
pub use backend::*;
use rtrb::{Consumer, Producer, RingBuffer};
pub type Devices = Vec<(String, String)>;
struct Resampler {
    previous: Option<Frame>,
    phase: f64,
}
impl Resampler {
    fn feed(&mut self, next: Frame, step: f64, mut send: impl FnMut(Frame)) {
        let previous = self.previous.replace(next).unwrap_or(next);
        while self.phase < 1. {
            let pos = self.phase as f32;
            send(std::array::from_fn(|i| {
                previous[i] + (next[i] - previous[i]) * pos
            }));
            self.phase += step;
        }
        self.phase -= 1.;
    }
}
pub struct Writer {
    tx: Producer<Frame>,
    rate: Resampler,
}
pub fn pipe() -> (Writer, Consumer<Frame>) {
    let (tx, rx) = RingBuffer::new(4096);
    (
        Writer {
            tx,
            rate: Resampler {
                previous: None,
                phase: 0.,
            },
        },
        rx,
    )
}
impl Writer {
    pub fn push(&mut self, data: &[f32], rate: u32) {
        self.write(data, rate, 2)
    }
    fn write<T: Sample>(&mut self, data: &[T], rate: u32, channels: usize)
    where
        f32: FromSample<T>,
    {
        if rate == 0 {
            return;
        }
        let step = rate as f64 / 48000.;
        for frame in data.chunks_exact(channels) {
            self.rate.feed(
                [frame[0].to_sample(), frame[1.min(channels - 1)].to_sample()],
                step,
                |f| {
                    let _ = self.tx.push(f);
                },
            );
        }
    }
}
pub(crate) struct Reader {
    rx: Consumer<Frame>,
    last: Frame,
    next: Frame,
    pos: f64,
    ready: bool,
}
impl Reader {
    pub(crate) fn new(rx: Consumer<Frame>) -> Self {
        Self {
            rx,
            last: [0.; 2],
            next: [0.; 2],
            pos: 1.,
            ready: false,
        }
    }
    pub(crate) fn render<T: Sample + FromSample<f32>>(
        &mut self,
        d: &mut [T],
        rate: u32,
        channels: usize,
    ) {
        let queued = self.rx.slots();
        if !self.ready && queued < 720 {
            d.fill(T::EQUILIBRIUM);
            return;
        }
        self.ready = true;
        let step =
            48000. / rate as f64 * (1. + ((queued as f64 - 960.) / 200000.).clamp(-0.004, 0.004));
        for f in d.chunks_exact_mut(channels) {
            while self.pos >= 1. {
                self.last = self.next;
                self.next = self.rx.pop().unwrap_or_else(|_| {
                    self.ready = false;
                    [0.; 2]
                });
                self.pos -= 1.;
            }
            let frame: Frame = std::array::from_fn(|i| {
                self.last[i] + (self.next[i] - self.last[i]) * self.pos as f32
            });
            self.pos += step;
            if channels == 1 {
                f[0] = T::from_sample((frame[0] + frame[1]) * 0.5)
            } else {
                f[0] = T::from_sample(frame[0]);
                f[1] = T::from_sample(frame[1]);
                f[2..].fill(T::EQUILIBRIUM);
            }
        }
    }
}
#[cfg(test)]
#[path = "../tests/unit/audio.rs"]
mod tests;
