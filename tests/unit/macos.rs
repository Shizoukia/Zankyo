use super::*;

fn buffer(data: &mut [f32], channels: u32) -> AudioBuffer {
    AudioBuffer {
        mNumberChannels: channels,
        mDataByteSize: size_of_val(data) as u32,
        mData: data.as_mut_ptr().cast(),
    }
}

#[test]
fn echo_only_targets_internal_speakers_and_mic() {
    assert!(internal_endpoint(
        true,
        "BuiltInMicrophoneDevice",
        None,
        None
    ));
    assert!(internal_endpoint(false, "BuiltInSpeakerDevice", None, None));
    assert!(!internal_endpoint(
        false,
        "BuiltInSpeakerDevice",
        Some(u32::from_be_bytes(*b"hdpn")),
        Some(kAudioStreamTerminalTypeSpeaker)
    ));
    assert!(!internal_endpoint(
        false,
        "BuiltInHeadphoneDevice",
        None,
        Some(kAudioStreamTerminalTypeHeadphones)
    ));
    assert!(!internal_endpoint(
        true,
        "BuiltInHeadsetInput",
        None,
        Some(kAudioStreamTerminalTypeHeadsetMicrophone)
    ));
}

#[test]
fn existing_mics_default_to_echo_control_and_keep_independent_switches() {
    let mut cfg: crate::Config =
        serde_json::from_str(r#"{"mic_level":75,"mics":["internal"]}"#).unwrap();
    assert!(cfg.mic.echo_cancellation);
    cfg.mic.echo_cancellation = false;
    let second = cfg.add_microphone();
    let restored: crate::Config =
        serde_json::from_value(serde_json::to_value(cfg).unwrap()).unwrap();
    assert!(!restored.mic.echo_cancellation);
    assert!(restored.microphone(second).unwrap().echo_cancellation);
}

#[test]
fn tap_handles_interleaved_and_planar_stereo() {
    #[repr(C)]
    struct Planar {
        count: u32,
        buffers: [AudioBuffer; 2],
    }
    let mut interleaved = [1., -1., 0.5, -0.5];
    let mut l = [1., 0.5];
    let mut r = [-1., -0.5];
    let packed = AudioBufferList {
        mNumberBuffers: 1,
        mBuffers: [buffer(&mut interleaved, 2)],
    };
    let planar = Planar {
        count: 2,
        buffers: [buffer(&mut l, 1), buffer(&mut r, 1)],
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let mut reader = Reader {
        rate: 48000,
        active: Arc::new(AtomicBool::new(false)),
        sink: Box::new(move |frames, rate| tx.send((frames.to_vec(), rate)).unwrap()),
    };
    for input in [ptr::from_ref(&packed), ptr::from_ref(&planar).cast()] {
        unsafe {
            forward(&mut reader, input);
        }
        assert_eq!(rx.try_recv().unwrap(), (interleaved.to_vec(), 48000));
        assert!(reader.active.swap(false, Ordering::Relaxed));
    }
}
