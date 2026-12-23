use crate::dsp::{Block, Frame, N};
use rtrb::Consumer;
use sonora::{
    AudioProcessing, Config, StreamConfig,
    config::{EchoCanceller, MaxProcessingRate, Pipeline},
};
use std::collections::BTreeMap;

struct Speaker {
    key: String,
    samples: Consumer<Frame>,
    left: [f32; N],
    right: [f32; N],
}

#[derive(Default)]
pub(super) struct Canceller {
    speaker: Option<Speaker>,
    microphones: BTreeMap<String, Option<Box<AudioProcessing>>>,
}

fn processor() -> Box<AudioProcessing> {
    Box::new(
        AudioProcessing::builder()
            .config(Config {
                echo_canceller: Some(EchoCanceller::default()),
                pipeline: Pipeline {
                    maximum_internal_processing_rate: MaxProcessingRate::Rate48kHz,
                    ..Default::default()
                },
                ..Default::default()
            })
            .capture_config(StreamConfig::new(48000, 1))
            .render_config(StreamConfig::new(48000, 2))
            .build(),
    )
}

impl Canceller {
    pub(super) fn speaker(&mut self, key: String, samples: Consumer<Frame>) {
        self.speaker = Some(Speaker {
            key,
            samples,
            left: [0.; N],
            right: [0.; N],
        });
        for state in self.microphones.values_mut() {
            *state = None;
        }
    }

    pub(super) fn microphone(&mut self, key: String) {
        self.microphones.insert(key, None);
    }

    pub(super) fn remove(&mut self, key: &str) {
        self.microphones.remove(key);
        if self.speaker.as_ref().is_some_and(|s| s.key == key) {
            self.speaker = None;
            for state in self.microphones.values_mut() {
                *state = None;
            }
        }
    }

    pub(super) fn read_speaker(&mut self) {
        let Some(speaker) = &mut self.speaker else {
            return;
        };
        while speaker.samples.slots() > N * 4 {
            let _ = speaker.samples.pop();
        }
        if speaker.samples.slots() < N {
            speaker.left.fill(0.);
            speaker.right.fill(0.);
            return;
        }
        for (l, r) in speaker.left.iter_mut().zip(&mut speaker.right) {
            [*l, *r] = speaker.samples.pop().unwrap_or_default();
        }
    }

    pub(super) fn filter(
        &mut self,
        key: &str,
        enabled: bool,
        src: &mut Consumer<Frame>,
        track: &mut Block,
    ) -> bool {
        let (Some(speaker), Some(state)) = (&self.speaker, self.microphones.get_mut(key)) else {
            return false;
        };
        if !enabled {
            *state = None;
            return false;
        }
        let apm = state.get_or_insert_with(processor);
        let mut input = [0.; N];
        if src.slots() >= N {
            for sample in &mut input {
                let [l, r] = src.pop().unwrap_or_default();
                *sample = (l + r) * 0.5;
            }
        }
        let mut output = [0.; N];
        if apm
            .process_render_f32(
                &[&speaker.left, &speaker.right],
                &mut [&mut [0.; N], &mut [0.; N]],
            )
            .is_err()
            || apm
                .process_capture_f32(&[&input], &mut [&mut output])
                .is_err()
        {
            *state = None;
            output = input;
        }
        for (frame, sample) in track.iter_mut().zip(output) {
            frame[0] += sample;
            frame[1] += sample;
        }
        true
    }
}

#[cfg(test)]
#[path = "../../tests/unit/echo.rs"]
mod tests;
