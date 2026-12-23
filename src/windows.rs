use crate::{Channels, Source};
use std::{
    collections::BTreeMap,
    error::Error,
    path::Path,
    ptr,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_DeviceDesc,
        Foundation::{CloseHandle, PROPERTYKEY},
        Media::Audio::{
            AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2,
            IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
            eRender,
        },
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, StructuredStorage::PROPVARIANT},
            Threading::{
                OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
    },
    core::{Interface, PWSTR},
};

type Sink = Box<dyn FnMut(&[f32], u32) + Send>;
type Sessions = BTreeMap<u32, Vec<IAudioSessionControl2>>;

pub struct Apartment;

pub fn show_device_notice() -> bool {
    use crate::t;
    use rfd::{MessageDialog, MessageDialogResult};
    MessageDialog::new()
        .set_title(t("欢迎使用 Windows 版 Zankyo"))
        .set_description(format!("{}\n\n{}\n\n{}",
            t("谢谢 Windows，连虚拟声卡也得先过驱动签名这一关。"),
            t("点「＋」新建的是软件通道。把正在播放的应用拖进去即可混音，Windows 声音设置里不会新增设备。"),
            t("需要独立的系统输入或输出？安装 VB-CABLE 后，在「输出与混音」里分配线路或重命名。每条线路同时只能分配给一个用途。")))
        .show()==MessageDialogResult::Ok
}

pub fn install_stream() -> Result<(), String> {
    use windows::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        core::{HSTRING, PCWSTR, w},
    };
    let missing = || crate::t("请使用 Zankyo 安装程序安装虚拟音频驱动").to_owned();
    let base = std::env::var_os("ProgramFiles").ok_or_else(missing)?;
    let dir = Path::new(&base).join("Zankyo");
    let script = dir.join(r"driver\install.ps1");
    if !script.is_file() || !std::env::current_exe().is_ok_and(|exe| exe.parent() == Some(&dir)) {
        return Err(missing());
    }
    let system = std::env::var_os("SystemRoot").ok_or_else(missing)?;
    let shell = Path::new(&system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let args = format!(
        r#"-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File "{}" -Action Install -Stream"#,
        script.display()
    );
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            &HSTRING::from(shell.as_os_str()),
            &HSTRING::from(args),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as usize <= 32 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

impl Apartment {
    pub fn enter() -> windows::core::Result<Self> {
        wasapi::initialize_mta().ok()?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { wasapi::deinitialize() }
    }
}

fn active_sessions(mut observe: impl FnMut(u32, &str)) -> windows::core::Result<Sessions> {
    let mut active = Sessions::new();
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let endpoints = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..endpoints.GetCount()? {
            let device = endpoints.Item(i)?;
            let uid = device.GetId()?;
            let id = uid.to_string();
            CoTaskMemFree(Some(uid.0.cast()));
            let id = cpal::DeviceId(cpal::HostId::Wasapi, id.unwrap_or_default()).to_string();
            let Ok(sessions) = device
                .Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                .and_then(|manager| manager.GetSessionEnumerator())
            else {
                continue;
            };
            for j in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(control) = sessions
                    .GetSession(j)
                    .and_then(|session| session.cast::<IAudioSessionControl2>())
                else {
                    continue;
                };
                let Ok(pid) = control.GetProcessId() else {
                    continue;
                };
                if pid != 0
                    && pid != std::process::id()
                    && control.GetState().ok() == Some(AudioSessionStateActive)
                {
                    observe(pid, &id);
                    active.entry(pid).or_default().push(control);
                }
            }
        }
    }
    Ok(active)
}

fn executable(pid: u32) -> Option<String> {
    let mut path = vec![0u16; 32768];
    let mut size = path.len() as u32;
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(path.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
    }
    String::from_utf16(&path[..size as usize]).ok()
}

pub fn discover(devices: &Channels) -> Result<Vec<Source>, String> {
    let _com = Apartment::enter().map_err(|e| e.to_string())?;
    let own = executable(std::process::id()).map(|s| s.to_lowercase());
    let mut routed = BTreeMap::<_, std::collections::BTreeSet<_>>::new();
    let sessions = active_sessions(|pid, id| {
        if let Some(ch) = devices.playback(id) {
            routed.entry(pid).or_default().insert(ch);
        }
    })
    .map_err(|e| e.to_string())?;
    Ok(sessions
        .into_keys()
        .filter_map(|pid| {
            let path = executable(pid)?;
            let id = path.to_lowercase();
            if own.as_ref() == Some(&id) {
                return None;
            }
            let name = Path::new(&path).file_stem()?.to_str()?.to_owned();
            Some(Source {
                id,
                name,
                pid,
                channels: routed.remove(&pid).unwrap_or_default(),
            })
        })
        .collect())
}

