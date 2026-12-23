use crate::{Chain, Config, Effect};
use nnnoiseless::DenoiseState;

pub const N: usize = 480;
pub type Frame = [f32; 2];
pub type Block = [Frame; N];
pub const SILENT: Block = [[0.; 2]; N];

struct Noise {
    model: Box<DenoiseState<'static>>,
    delay: [f32; N],
}
impl Noise {
    fn new() -> Self {
        Self {
            model: DenoiseState::new(),
            delay: [0.; N],
        }
    }
    fn run(&mut self, x: &mut Block, ch: usize, mix: f32) {
        let input = x.map(|f| f[ch] * 32768.);
        let mut clean = [0.; N];
        self.model.process_frame(&mut clean, &input);
        for (i, f) in x.iter_mut().enumerate() {
            let prev = std::mem::replace(&mut self.delay[i], f[ch]);
            f[ch] = prev * (1. - mix) + clean[i] * (mix / 32768.);
        }
    }
}
pub fn gate_db(amount: u8) -> f32 {
    -65. + f32::from(amount.min(100)) * 0.5
}

struct Stage {
    path: Option<std::path::PathBuf>,
    insert: Option<crate::plugins::Insert>,
    kind: usize,
    noise: Option<[Noise; 2]>,
    low: Frame,
    env: f32,
    gate: f32,
}
impl Stage {
    fn new(fx: &Effect) -> Self {
        let kind = fx.kind;
        Self {
            path: fx.plugin.clone(),
            insert: fx.plugin.clone().map(crate::plugins::Insert::new),
            kind,
            noise: (kind == 0).then(|| [Noise::new(), Noise::new()]),
            low: [0.; 2],
            env: 0.,
            gate: 0.,
        }
    }
    fn process(&mut self, x: &mut Block, fx: &Effect) {
        let amount = fx.amount.min(100) as f32 / 100.;
        if let Some(plugin) = &mut self.insert {
            plugin.process(x, amount);
            return;
        }
        if let Some(noise) = &mut self.noise {
            for (ch, n) in noise.iter_mut().enumerate() {
                n.run(x, ch, amount);
            }
            return;
        }
        let threshold = 10f32.powf(gate_db(fx.amount) / 20.);
        let ceiling = 10f32.powf(-amount * 0.6);
        let gain = 10f32.powf((amount - 0.5) * 1.2);
        for f in x {
            let peak = f[0].abs().max(f[1].abs());
            self.env = peak.max(self.env * 0.9996);
            let g = match self.kind {
                1 => {
                    let target = if self.env >= threshold { 1. } else { 0. };
                    self.gate +=
                        (target - self.gate) * if target > self.gate { 0.02 } else { 0.001 };
                    self.gate
                }
                2 => {
                    for (s, l) in f.iter_mut().zip(&mut self.low) {
                        *l += 0.08 * (*s - *l);
                        *s += (*s - *l) * (amount * 1.5);
                    }
                    continue;
                }
                3 => {
                    if self.env > 0.18 {
                        (0.18 / self.env).powf(amount * 0.9)
                    } else {
                        1.
                    }
                }
                4 => ceiling / self.env.max(ceiling),
                5 => gain,
                _ => 1.,
            };
            for s in f {
                *s *= g;
            }
        }
    }
}
#[derive(Default)]
pub struct Rack(Vec<Stage>);
impl Rack {
    pub fn prepare(&mut self, chain: &Chain) {
        let mut len = 0;
        for fx in chain.iter().filter(|f| f.enabled) {
            if self
                .0
                .get(len)
                .is_none_or(|s| s.kind != fx.kind || s.path != fx.plugin)
            {
                self.0.truncate(len);
                self.0.push(Stage::new(fx));
            }
            len += 1;
        }
        self.0.truncate(len);
    }
    pub fn run(&mut self, x: &mut Block, chain: &Chain) {
        for (s, fx) in self.0.iter_mut().zip(chain.iter().filter(|f| f.enabled)) {
            s.process(x, fx);
        }
    }
}
pub fn balance(cfg: &Config, i: usize) -> f32 {
    cfg.balances.iter().map(|group| group.gain(i)).product()
}
#[derive(Clone, Copy, PartialEq)]
pub enum Destination {
    Monitor(usize),
    Stream,
    Microphone,
}

pub fn mix(dest: Destination, cfg: &Config, tracks: &[Block], previous: &mut [f32]) -> Block {
    let mut out = SILENT;
    let bus = match dest {
        Destination::Monitor(i) => &cfg.outputs[i],
        Destination::Stream => &cfg.stream,
        Destination::Microphone => &cfg.virtual_bus,
    };
    for i in 0..tracks.len() {
        let mic = cfg.microphone(i);
        let g = if bus.mute[0]
            || bus.mute[i]
            || mic.is_some_and(|m| cfg.mute_all_mics || m.muted)
            || (dest == Destination::Microphone && matches!(i, 0 | 2))
        {
            0.
        } else if i == 0 {
            bus.level[0] as f32 / 100.
        } else {
            (bus.level[0] as f32 * bus.level[i] as f32 / 10000.)
                * if let Some(mic) = mic {
                    f32::from(mic.level.min(100)) / 100.
                } else {
                    1.
                }
                * if matches!(dest, Destination::Monitor(_)) {
                    balance(cfg, i)
                } else {
                    1.
                }
        };
        let start = std::mem::replace(&mut previous[i], g);
        if g == 0. {
            continue;
        }
        for (n, (frame, src)) in out.iter_mut().zip(&tracks[i]).enumerate() {
            let volume = start + (g - start) * (n + 1) as f32 / N as f32;
            for ch in 0..2 {
                frame[ch] += src[ch] * volume;
            }
        }
    }
    for f in &mut out {
        for s in f {
            *s = if s.is_finite() {
                s.clamp(-0.99, 0.99)
            } else {
                0.
            };
        }
    }
    out
}

#[cfg(test)]
#[path = "../tests/unit/dsp.rs"]
mod tests;
