use super::{Frame, Reader, Writer};
use cpal::{
    Data, Device, SampleFormat, Stream,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rtrb::Consumer;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub fn devices(status: &mut crate::engine::Status) {
    #[cfg(target_os = "macos")]
    {
        status.channels = crate::Channels::scan();
    }
    if let Ok(list) = cpal::default_host().devices() {
        for device in list {
            let (Ok(id), Ok(description)) = (device.id(), device.description()) else {
                continue;
            };
            let item = (id.to_string(), description.name().to_owned());
            #[cfg(windows)]
            if status.cables.observe(&item.0, &description) {
                status.cable_names.insert(item.0.clone(), item.1.clone());
            } else if status.channels.register(&item.0, &description) {
                continue;
            }
            #[cfg(target_os = "macos")]
            if id.1.starts_with("dev.shizoukia.zankyo.") {
                continue;
            }
            if device.default_input_config().is_ok() {
                status.inputs.push(item.clone());
            }
            if device.default_output_config().is_ok() {
                status.outputs.push(item);
            }
        }
    }
}
pub fn default_output() -> Option<String> {
    cpal::default_host()
        .default_output_device()?
        .id()
        .ok()
        .map(|id| id.to_string())
}

pub struct Endpoint {
    _stream: Stream,
    errors: std::sync::mpsc::Receiver<cpal::StreamError>,
    failed: Arc<AtomicBool>,
}
impl Endpoint {
    pub fn failed(&self) -> bool {
        let failed = self.failed.load(Ordering::Acquire);
        if let Ok(e) = self.errors.try_recv() {
            log::error!("stream: {e}");
        }
        failed
    }
}
fn device(id: &str) -> Result<Device, String> {
    let parsed: cpal::DeviceId = id.parse().map_err(|_| "Invalid device UID")?;
    #[cfg(target_os = "macos")]
    if parsed.1.starts_with("dev.shizoukia.zankyo.") {
        type MacDevice = <cpal::platform::CoreAudioHost as HostTrait>::Device;
        return crate::platform::lookup(&parsed.1)
            .map(|object| MacDevice::new(object).into())
            .ok_or_else(|| format!("Device unavailable: {id}"));
    }
    cpal::default_host()
        .device_by_id(&parsed)
        .ok_or_else(|| format!("Device unavailable: {id}"))
}
fn supported(f: SampleFormat) -> Result<(), String> {
    match f {
        SampleFormat::F32 | SampleFormat::I16 | SampleFormat::U16 | SampleFormat::I32 => Ok(()),
        _ => Err(format!("Unsupported format: {f}")),
    }
}
pub fn input(id: &str, mut writer: Writer) -> Result<Endpoint, String> {
    let dev = device(id)?;
    let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
    let format = cfg.sample_format();
    supported(format)?;
    let rate = cfg.sample_rate();
    let channels = cfg.channels() as usize;
    let failed = Arc::new(AtomicBool::new(false));
    let error = failed.clone();
    let (send, errors) = std::sync::mpsc::sync_channel(1);
    log::debug!("open {id} {format:?} {rate} Hz {channels} ch");
    let stream = dev
        .build_input_stream_raw(
            &cfg.config(),
            format,
            move |d: &Data, _| {
                macro_rules! write {
                    ($t:ty) => {
                        if let Some(s) = d.as_slice::<$t>() {
                            writer.write(s, rate, channels)
                        }
                    };
                }
                match format {
                    SampleFormat::F32 => write!(f32),
                    SampleFormat::I16 => write!(i16),
                    SampleFormat::U16 => write!(u16),
                    SampleFormat::I32 => write!(i32),
                    _ => {}
                }
            },
            move |e| {
                let _ = send.try_send(e);
                error.store(true, Ordering::Release);
            },
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(Endpoint {
        _stream: stream,
        errors,
        failed,
    })
}
pub fn output(
    id: &str,
    rx: Consumer<Frame>,
    #[cfg(target_os = "macos")] mut reference: Option<Writer>,
) -> Result<Endpoint, String> {
    let dev = device(id)?;
    let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
    let format = cfg.sample_format();
    supported(format)?;
    let rate = cfg.sample_rate();
    let channels = cfg.channels() as usize;
    let failed = Arc::new(AtomicBool::new(false));
    let error = failed.clone();
    let (send, errors) = std::sync::mpsc::sync_channel(1);
    log::debug!("open {id} {format:?} {rate} Hz {channels} ch");
    let mut reader = Reader::new(rx);
    let stream = dev
        .build_output_stream_raw(
            &cfg.config(),
            format,
            move |d, _| {
                macro_rules! render {
                    ($t:ty) => {
                        if let Some(s) = d.as_slice_mut::<$t>() {
                            reader.render(s, rate, channels);
                            #[cfg(target_os = "macos")]
                            if let Some(reference) = &mut reference {
                                reference.write(s, rate, channels);
                            }
                        }
                    };
                }
                match format {
                    SampleFormat::F32 => render!(f32),
                    SampleFormat::I16 => render!(i16),
                    SampleFormat::U16 => render!(u16),
                    SampleFormat::I32 => render!(i32),
                    _ => {}
                }
            },
            move |e| {
                let _ = send.try_send(e);
                error.store(true, Ordering::Release);
            },
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(Endpoint {
        _stream: stream,
        errors,
        failed,
    })
}
