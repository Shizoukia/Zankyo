use crate::{Channels, Source};
use objc2::{AnyThread, rc::autoreleasepool, runtime::AnyObject};
use objc2_core_audio::*;
use objc2_core_audio_types::{
    AudioBuffer, AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp,
    kAudioFormatFlagIsFloat, kAudioFormatLinearPCM,
};
use objc2_core_foundation::{CFDictionary, CFRetained, CFString};
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSNumber, NSString, NSUUID, ns_string};
use std::{
    cell::Cell,
    ffi::c_void,
    mem::size_of,
    path::{Path, PathBuf},
    ptr::{self, NonNull},
    slice,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

unsafe extern "C" {
    fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
}

pub fn driver_installed() -> bool {
    Path::new("/Library/Audio/Plug-Ins/HAL/Zankyo.driver").is_dir()
}

pub fn remove_driver(config: &Path) -> Result<(), String> {
    use crate::t;
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
    if ["restore.json", "restore-output.json"]
        .iter()
        .any(|file| config.with_file_name(file).exists())
    {
        return Err(t("请先恢复系统输入和输出设备").into());
    }
    let title = t("卸载虚拟音频驱动");
    if MessageDialog::new()
        .set_level(MessageLevel::Warning)
        .set_title(title)
        .set_description(t("将移除所有用户的 Zankyo 虚拟音频设备和驱动监视服务。系统声音会短暂中断，个人设置将保留。继续吗？"))
        .set_buttons(MessageButtons::OkCancel)
        .show() != MessageDialogResult::Ok {
        return Ok(());
    }
    let result = std::process::Command::new("/usr/bin/osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "do shell script (item 1 of argv) with administrator privileges",
            "-e",
            "end run",
            include_str!("../packaging/remove-driver-macos.sh"),
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !result.status.success() || driver_installed() {
        return Err(format!(
            "{} · {}",
            t("未能卸载驱动"),
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    MessageDialog::new()
        .set_title(title)
        .set_description(t(if result.stdout.starts_with(b"restart") {
            "驱动已移除，请重新启动 Mac。"
        } else {
            "驱动已移除，个人设置已保留。"
        }))
        .show();
    Ok(())
}

fn check(status: i32, op: &str) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("Core Audio · {op} ({status})"))
    }
}

fn address(selector: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

fn system_ids(selector: u32) -> Result<Vec<u32>, String> {
    object_ids(kAudioObjectSystemObject as u32, address(selector))
}

fn object_ids(system: u32, mut key: AudioObjectPropertyAddress) -> Result<Vec<u32>, String> {
    let mut bytes = 0;
    unsafe {
        check(
            AudioObjectGetPropertyDataSize(
                system,
                (&mut key).into(),
                0,
                ptr::null(),
                (&mut bytes).into(),
            ),
            "枚举音频会话",
        )?;
        let mut ids = vec![0u32; bytes as usize / size_of::<u32>()];
        if ids.is_empty() {
            return Ok(ids);
        }
        bytes = size_of_val(ids.as_slice()) as u32;
        check(
            AudioObjectGetPropertyData(
                system,
                (&mut key).into(),
                0,
                ptr::null(),
                (&mut bytes).into(),
                NonNull::from(ids.as_mut_slice()).cast(),
            ),
            "读取音频会话",
        )?;
        ids.truncate(bytes as usize / size_of::<u32>());
        Ok(ids)
    }
}

pub fn lookup(uid: &str) -> Option<u32> {
    let name = CFString::from_str(uid);
    let qualifier = ptr::from_ref(&*name);
    let mut key = address(kAudioHardwarePropertyTranslateUIDToDevice);
    let mut bytes = size_of::<u32>() as u32;
    let mut id = 0u32;
    let result = unsafe {
        AudioObjectGetPropertyData(
            kAudioObjectSystemObject as u32,
            (&mut key).into(),
            size_of_val(&qualifier) as u32,
            ptr::from_ref(&qualifier).cast(),
            (&mut bytes).into(),
            NonNull::from(&mut id).cast(),
        )
    };
    (result == 0 && id != 0).then_some(id)
}

pub fn sync_devices(cfg: &crate::Config) -> Result<(), String> {
    use crate::Channel;
    let missing = || crate::t("请使用 Zankyo 安装程序安装虚拟音频驱动").to_owned();
    let selector = u32::from_be_bytes(*b"zkch");
    let Some(device) = lookup(&Channel::Global.uid()) else {
        return if cfg.system_tracks.is_empty() {
            Ok(())
        } else {
            Err(missing())
        };
    };
    let mut key = address(selector);
    if !unsafe { AudioObjectHasProperty(device, (&mut key).into()) } {
        return if cfg.system_tracks.is_empty() {
            Ok(())
        } else {
            Err(missing())
        };
    }
    let names = Channel::CUSTOM
        .map(|ch| {
            if cfg.system_tracks.values().any(|v| *v == ch) {
                cfg.channel_name(ch)
            } else {
                String::new()
            }
        })
        .join("\n");
    let existing = string_property(device, selector);
    if existing.as_deref() == Some(&names) || existing.is_none() && cfg.system_tracks.is_empty() {
        return Ok(());
    }
    let value = CFString::from_str(&names);
    let mut raw = ptr::from_ref(&*value);
    unsafe {
        check(
            AudioObjectSetPropertyData(
                device,
                (&mut key).into(),
                0,
                ptr::null(),
                size_of_val(&raw) as u32,
                NonNull::from(&mut raw).cast(),
            ),
            "更新虚拟音频设备",
        )
    }
}

pub fn built_in_audio(id: &str, input: bool) -> bool {
    let Ok(device) = id.parse::<cpal::DeviceId>() else {
        return false;
    };
    let Some(object) = lookup(&device.1) else {
        return false;
    };
    let transport = unsafe { read::<u32>(object, kAudioDevicePropertyTransportType) };
    if transport.ok() != Some(kAudioDeviceTransportTypeBuiltIn) {
        return false;
    }
    let scope = if input {
        kAudioObjectPropertyScopeInput
    } else {
        kAudioObjectPropertyScopeOutput
    };
    let scoped = |selector| AudioObjectPropertyAddress {
        mScope: scope,
        ..address(selector)
    };
    let source = object_ids(object, scoped(kAudioDevicePropertyDataSource))
        .ok()
        .and_then(|v| v.first().copied());
    let terminal = object_ids(object, scoped(kAudioDevicePropertyStreams))
        .ok()
        .and_then(|v| v.first().copied())
        .and_then(|stream| unsafe { read::<u32>(stream, kAudioStreamPropertyTerminalType).ok() });
    internal_endpoint(input, &device.1, source, terminal)
}

fn internal_endpoint(input: bool, uid: &str, source: Option<u32>, terminal: Option<u32>) -> bool {
    if let Some(source) = source {
        match &source.to_be_bytes() {
            b"ispk" => return !input,
            b"imic" => return input,
            b"hdpn" | b"head" | b"emic" | b"line" => return false,
            _ => {}
        }
    }
    if let Some(kind) = terminal.filter(|&kind| kind != kAudioStreamTerminalTypeUnknown) {
        return kind
            == if input {
                kAudioStreamTerminalTypeMicrophone
            } else {
                kAudioStreamTerminalTypeSpeaker
            };
    }
    uid == if input {
        "BuiltInMicrophoneDevice"
    } else {
        "BuiltInSpeakerDevice"
    }
}

pub struct MonitorVolume {
    level: u32,
    mute: u32,
}
impl MonitorVolume {
    pub fn discover() -> Option<Self> {
        let device = lookup(&crate::Channel::Global.uid())?;
        let controls = object_ids(device, address(kAudioObjectPropertyControlList)).ok()?;
        let find = |class| {
            controls.iter().copied().find(|id| unsafe {
                read::<u32>(*id, kAudioObjectPropertyClass).ok() == Some(class)
            })
        };
        Some(Self {
            level: find(kAudioVolumeControlClassID)?,
            mute: find(kAudioMuteControlClassID)?,
        })
    }
    pub fn gain(&self) -> Option<f32> {
        unsafe {
            if read::<u32>(self.mute, kAudioBooleanControlPropertyValue).ok()? != 0 {
                return Some(0.);
            }
            read::<f32>(self.level, kAudioLevelControlPropertyScalarValue)
                .ok()
                .map(|v| v.clamp(0., 1.))
        }
    }
}

unsafe fn read<T>(id: u32, selector: u32) -> Result<T, String> {
    let mut key = address(selector);
    let mut n = size_of::<T>() as u32;
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    unsafe {
        check(
            AudioObjectGetPropertyData(
                id,
                (&mut key).into(),
                0,
                ptr::null(),
                (&mut n).into(),
                NonNull::from(&mut value).cast(),
            ),
            "读取音频属性",
        )?;
        if n as usize != size_of::<T>() {
            return Err("Core Audio 属性长度不匹配".into());
        }
        Ok(value.assume_init())
    }
}

fn executable(pid: u32) -> Option<PathBuf> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let mut buf = [0u8; 4096];
    let len = unsafe { proc_pidpath(pid as i32, buf.as_mut_ptr().cast(), buf.len() as u32) };
    (len > 0).then(|| PathBuf::from(OsStr::from_bytes(&buf[..len as usize])))
}

fn string_property(object: u32, selector: u32) -> Option<String> {
    unsafe {
        let raw = read::<*mut CFString>(object, selector).ok()?;
        let id = CFRetained::from_raw(NonNull::new(raw)?).to_string();
        (!id.is_empty()).then_some(id)
    }
}

fn bundle_id(object: u32) -> Option<String> {
    string_property(object, kAudioProcessPropertyBundleID)
}

pub fn default_input() -> Result<String, String> {
    let id = unsafe {
        read::<u32>(
            kAudioObjectSystemObject as u32,
            kAudioHardwarePropertyDefaultInputDevice,
        )?
    };
    string_property(id, kAudioDevicePropertyDeviceUID)
        .ok_or_else(|| "无法读取默认输入设备 UID".to_string())
}

pub fn set_default_input(uid: &str) -> Result<(), String> {
    set_default(uid, kAudioHardwarePropertyDefaultInputDevice)
}

pub fn set_default_output(id: &str) -> Result<(), String> {
    let device: cpal::DeviceId = id.parse().map_err(|_| "Invalid output ID")?;
    set_default(&device.1, kAudioHardwarePropertyDefaultOutputDevice)?;
    for _ in 0..50 {
        if crate::audio::default_output().as_deref() == Some(id) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err("Core Audio output change timed out".into())
}

fn set_default(uid: &str, selector: u32) -> Result<(), String> {
    let mut id = system_ids(kAudioHardwarePropertyDevices)?
        .into_iter()
        .find(|id| string_property(*id, kAudioDevicePropertyDeviceUID).as_deref() == Some(uid))
        .ok_or("音频设备已断开")?;
    let mut key = address(selector);
    unsafe {
        check(
            AudioObjectSetPropertyData(
                kAudioObjectSystemObject as u32,
                (&mut key).into(),
                0,
                ptr::null(),
                size_of::<u32>() as u32,
                NonNull::from(&mut id).cast(),
            ),
            "设置默认音频设备",
        )
    }
}

fn identify(path: &Path, object: u32) -> Option<(String, String)> {
    let app = path
        .ancestors()
        .filter(|p| p.extension().is_some_and(|v| v == "app"))
        .last();
    let name = app
        .unwrap_or(path)
        .file_stem()?
        .to_string_lossy()
        .into_owned();
    let id = app
        .and_then(|app| NSBundle::bundleWithPath(&NSString::from_str(app.to_str()?)))
        .and_then(|b| b.bundleIdentifier())
        .map(|s| s.to_string())
        .or_else(|| bundle_id(object))
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    Some((id, name))
}

fn active_pid(object: u32) -> Option<u32> {
    unsafe {
        if read::<u32>(object, kAudioProcessPropertyIsRunningOutput).ok()? == 0 {
            return None;
        }
        let pid = read::<i32>(object, kAudioProcessPropertyPID).ok()?;
        (pid > 0 && pid as u32 != std::process::id()).then_some(pid as u32)
    }
}

pub fn discover(devices: &Channels) -> Result<Vec<Source>, String> {
    autoreleasepool(|_| {
        let own = std::env::current_exe().ok();
        let mut result = Vec::new();
        for obj in system_ids(kAudioHardwarePropertyProcessObjectList)? {
            let Some(pid) = active_pid(obj) else { continue };
            let path = executable(pid);
            if own.is_some() && path == own {
                continue;
            }
            let Some((id, name)) = path
                .as_deref()
                .and_then(|p| identify(p, obj))
                .or_else(|| bundle_id(obj).map(|id| (id.clone(), id)))
            else {
                continue;
            };
            let mut key = address(kAudioProcessPropertyDevices);
            key.mScope = kAudioObjectPropertyScopeOutput;
            let channels = object_ids(obj, key)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|device| string_property(device, kAudioDevicePropertyDeviceUID))
                .filter_map(|uid| {
                    devices.playback(&cpal::DeviceId(cpal::HostId::CoreAudio, uid).to_string())
                })
                .collect();
            result.push(Source {
                id,
                name,
                pid,
                channels,
            });
        }
        result.sort_by_key(|s| s.pid);
        result.dedup_by_key(|s| s.pid);
        Ok(result)
    })
}

type Sink = Box<dyn FnMut(&[f32], u32) + Send>;
struct Reader {
    active: Arc<AtomicBool>,
    rate: u32,
    sink: Sink,
}

unsafe fn samples(buf: &AudioBuffer) -> &[f32] {
    if buf.mData.is_null() || !buf.mData.cast::<f32>().is_aligned() {
        return &[];
    }
    unsafe {
        slice::from_raw_parts(
            buf.mData.cast::<f32>(),
            buf.mDataByteSize as usize / size_of::<f32>(),
        )
    }
}

unsafe extern "C-unwind" fn deliver(
    _: u32,
    _: NonNull<AudioTimeStamp>,
    input: NonNull<AudioBufferList>,
    _: NonNull<AudioTimeStamp>,
    _: NonNull<AudioBufferList>,
    _: NonNull<AudioTimeStamp>,
    ctx: *mut c_void,
) -> i32 {
    let reader = unsafe { &mut *ctx.cast::<Reader>() };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        forward(reader, input.as_ptr());
    }));
    if result.is_ok() { 0 } else { -1 }
}