pub struct MutedSessions(Vec<ISimpleAudioVolume>);

impl MutedSessions {
    pub fn claim(pid: u32) -> Result<Self, Box<dyn Error>> {
        let sessions = active_sessions(|_, _| {})?
            .remove(&pid)
            .ok_or("音频会话已结束")?;
        let volumes = sessions
            .iter()
            .map(|c| c.cast::<ISimpleAudioVolume>())
            .collect::<windows::core::Result<Vec<_>>>()?;
        let mut muted = Self(Vec::new());
        unsafe {
            for volume in &volumes {
                if volume.GetMute()?.as_bool() {
                    return Err("应用已在 Windows 中静音".into());
                }
            }
            for volume in volumes {
                volume.SetMute(true, ptr::null())?;
                muted.0.push(volume);
            }
        }
        Ok(muted)
    }

    fn still_muted(&self) -> bool {
        self.0
            .iter()
            .all(|v| unsafe { v.GetMute().is_ok_and(|value| value.as_bool()) })
    }
}

impl Drop for MutedSessions {
    fn drop(&mut self) {
        for volume in &self.0 {
            unsafe {
                if volume.GetMute().is_ok_and(|value| value.as_bool()) {
                    let _ = volume.SetMute(false, ptr::null());
                }
            }
        }
    }
}

fn run(
    pid: u32,
    mut sink: Sink,
    ready: &SyncSender<Result<(), String>>,
    stop: Receiver<()>,
) -> Result<(), Box<dyn Error>> {
    let _com = Apartment::enter()?;
    let format = WaveFormat::new(32, 32, SampleType::Float, 48000, 2, None);
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: 0,
    };
    let mut client = AudioClient::new_application_loopback_client(pid, true)?;
    client.initialize_client(&format, Direction::Capture, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let capture = client.get_audiocaptureclient()?;
    let mut bytes = vec![0u8; 8192 * 8];
    let mut samples = vec![0f32; 8192 * 2];
    client.start_stream()?;
    let mut muted = None;
    let mut last_packet = Instant::now();
    let mut last_check = Instant::now();
    while matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
        if last_check.elapsed() >= Duration::from_millis(500) {
            if last_packet.elapsed() >= Duration::from_secs(2) {
                return Err("Windows 未提供回环数据，已恢复原播放路径".into());
            }
            if muted
                .as_ref()
                .is_some_and(|sessions: &MutedSessions| !sessions.still_muted())
            {
                return Err("应用已恢复直接播放".into());
            }
            last_check = Instant::now();
        }
        if capture.get_next_packet_size()?.unwrap_or(0) == 0 {
            let _ = event.wait_for_event(50);
            continue;
        }
        let (frames, _) = capture.read_from_device(&mut bytes)?;
        if frames == 0 {
            continue;
        }
        last_packet = Instant::now();
        if muted.is_none() {
            muted = Some(MutedSessions::claim(pid)?);
            ready.send(Ok(()))?;
            continue;
        }
        let packet = &mut samples[..frames as usize * 2];
        for (sample, bytes) in packet.iter_mut().zip(bytes.chunks_exact(4)) {
            *sample = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        }
        sink(packet, 48000);
    }
    client.stop_stream()?;
    Ok(())
}

pub struct Capture {
    stop: SyncSender<()>,
    worker: Option<JoinHandle<()>>,
}

