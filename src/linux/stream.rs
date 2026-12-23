use super::pulse::{Pulse, Result};
use crate::{
    audio::{Reader, Writer},
    dsp::Frame,
};
use libpulse_binding::{
    def::BufferAttr,
    sample::{Format, Spec},
    stream::{FlagSet, PeekResult, SeekMode, State, Stream},
};
use rtrb::Consumer;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
};

pub struct Endpoint {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Endpoint {
    pub fn failed(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }

    fn start(id: &str, mut audio: Audio) -> Result<Self> {
        if id.is_empty() || id.contains('\0') {
            return Err("Invalid audio device".into());
        }
        let id = id.to_owned();
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let (send, ready) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name(format!("audio:{id}"))
            .spawn(move || {
                let mut run = || -> Result<()> {
                    let mut pulse = Pulse::open()?;
                    let spec = Spec {
                        format: Format::FLOAT32NE,
                        channels: 2,
                        rate: 48000,
                    };
                    let mut stream =
                        Stream::new(&mut pulse.ctx, &id, &spec, None).ok_or("PulseAudio stream")?;
                    let attr = BufferAttr {
                        maxlength: u32::MAX,
                        tlength: 960 * 8,
                        minreq: 240 * 8,
                        prebuf: u32::MAX,
                        fragsize: 240 * 8,
                    };
                    let flags = FlagSet::DONT_MOVE | FlagSet::ADJUST_LATENCY;
                    match audio {
                        Audio::Record(_) => stream.connect_record(Some(&id), Some(&attr), flags),
                        Audio::Play(_) => {
                            stream.connect_playback(Some(&id), Some(&attr), flags, None, None)
                        }
                    }
                    .map_err(|e| format!("{e}"))?;
                    pulse.until(|_| stream.get_state() != State::Creating)?;
                    if stream.get_state() != State::Ready {
                        return Err(format!("{id}: {}", pulse.ctx.errno()));
                    }
                    if stream.get_device_name().as_deref() != Some(id.as_str()) {
                        return Err(format!("PulseAudio: {id} unavailable"));
                    }
                    let _ = send.send(Ok(()));
                    while !done.load(Ordering::Acquire) {
                        if stream.get_state() != State::Ready {
                            return Err(format!("{id} disconnected"));
                        }
                        audio.transfer(&mut stream)?;
                        pulse.tick()?;
                    }
                    let _ = stream.disconnect();
                    Ok(())
                };
                if let Err(error) = run() {
                    log::error!("{id}: {error}");
                    let _ = send.send(Err(error));
                }
            })
            .map_err(|e| e.to_string())?;
        let endpoint = Self {
            stop,
            worker: Some(worker),
        };
        ready.recv().map_err(|e| e.to_string())??;
        Ok(endpoint)
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub type Receive = Box<dyn FnMut(&[f32], u32) + Send>;
enum Audio {
    Record(Receive),
    Play(Reader),
}

impl Audio {
    fn transfer(&mut self, stream: &mut Stream) -> Result<()> {
        let mut samples = [0f32; 960];
        match self {
            Self::Record(receive) => {
                while stream.readable_size().unwrap_or(0) > 0 {
                    match stream.peek().map_err(|e| format!("{e}"))? {
                        PeekResult::Empty => break,
                        PeekResult::Hole(_) => {}
                        PeekResult::Data(bytes) => {
                            for chunk in bytes.chunks(samples.len() * 4) {
                                for (value, raw) in samples.iter_mut().zip(chunk.as_chunks::<4>().0)
                                {
                                    *value = f32::from_ne_bytes(*raw);
                                }
                                receive(&samples[..chunk.len() / 4], 48000);
                            }
                        }
                    }
                    stream.discard().map_err(|e| format!("{e}"))?;
                }
            }
            Self::Play(reader) => {
                let mut bytes = [0u8; 3840];
                let mut writable = stream.writable_size().unwrap_or(0);
                while writable >= 8 {
                    let len = writable.min(bytes.len()) / 8 * 8;
                    reader.render(&mut samples[..len / 4], 48000, 2);
                    for (out, value) in bytes[..len].as_chunks_mut::<4>().0.iter_mut().zip(&samples)
                    {
                        *out = value.to_ne_bytes();
                    }
                    stream
                        .write_copy(&bytes[..len], 0, SeekMode::Relative)
                        .map_err(|e| format!("{e}"))?;
                    writable -= len;
                }
            }
        }
        Ok(())
    }
}
pub fn record(id: &str, receive: Receive) -> Result<Endpoint> {
    Endpoint::start(id, Audio::Record(receive))
}
pub fn input(id: &str, mut writer: Writer) -> Result<Endpoint> {
    record(id, Box::new(move |s, r| writer.push(s, r)))
}
pub fn output(id: &str, rx: Consumer<Frame>) -> Result<Endpoint> {
    Endpoint::start(id, Audio::Play(Reader::new(rx)))
}