unsafe fn forward(reader: &mut Reader, list: *const AudioBufferList) {
    unsafe {
        let first = ptr::addr_of!((*list).mBuffers).cast::<AudioBuffer>();
        match (*list).mNumberBuffers {
            1 if (*first).mNumberChannels == 2 => {
                let data = samples(&*first);
                if !data.is_empty() {
                    (reader.sink)(&data[..data.len() & !1], reader.rate);
                    reader.active.store(true, Ordering::Relaxed);
                }
            }
            2 if (*first).mNumberChannels == 1 && (*first.add(1)).mNumberChannels == 1 => {
                let l = samples(&*first);
                let r = samples(&*first.add(1));
                let mut stereo = [0.0; 1024];
                for (left, right) in l.chunks(512).zip(r.chunks(512)) {
                    let len = left.len().min(right.len());
                    for i in 0..len {
                        stereo[2 * i] = left[i];
                        stereo[2 * i + 1] = right[i];
                    }
                    (reader.sink)(&stereo[..2 * len], reader.rate);
                    reader.active.store(true, Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }
}

pub struct Capture {
    active: Arc<AtomicBool>,
    last_audio: Cell<Instant>,
    tap: u32,
    device: u32,
    callback: AudioDeviceIOProcID,
    reader: *mut Reader,
}
impl Capture {
    pub fn failed(&self) -> bool {
        if self.active.swap(false, Ordering::Relaxed) {
            self.last_audio.set(Instant::now());
        }
        self.last_audio.get().elapsed() > Duration::from_secs(3)
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            let mut detached = true;
            if self.callback.is_some() {
                AudioDeviceStop(self.device, self.callback);
                detached = AudioDeviceDestroyIOProcID(self.device, self.callback) == 0;
            }
            if self.device != 0 {
                AudioHardwareDestroyAggregateDevice(self.device);
            }
            if self.tap != 0 {
                AudioHardwareDestroyProcessTap(self.tap);
            }
            if detached && !self.reader.is_null() {
                drop(Box::from_raw(self.reader));
            }
        }
    }
}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: &'static NSString;
}
pub fn mic_authorized() -> bool {
    use objc2::{class, msg_send};
    autoreleasepool(|_| unsafe {
        let status: isize =
            msg_send![class!(AVCaptureDevice),authorizationStatusForMediaType:AVMediaTypeAudio];
        status == 3
    })
}
pub fn request_mic() -> bool {
    use objc2::{class, msg_send, runtime::Bool};
    autoreleasepool(|_| unsafe {
        let device = class!(AVCaptureDevice);
        let status: isize = msg_send![device,authorizationStatusForMediaType:AVMediaTypeAudio];
        match status {
            3 => true,
            0 => {
                let (tx, rx) = std::sync::mpsc::sync_channel(1);
                let completion = block2::RcBlock::new(move |allowed: Bool| {
                    let _ = tx.try_send(allowed.as_bool());
                });
                let _: () = msg_send![device,requestAccessForMediaType: AVMediaTypeAudio, completionHandler: &*completion];
                rx.recv_timeout(Duration::from_secs(90)).unwrap_or(false)
            }
            _ => false,
        }
    })
}
pub fn test_capture(app: &str, sink: Sink) -> Result<Capture, String> {
    let pid = discover(&Channels::default())?
        .into_iter()
        .find(|s| s.id == app)
        .ok_or("Application stopped playback")?
        .pid;
    open_capture(pid, sink, CATapMuteBehavior::Unmuted)
}
pub fn capture(pid: u32, sink: Sink) -> Result<Capture, String> {
    open_capture(pid, sink, CATapMuteBehavior::MutedWhenTapped)
}
fn open_capture(pid: u32, sink: Sink, behavior: CATapMuteBehavior) -> Result<Capture, String> {
    if pid == std::process::id()
        || executable(pid).is_some_and(|path| Some(path) == std::env::current_exe().ok())
    {
        return Err("不能采集混音器自身".into());
    }
    let object = system_ids(kAudioHardwarePropertyProcessObjectList)?
        .into_iter()
        .find(|id| active_pid(*id) == Some(pid))
        .ok_or("应用已停止播放")?;
    autoreleasepool(|_| unsafe {
        let ids = NSArray::from_retained_slice(&[NSNumber::new_u32(object)]);
        let desc = CATapDescription::initStereoMixdownOfProcesses(CATapDescription::alloc(), &ids);
        start_tap(&desc, sink, behavior)
    })
}

pub fn capture_output(
    channel: crate::Channel,
    excluded: &[u32],
    sink: Sink,
) -> Result<Capture, String> {
    autoreleasepool(|_| unsafe {
        let objects: Vec<_> = system_ids(kAudioHardwarePropertyProcessObjectList)?
            .into_iter()
            .filter(|&id| {
                read::<i32>(id, kAudioProcessPropertyPID).is_ok_and(|pid| {
                    pid as u32 == std::process::id() || excluded.contains(&(pid as u32))
                })
            })
            .map(NSNumber::new_u32)
            .collect();
        let desc = CATapDescription::initExcludingProcesses_andDeviceUID_withStream(
            CATapDescription::alloc(),
            &NSArray::from_retained_slice(&objects),
            &NSString::from_str(&channel.uid()),
            0,
        );
        start_tap(&desc, sink, CATapMuteBehavior::Unmuted)
    })
}

fn start_tap(
    desc: &CATapDescription,
    sink: Sink,
    behavior: CATapMuteBehavior,
) -> Result<Capture, String> {
    unsafe {
        desc.setPrivate(true);
        desc.setMuteBehavior(behavior);
        let mut stream = Capture {
            active: Arc::new(AtomicBool::new(false)),
            last_audio: Cell::new(Instant::now()),
            tap: 0,
            device: 0,
            callback: None,
            reader: ptr::null_mut(),
        };
        check(
            AudioHardwareCreateProcessTap(Some(desc), &mut stream.tap),
            "创建应用采集，请检查系统音频录制权限",
        )?;
        let fmt = read::<AudioStreamBasicDescription>(stream.tap, kAudioTapPropertyFormat)?;
        if fmt.mFormatID != kAudioFormatLinearPCM
            || fmt.mFormatFlags & kAudioFormatFlagIsFloat == 0
            || fmt.mBitsPerChannel != 32
            || fmt.mChannelsPerFrame != 2
            || !(8000.0..=384000.0).contains(&fmt.mSampleRate)
        {
            return Err("应用音频不是双声道浮点 PCM".into());
        }

        let uid = desc.UUID().UUIDString();
        let tap = NSDictionary::from_slices(&[ns_string!("uid")], &[&*uid]);
        let taps = NSArray::from_retained_slice(&[tap]);
        let yes = NSNumber::new_bool(true);
        let device_uid = NSUUID::UUID().UUIDString();
        let props = NSDictionary::<NSString, AnyObject>::from_slices(
            &[
                ns_string!("name"),
                ns_string!("uid"),
                ns_string!("private"),
                ns_string!("taps"),
                ns_string!("tapautostart"),
            ],
            &[ns_string!("Zankyo Tap"), &device_uid, &yes, &taps, &yes],
        );
        let dict: &CFDictionary<NSString, AnyObject> = (*props).as_ref();
        check(
            AudioHardwareCreateAggregateDevice(dict.as_opaque(), (&mut stream.device).into()),
            "创建私有音频设备",
        )?;
        stream.reader = Box::into_raw(Box::new(Reader {
            active: stream.active.clone(),
            rate: fmt.mSampleRate.round() as u32,
            sink,
        }));
        check(
            AudioDeviceCreateIOProcID(
                stream.device,
                Some(deliver),
                stream.reader.cast(),
                (&mut stream.callback).into(),
            ),
            "注册采集回调",
        )?;
        check(
            AudioDeviceStart(stream.device, stream.callback),
            "启动应用音频采集",
        )?;
        Ok(stream)
    }
}

#[cfg(test)]
#[path = "../tests/unit/macos.rs"]
mod tests;
