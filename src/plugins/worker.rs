use std::{
    io::{self, Read, Write},
    path::PathBuf,
};
use vst3_host::{AudioBuffers, Vst3Host};

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from(std::env::args_os().nth(2).ok_or("missing VST3")?);
    let mut host = Vst3Host::builder()
        .sample_rate(48000.)
        .block_size(480)
        .input_channels(2)
        .output_channels(2)
        .build()?;
    let mut plugin = host.load_plugin(path)?;
    if plugin.info().audio_inputs == 0 || plugin.info().audio_outputs == 0 {
        return Err("VST3 audio effect required".into());
    }
    if !plugin.is_processing() {
        plugin.start_processing()?;
    }
    let mut buffers = AudioBuffers::new(2, 2, 480, 48000.);
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut data = [0u8; 480 * 8];
    while input.read_exact(&mut data).is_ok() {
        buffers.clear();
        for (n, s) in data.chunks_exact(4).enumerate() {
            buffers.inputs[n % 2][n / 2] = f32::from_le_bytes(s.try_into()?);
        }
        plugin.process_audio(&mut buffers)?;
        for (n, s) in data.chunks_exact_mut(4).enumerate() {
            let value = buffers.outputs[n % 2][n / 2];
            if !value.is_finite() {
                return Err("invalid VST3 output".into());
            }
            s.copy_from_slice(&value.to_le_bytes());
        }
        output.write_all(b"AMFX")?;
        output.write_all(&data)?;
        output.flush()?;
    }
    plugin.stop_processing()?;
    Ok(())
}