impl Capture {
    pub fn failed(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.stop.try_send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub fn capture(pid: u32, sink: Sink) -> Result<Capture, String> {
    if pid == 0 || pid == std::process::id() {
        return Err("无效的音频进程".into());
    }
    let (stop, rx) = mpsc::sync_channel(1);
    let (tx, ready) = mpsc::sync_channel(1);
    let worker = thread::Builder::new()
        .name(format!("wasapi-{pid}"))
        .spawn(move || {
            if let Err(error) = run(pid, sink, &tx, rx) {
                log::error!("WASAPI pid={pid}: {error}");
                let _ = tx.try_send(Err(error.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
    ready
        .recv_timeout(Duration::from_secs(5))
        .map_err(|e| e.to_string())??;
    Ok(Capture {
        stop,
        worker: Some(worker),
    })
}
#[repr(transparent)]
#[derive(Clone)]
struct PolicyConfig(windows::core::IUnknown);

#[repr(C)]
struct PolicyConfigVtable {
    base: windows::core::IUnknown_Vtbl,
    // IPolicyConfig for Windows 10 RS1 and later.
    unused: [usize; 9],
    set_property: unsafe extern "system" fn(
        *mut std::ffi::c_void,
        windows::core::PCWSTR,
        *const PROPERTYKEY,
        *const PROPVARIANT,
    ) -> windows::core::HRESULT,
    set_default: unsafe extern "system" fn(
        *mut std::ffi::c_void,
        windows::core::PCWSTR,
        windows::Win32::Media::Audio::ERole,
    ) -> windows::core::HRESULT,
}

unsafe impl Interface for PolicyConfig {
    type Vtable = PolicyConfigVtable;
    const IID: windows::core::GUID =
        windows::core::GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}

impl PolicyConfig {
    fn open() -> windows::core::Result<Self> {
        let clsid = windows::core::GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
        unsafe { CoCreateInstance(&clsid, None, CLSCTX_ALL) }
    }

    fn rename(&self, id: &str, label: &str) -> Result<(), String> {
        use windows::{
            Win32::{System::Variant::VT_LPWSTR, UI::Shell::SHStrDupW},
            core::{HSTRING, PCWSTR},
        };
        let endpoint: cpal::DeviceId = id.parse().map_err(|_| "Invalid WASAPI endpoint")?;
        let uid = HSTRING::from(endpoint.1);
        let mut value = PROPVARIANT::default();
        unsafe {
            let text = SHStrDupW(&HSTRING::from(label)).map_err(|e| e.to_string())?;
            let data = &mut *value.Anonymous.Anonymous;
            data.vt = VT_LPWSTR;
            data.Anonymous.pwszVal = text;
            (self.vtable().set_property)(
                self.as_raw(),
                PCWSTR(uid.as_ptr()),
                &PKEY_Device_DeviceDesc,
                &value,
            )
            .ok()
            .map_err(|e| e.to_string())
        }
    }
}

pub fn rename_cable(
    cable: crate::cable::Cable,
    pair: &crate::channels::Pair,
    label: &str,
) -> Result<(), String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let read = |id: &str, input: bool| {
        let uid: cpal::DeviceId = id.parse().map_err(|_| "Invalid WASAPI endpoint")?;
        let device = host.device_by_id(&uid).ok_or(crate::t("设备离线"))?;
        let info = device.description().map_err(|e| e.to_string())?;
        if info.driver().and_then(crate::cable::Cable::identify) != Some(cable)
            || info.supports_input() != input
            || info.supports_output() == input
        {
            return Err(crate::t("无法确认线路身份，请刷新设备后重试").into());
        }
        Ok(info.name().to_owned())
    };
    crate::cable::rename_pair(pair, label, read, |id, name| {
        PolicyConfig::open()
            .map_err(|e| e.to_string())?
            .rename(id, name)
    })
}

pub fn media_output() -> Option<String> {
    use windows::Win32::Media::Audio::eMultimedia;
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let uid = devices
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()?
            .GetId()
            .ok()?;
        let id = uid.to_string();
        CoTaskMemFree(Some(uid.0.cast()));
        Some(cpal::DeviceId(cpal::HostId::Wasapi, id.ok()?).to_string())
    }
}

pub fn set_default_output(id: &str, media: bool) -> Result<(), String> {
    use windows::{
        Win32::Media::Audio::{eConsole, eMultimedia},
        core::HSTRING,
    };
    let endpoint: cpal::DeviceId = id.parse().map_err(|_| "Invalid output ID")?;
    let role = if media { eMultimedia } else { eConsole };
    unsafe {
        let policy = PolicyConfig::open().map_err(|e| e.to_string())?;
        (policy.vtable().set_default)(
            policy.as_raw(),
            windows::core::PCWSTR(HSTRING::from(endpoint.1).as_ptr()),
            role,
        )
        .ok()
        .map_err(|e| e.to_string())
    }
}

pub fn disable_maximize(ui: &cpui::Ui) {
    use cpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW, SetWindowLongW, WS_MAXIMIZEBOX},
    };
    if let Ok(handle) = ui.window_handle()
        && let RawWindowHandle::Win32(window) = handle.as_raw()
    {
        let hwnd = HWND(window.hwnd.get() as *mut _);
        unsafe {
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            let mask = WS_MAXIMIZEBOX.0 as i32;
            if style & mask != 0 {
                SetWindowLongW(hwnd, GWL_STYLE, style & !mask);
            }
        }
    }
}
