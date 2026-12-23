use crate::{
    Channel, Channels, Config, Source,
    audio::{self, Devices, Endpoint},
    dsp::{self, Destination, Frame, N, Rack, SILENT},
    platform, save,
};
use rtrb::{Consumer, Producer};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Seek, Write},
    path::Path,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

#[derive(Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct Status {
    #[serde(default)]
    pub default_device: String,
    #[serde(default)]
    pub global_default: bool,
    #[cfg(target_os = "macos")]
    #[serde(default)]
    pub mic_authorized: bool,
    pub apps: BTreeMap<String, String>,
    #[serde(default)]
    pub channels: Channels,
    #[cfg(any(windows, test))]
    #[serde(default)]
    pub cables: crate::cable::Cables,
    #[cfg(any(windows, test))]
    #[serde(default)]
    pub cable_names: BTreeMap<String, String>,
    #[cfg(any(windows, test))]
    #[serde(default)]
    pub cable_mode: bool,
    #[serde(default)]
    pub routed: BTreeMap<String, BTreeSet<Channel>>,
    pub inputs: Devices,
    pub outputs: Devices,
    pub active: BTreeSet<String>,
    pub errors: Vec<String>,
    pub playing: bool,
}
impl Status {
    pub fn native_devices(&self) -> bool {
        #[cfg(any(windows, test))]
        {
            !self.cable_mode
        }
        #[cfg(not(any(windows, test)))]
        {
            true
        }
    }
    pub fn channel_label(&self, cfg: &Config, channel: Channel) -> String {
        #[cfg(any(windows, test))]
        if !self.native_devices() {
            return cfg
                .cables
                .iter()
                .find(|(_, role)| **role == channel)
                .map_or_else(
                    || {
                        crate::t(if Channel::CUSTOM.contains(&channel) {
                            "未分配线路"
                        } else {
                            "软件分流"
                        })
                        .into()
                    },
                    |(cable, _)| {
                        self.cables
                            .0
                            .get(cable)
                            .and_then(|p| self.cable_names.get(&p.playback))
                            .cloned()
                            .unwrap_or_else(|| format!("{} Input", cable.name()))
                    },
                );
        }
        cfg.channel_name(channel)
    }
    pub fn send_label(&self, channel: Channel) -> &str {
        #[cfg(any(windows, test))]
        if !self.native_devices() {
            if let Some(pair) = self.channels.0.get(&channel)
                && let Some((&cable, _)) = self.cables.0.iter().find(|(_, p)| *p == pair)
            {
                return self
                    .cable_names
                    .get(&pair.recording)
                    .map_or(cable.name(), String::as_str);
            }
            return crate::t("未分配线路");
        }
        channel.name()
    }
    pub fn mic_active(&self, cfg: &Config, i: usize) -> bool {
        cfg.microphone(i).is_some_and(|m| {
            m.devices
                .iter()
                .any(|id| self.active.contains(&mic_key(i, id)))
        })
    }
    pub fn monitor_label(&self) -> &'static str {
        crate::t(if self.global_default {
            "接管前的默认输出"
        } else {
            "系统默认输出"
        })
    }

    pub fn scan(_cfg: &Config) -> (Self, Vec<Source>) {
        Self::read(_cfg, false)
    }
    fn read(_cfg: &Config, _sync: bool) -> (Self, Vec<Source>) {
        let mut status = Status::default();
        #[cfg(target_os = "macos")]
        {
            status.mic_authorized = platform::mic_authorized();
        }
        #[cfg(not(target_os = "linux"))]
        audio::devices(&mut status);
        #[cfg(windows)]
        status.bind_cables(_cfg);
        #[cfg(not(target_os = "linux"))]
        let apps = platform::discover(&status.channels);
        #[cfg(target_os = "linux")]
        let apps = platform::scan(&mut status, _sync.then_some(_cfg));
        let mut list = apps.unwrap_or_else(|e| {
            status.errors.push(e);
            vec![]
        });
        status.apps = list
            .iter()
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect();
        for app in &mut list {
            app.channels.remove(&Channel::Global);
            if !app.channels.is_empty() {
                status
                    .routed
                    .entry(app.id.clone())
                    .or_default()
                    .extend(&app.channels);
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            status.default_device = audio::default_output().unwrap_or_default();
        }
        status.inputs.retain(|(_, n)| n != "Zankyo Tap");
        status.outputs.retain(|(_, n)| n != "Zankyo Tap");
        (status, list)
    }
}
#[cfg(target_os = "macos")]
mod echo;

enum Command {
    #[cfg(target_os = "macos")]
    Speaker(String, Consumer<Frame>),
    #[cfg(target_os = "macos")]
    BuiltInMic(String),
    #[cfg(target_os = "macos")]
    SystemGain(f32),
    Config(Box<Config>),
    Listen(String, usize, Consumer<Frame>),
    Play(String, Producer<Frame>),
    Remove(String),
}
fn render(rx: Receiver<Command>, mut meter: File) {
    let mut racks = Vec::<Rack>::new();
    let mut tracks = Vec::<dsp::Block>::new();
    let mut inputs = BTreeMap::new();
    let mut outputs = BTreeMap::new();
    let mut cfg = Config::default();
    let mut next = Instant::now();
    let mut levels = vec![0u8; 7];
    let mut tick = 0;
    #[cfg(target_os = "macos")]
    let mut system_gain = 1.;
    #[cfg(target_os = "macos")]
    let mut echo = echo::Canceller::default();
    loop {
        let wait = if inputs.is_empty() || outputs.is_empty() {
            Duration::from_secs(2)
        } else {
            Duration::ZERO
        };
        let first = match rx.recv_timeout(wait) {
            Ok(v) => Some(v),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => None,
        };
        for msg in first.into_iter().chain(rx.try_iter()) {
            match msg {
                #[cfg(target_os = "macos")]
                Command::SystemGain(gain) => system_gain = gain,
                #[cfg(target_os = "macos")]
                Command::Speaker(key, reference) => echo.speaker(key, reference),
                #[cfg(target_os = "macos")]
                Command::BuiltInMic(key) => echo.microphone(key),
                Command::Config(new) => {
                    cfg = *new;
                    racks.resize_with(cfg.chains.len(), Rack::default);
                    tracks.resize(cfg.chains.len(), SILENT);
                    levels.resize(cfg.chains.len() + 1 + cfg.microphones.len(), 0);
                    for (rack, chain) in racks.iter_mut().zip(&cfg.chains) {
                        rack.prepare(chain);
                    }
                }
                Command::Listen(key, i, src) => {
                    inputs.insert(key, (i, src));
                }
                Command::Play(key, dest) => {
                    outputs.insert(key, (dest, vec![0.; cfg.chains.len()]));
                }
                Command::Remove(key) => {
                    #[cfg(target_os = "macos")]
                    echo.remove(&key);
                    inputs.remove(&key);
                    outputs.remove(&key);
                }
            }
        }
        if inputs.is_empty() || outputs.is_empty() {
            thread::sleep(Duration::from_millis(10));
            next = Instant::now();
            continue;
        }
        tracks.fill(SILENT);
        #[cfg(target_os = "macos")]
        echo.read_speaker();
        for (key, (i, src)) in &mut inputs {
            if *i >= tracks.len() {
                continue;
            }
            let gain = if let Some(app) = key
                .strip_prefix("a:")
                .and_then(|v| v.split_once(':'))
                .map(|(_, id)| id)
            {
                if cfg.muted.contains(app) {
                    0.
                } else {
                    *cfg.volumes.get(app).unwrap_or(&100) as f32 / 100.
                }
            } else {
                1.
            };
            while src.slots() > N * 4 {
                let _ = src.pop();
            }
            #[cfg(target_os = "macos")]
            if let Some(mic) = cfg.microphone(*i)
                && echo.filter(key, mic.echo_cancellation, src, &mut tracks[*i])
            {
                continue;
            }
            for f in &mut tracks[*i] {
                if let Ok([l, r]) = src.pop() {
                    f[0] += l * gain;
                    f[1] += r * gain;
                }
            }
        }
        for (n, (i, _)) in cfg.mic_tracks().enumerate() {
            let meter = tracks.len() + n;
            levels[meter] = levels[meter].max(level(&tracks[i]));
        }
        for i in 1..tracks.len() {
            racks[i].run(&mut tracks[i], &cfg.chains[i]);
            levels[i] = level(&tracks[i]).max(levels[i]);
        }
        for (key, (dest, previous)) in &mut outputs {
            let destination = match key.as_str() {
                "stream" => Destination::Stream,
                "virtual" => Destination::Microphone,
                _ => match key.parse::<usize>() {
                    Ok(i) if i < cfg.outputs.len() => Destination::Monitor(i),
                    _ => continue,
                },
            };
            previous.resize(tracks.len(), 0.);
            let out = dsp::mix(destination, &cfg, &tracks, previous);
            if key == "0" {
                levels[0] = levels[0].max(level(&out));
            }
            for f in out {
                #[cfg(target_os = "macos")]
                let f = if destination == Destination::Monitor(0) {
                    f.map(|s| s * system_gain)
                } else {
                    f
                };
                let _ = dest.push(f);
            }
        }
        tick += 1;
        if tick == 6 {
            let _ = meter.rewind().and_then(|_| meter.write_all(&levels));
            levels.fill(0);
            tick = 0;
        }
        next += Duration::from_millis(10);
        let now = Instant::now();
        if next > now {
            thread::sleep(next - now)
        } else {
            next = now;
        }
    }
}
fn level(b: &dsp::Block) -> u8 {
    (b.iter().flatten().fold(0f32, |v, s| v.max(s.abs())).sqrt() * 100.).min(100.) as u8
}

enum Handle {
    Device(Endpoint),
    App(platform::Capture),
}
impl Handle {
    fn failed(&self) -> bool {
        match self {
            Self::Device(d) => d.failed(),
            Self::App(c) => c.failed(),
        }
    }
}
#[derive(Clone, PartialEq, Debug)]
enum Route {
    Output(String),
    Input(String, usize),
    #[cfg(target_os = "macos")]
    Playback(Channel, usize, Vec<u32>),
    App(u32, usize),
}
impl Route {
    fn connect(&self, key: &str, tx: &Sender<Command>) -> Result<Handle, String> {
        let (handle, message) = match self {
            Self::Output(id) => {
                let (p, r) = rtrb::RingBuffer::new(8192);
                #[cfg(target_os = "macos")]
                let (output, reference) = {
                    let (writer, reader) =
                        if key.parse::<usize>().is_ok() && platform::built_in_audio(id, false) {
                            let (writer, reader) = audio::pipe();
                            (Some(writer), Some(reader))
                        } else {
                            (None, None)
                        };
                    (audio::output(id, r, writer)?, reader)
                };
                #[cfg(target_os = "macos")]
                if let Some(reference) = reference {
                    tx.send(Command::Speaker(key.into(), reference))
                        .map_err(|e| e.to_string())?;
                }
                #[cfg(not(target_os = "macos"))]
                let output = audio::output(id, r)?;
                (Handle::Device(output), Command::Play(key.into(), p))
            }
            Self::Input(id, i) => {
                let (w, r) = audio::pipe();
                let input = audio::input(id, w)?;
                #[cfg(target_os = "macos")]
                if key.starts_with("mic:") && platform::built_in_audio(id, true) {
                    tx.send(Command::BuiltInMic(key.into()))
                        .map_err(|e| e.to_string())?;
                }
                (Handle::Device(input), Command::Listen(key.into(), *i, r))
            }
            #[cfg(target_os = "macos")]
            Self::Playback(channel, i, excluded) => {
                let (mut w, r) = audio::pipe();
                let stream = platform::capture_output(
                    *channel,
                    excluded,
                    Box::new(move |s, rate| w.push(s, rate)),
                )?;
                (Handle::App(stream), Command::Listen(key.into(), *i, r))
            }
            Self::App(pid, i) => {
                let (mut w, r) = audio::pipe();
                let stream = platform::capture(*pid, Box::new(move |s, rate| w.push(s, rate)))?;
                (Handle::App(stream), Command::Listen(key.into(), *i, r))
            }
        };
        tx.send(message).map_err(|e| e.to_string())?;
        Ok(handle)
    }
}

impl Config {
    pub fn voice_destination(&self, i: usize, active: &BTreeSet<String>) -> bool {
        !self.mute_all_mics
            && self.microphone(i).is_some_and(|m| !m.muted && m.level > 0)
            && active.iter().any(|key| {
                let bus = match key.as_str() {
                    "virtual" => &self.virtual_bus,
                    "stream" => &self.stream,
                    _ => {
                        let Some(bus) = key.parse::<usize>().ok().and_then(|i| self.outputs.get(i))
                        else {
                            return false;
                        };
                        bus
                    }
                };
                bus.sends_voice(i)
            })
    }
}

fn mic_key(i: usize, id: &str) -> String {
    if i == 5 {
        format!("mic:{id}")
    } else {
        format!("mic:{i}:{id}")
    }
}

fn routes(cfg: &Config, status: &mut Status, list: &[Source]) -> BTreeMap<String, Route> {
    let mut routes = BTreeMap::new();
    if !cfg.running {
        return routes;
    }
    let mut used = BTreeSet::new();
    for (key, bus) in cfg
        .outputs
        .iter()
        .enumerate()
        .map(|(i, b)| (i.to_string(), b))
        .chain([("stream".into(), &cfg.stream)])
        .chain([("virtual".into(), &cfg.virtual_bus)])
        .filter(|(_, bus)| bus.connected())
    {
        let send = match key.as_str() {
            "stream" => Some(Channel::Stream),
            "virtual" => Some(Channel::Microphone),
            _ => None,
        };
        if let Some(ch) = send.filter(|ch| bus.device == ch.name()) {
            if let Some(id) = status.channels.send(ch) {
                routes.insert(key, Route::Output(id.into()));
            } else if !status.native_devices() && !status.channels.0.contains_key(&ch) {
                if ch == Channel::Stream {
                    status
                        .errors
                        .push(crate::t("请在输出与混音中给直播分配 VB-CABLE 线路").into());
                }
            } else if ch == Channel::Stream || cfg.mic_tracks().any(|(_, m)| !m.devices.is_empty())
            {
                status.errors.push(format!(
                    "{} · {}",
                    status.send_label(ch),
                    crate::t("设备离线")
                ));
            }
            continue;
        }
        let id = if bus.device == "default" {
            status.default_device.clone()
        } else {
            bus.device.clone()
        };
        if id.is_empty() {
            continue;
        }
        #[cfg(target_os = "linux")]
        if id.starts_with("zankyo_") || id == "auto_null" || id.starts_with('@') {
            status
                .errors
                .push(format!("{id} · {}", crate::t("设备离线")));
            continue;
        }
        if status.channels.reserved(&id) {
            status
                .errors
                .push(crate::t("请将主控输出设为耳机或音箱").into());
            continue;
        }
        if key == "virtual"
            && cfg!(target_os = "macos")
            && status.native_devices()
            && !status.inputs.iter().any(|(k, _)| *k == id)
        {
            continue;
        }
        if !used.insert(id.clone()) {
            continue;
        }
        routes.insert(key, Route::Output(id));
    }
    if routes.is_empty() {
        status.errors.push("No active output".into());
        return routes;
    }
    for (i, mic) in cfg.mic_tracks() {
        if cfg.mute_all_mics || mic.muted || mic.level == 0 {
            continue;
        }
        for id in &mic.devices {
            #[cfg(any(windows, test))]
            if used
                .iter()
                .any(|output| status.cables.feeds_back(output, id))
            {
                status.errors.push("Loopback input blocked".into());
                continue;
            }
            #[cfg(target_os = "linux")]
            if id.starts_with("zankyo_") || id.ends_with(".monitor") || id.starts_with('@') {
                status.errors.push("Loopback input blocked".into());
                continue;
            }
            if status.channels.reserved(id)
                || cfg.virtual_bus.connected() && id == &cfg.virtual_bus.device
                || cfg.stream.connected() && id == &cfg.stream.device
                || used.contains(id)
                    && status.inputs.iter().any(|(input, name)| {
                        input == id
                            && ["blackhole", "loopback", "virtual cable"]
                                .iter()
                                .any(|token| name.to_lowercase().contains(token))
                    })
            {
                status.errors.push("Loopback input blocked".into());
                continue;
            }
            routes.insert(mic_key(i, id), Route::Input(id.clone(), i));
        }
    }
    for a in list {
        if a.channels.is_empty()
            && let Some(i) = cfg.apps.get(&a.id)
            && cfg.microphone(*i).is_none()
            && (1..cfg.chains.len()).contains(i)
        {
            let key = format!("a:{}:{}", a.pid, a.id);
            routes.insert(key, Route::App(a.pid, *i));
        }
    }
    #[cfg(target_os = "macos")]
    let use_inputs = status.mic_authorized && {
        let keys = routes.keys().cloned().collect();
        routes
            .values()
            .any(|r| matches!(r, Route::Input(_, i) if cfg.voice_destination(*i, &keys)))
    };
    for (i, ch) in cfg.playback() {
        let Some(pair) = status.channels.0.get(&ch) else {
            continue;
        };
        if pair.playback.is_empty() || pair.recording.is_empty() {
            continue;
        }
        let route = Route::Input(pair.recording.clone(), i);
        #[cfg(target_os = "macos")]
        let route = if use_inputs {
            route
        } else {
            let excluded = routes
                .values()
                .filter_map(|route| match route {
                    Route::App(pid, _) if ch == Channel::Global => Some(*pid),
                    _ => None,
                })
                .collect();
            Route::Playback(ch, i, excluded)
        };
        routes.insert(format!("channel:{i}"), route);
    }
    routes
}

pub fn lock(path: &Path) -> io::Result<File> {
    let f = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    f.try_lock().map_err(io::Error::from)?;
    Ok(f)
}
#[cfg(target_os = "macos")]
fn takeover(path: &Path, cfg: &Config, status: &Status) -> Result<(), String> {
    let recovery = path.with_file_name("restore.json");
    let saved = fs::read(&recovery)
        .ok()
        .and_then(|v| serde_json::from_slice::<(String, String)>(&v).ok());
    let target = if cfg.takeover && status.active.contains("virtual") {
        let device = &cfg.virtual_bus.device;
        if device == Channel::Microphone.name() {
            Some(Channel::Microphone.uid())
        } else {
            status
                .inputs
                .iter()
                .find(|(id, _)| id == device)
                .and_then(|(id, _)| id.parse::<cpal::DeviceId>().ok())
                .map(|id| id.1)
        }
    } else {
        None
    };
    if target.is_none() && saved.is_none() {
        return Ok(());
    }
    let now = platform::default_input()?;
    if let Some((old, managed)) = saved {
        if target.as_ref() == Some(&managed) {
            return Ok(());
        }
        if now == managed {
            platform::set_default_input(&old)?;
        }
        fs::remove_file(recovery).map_err(|e| e.to_string())?;
    } else if let Some(uid) = target
        && uid != now
    {
        save(&recovery, &(now, uid.clone())).map_err(|e| e.to_string())?;
        if let Err(e) = platform::set_default_input(&uid) {
            let _ = fs::remove_file(recovery);
            return Err(e);
        }
    }
    Ok(())
}
#[cfg(windows)]
type Quiet = platform::MutedSessions;
#[cfg(not(windows))]
type Quiet = platform::Capture;
fn quiet_targets(cfg: &Config, list: &[Source]) -> BTreeSet<u32> {
    if !cfg.running || !cfg.fallback_silent {
        return BTreeSet::new();
    }
    list.iter()
        .filter(|app| {
            app.channels.is_empty()
                && (cfg!(target_os = "linux") || app.pid != std::process::id())
                && cfg.apps.contains_key(&app.id)
        })
        .map(|app| app.pid)
        .collect()
}
fn silence(active: &mut BTreeMap<u32, Quiet>, cfg: &Config, list: &[Source]) {
    let targets = quiet_targets(cfg, list);
    active.retain(|pid, _| targets.contains(pid));
    for pid in targets {
        if let std::collections::btree_map::Entry::Vacant(slot) = active.entry(pid) {
            #[cfg(windows)]
            let mute = platform::MutedSessions::claim(pid).map_err(|e| e.to_string());
            #[cfg(not(windows))]
            let mute = platform::capture(pid, Box::new(|_, _| {}));
            match mute {
                Ok(handle) => {
                    slot.insert(handle);
                }
                Err(e) => log::warn!("fallback mute pid={pid}: {e}"),
            }
        }
    }
}
fn release(current: &mut BTreeMap<String, (Route, Handle)>, tx: &Sender<Command>) {
    for key in current.keys() {
        let _ = tx.send(Command::Remove(key.clone()));
    }
    current.clear();
}
pub fn run(path: &Path) -> io::Result<()> {
    let dir = path.parent().unwrap();
    let Ok(_guard) = lock(&dir.join("engine.lock")) else {
        return Ok(());
    };
    #[cfg(windows)]
    let _com = platform::Apartment::enter().map_err(io::Error::other)?;
    let mut defaults = [
        crate::global::DefaultOutput::open(dir)?,
        #[cfg(windows)]
        crate::global::DefaultOutput::multimedia(dir)?,
    ];
    let meter = File::create(dir.join("levels"))?;
    let (tx, rx) = mpsc::channel();
    let worker = thread::Builder::new()
        .name("mix".into())
        .stack_size(4 * 1024 * 1024)
        .spawn(move || render(rx, meter))?;
    let mut current = BTreeMap::<String, (Route, Handle)>::new();
    let mut cfg = Config::default();
    let mut last = None;
    let mut base = Status::default();
    let mut list = vec![];
    let mut poll = Instant::now();
    let mut prev = None;
    let mut quiet = BTreeMap::new();
    let mut configured = false;
    let mut offline = None;
    #[cfg(target_os = "macos")]
    let mut asked = false;
    #[cfg(target_os = "macos")]
    let (mut volume, mut gain) = (None, 1.);
    while !worker.is_finished() {
        let now = Instant::now();
        let stamp = fs::metadata(path).and_then(|m| m.modified()).ok();
        let refresh = now >= poll;
        if refresh || last != stamp {
            #[cfg(any(windows, target_os = "linux"))]
            let mut refresh = refresh;
            let no_ui = lock(&dir.join("ui.lock")).is_ok();
            let changed = last != stamp || offline != Some(no_ui);
            if changed {
                let new = match crate::load(path) {
                    Ok(c) => c,
                    Err(e) => {
                        log::error!("mixer.json: {e}");
                        break;
                    }
                };
                log::debug!(
                    "config running={} inputs={} outputs={} stream={} channels={}",
                    new.running,
                    new.mic_tracks()
                        .map(|(_, m)| m.devices.len())
                        .sum::<usize>(),
                    new.outputs.len(),
                    new.stream.connected(),
                    new.chains.len()
                );
                #[cfg(windows)]
                {
                    refresh |= new.cables != cfg.cables;
                }
                #[cfg(target_os = "linux")]
                {
                    refresh |= new.running != cfg.running
                        || new.system_tracks != cfg.system_tracks
                        || new.custom != cfg.custom
                        || new.stream.enabled != cfg.stream.enabled;
                }
                cfg = new;
                crate::lang::select(&cfg.language);
                last = stamp;
                offline = Some(no_ui);
            }
            if refresh {
                (base, list) = Status::read(&cfg, !no_ui && cfg.running);
                poll = now + Duration::from_millis(1200);
            }
            let mut state = base.clone();
            #[cfg(target_os = "macos")]
            if !no_ui
                && (refresh || changed)
                && let Err(e) = platform::sync_devices(&cfg)
            {
                state.errors.push(e);
            }
            defaults[0].resolve_monitor(&mut state);
            let desired = if no_ui {
                BTreeMap::new()
            } else {
                routes(&cfg, &mut state, &list)
            };
            let mut fallback = no_ui || cfg.running && !desired.contains_key("0");
            if !fallback && cfg.running {
                if !configured || changed {
                    let _ = tx.send(Command::Config(Box::new(cfg.clone())));
                }
                configured = true;
            } else if configured {
                let _ = tx.send(Command::Config(Box::default()));
                configured = false;
            }
            #[cfg(target_os = "linux")]
            if (fallback || !cfg.running)
                && let Err(e) = defaults[0].release()
            {
                state.errors.push(e);
            }
            current.retain(|key, (r, h)| {
                let failed = h.failed();
                if !fallback && desired.get(key) == Some(r) && !failed {
                    return true;
                }
                if failed {
                    log::warn!("disconnected {key} {r:?}");
                } else {
                    log::debug!("removed {key} {r:?}");
                }
                let _ = tx.send(Command::Remove(key.clone()));
                false
            });
            #[derive(PartialEq)]
            enum Stage {
                Global,
                Outputs,
                Sources,
            }
            for stage in [Stage::Global, Stage::Outputs, Stage::Sources] {
                if fallback {
                    break;
                }
                if !cfg.running {
                    quiet.clear();
                    break;
                }
                if stage == Stage::Outputs
                    && state.active.contains("channel:0")
                    && let Some(Route::Output(id)) = desired.get("0")
                    && state.outputs.iter().any(|(key, _)| key == id)
                {
                    for default in &mut defaults {
                        let switch = default.sync(&state, |_previous| {
                            #[cfg(target_os = "macos")]
                            current.retain(|key, (route, _)| {
                                // CPAL opens the current default as a following AudioUnit.
                                if matches!(route, Route::Output(device) if device == _previous) {
                                    let _ = tx.send(Command::Remove(key.clone()));
                                    return false;
                                }
                                true
                            });
                        });
                        if let Err(e) = switch {
                            state
                                .errors
                                .push(format!("{} · {e}", crate::t("未能切换系统默认输出")));
                        }
                    }
                    base.default_device = audio::default_output().unwrap_or_default();
                    state.default_device.clone_from(&base.default_device);
                    defaults[0].resolve_monitor(&mut state);
                }
                let output = stage == Stage::Outputs;
                if stage == Stage::Sources && !state.active.contains("0") {
                    fallback = true;
                    break;
                }
                if stage == Stage::Sources {
                    quiet.clear();
                }
                #[cfg(target_os = "macos")]
                if stage == Stage::Sources && !asked && desired.values().any(|r| matches!(r, Route::Input(_, i) if cfg.voice_destination(*i, &state.active))) {
                    asked = true;
                    if !platform::mic_authorized() {
                        thread::spawn(platform::request_mic);
                    }
                }
                for (key, route) in &desired {
                    if (key == "channel:0") != (stage == Stage::Global)
                        || matches!(route, Route::Output(_)) != output
                    {
                        continue;
                    }
                    if matches!(route, Route::Input(_, i) if cfg.microphone(*i).is_some() && !cfg.voice_destination(*i, &state.active))
                    {
                        if current.remove(key).is_some() {
                            let _ = tx.send(Command::Remove(key.clone()));
                            log::info!("released idle microphone");
                        }
                        continue;
                    }
                    #[cfg(target_os = "macos")]
                    if matches!(route, Route::Input(..)) && !state.mic_authorized {
                        let error = crate::t("麦克风权限未开启，请在隐私设置中允许").to_string();
                        if !state.errors.contains(&error) {
                            state.errors.push(error);
                        }
                        continue;
                    }
                    if matches!(route, Route::App(..))
                        && !state.active.iter().any(|k| k.parse::<usize>().is_ok())
                    {
                        continue;
                    }
                    if !current.contains_key(key) {
                        match route.connect(key, &tx) {
                            Ok(h) => {
                                log::info!("connected {key} {route:?}");
                                current.insert(key.clone(), (route.clone(), h));
                            }
                            Err(e) => {
                                log::error!("connect {key} {route:?}: {e}");
                                state.errors.push(format!("{key} · {e}"));
                                continue;
                            }
                        }
                    }
                    if output {
                        state.playing = true
                    }
                    state.active.insert(key.clone());
                }
            }
            if fallback {
                if changed || prev.as_ref().is_some_and(|s: &Status| s.playing) {
                    log::info!(
                        "fallback ui_offline={no_ui} silence={}",
                        cfg.fallback_silent
                    );
                }
                release(&mut current, &tx);
                state.playing = false;
                state.active.clear();
                silence(&mut quiet, &cfg, &list);
            }
            if !state.active.contains("channel:0") || !state.active.contains("0") {
                for default in &mut defaults {
                    if let Err(e) = default.release() {
                        state
                            .errors
                            .push(format!("{} · {e}", crate::t("未能切换系统默认输出")));
                    }
                }
                if state.global_default {
                    base.default_device = audio::default_output().unwrap_or_default();
                    state.default_device.clone_from(&base.default_device);
                    state.global_default = false;
                }
            }
            #[cfg(target_os = "macos")]
            if let Err(e) = takeover(path, &cfg, &state) {
                state.errors.push(e);
            }
            #[cfg(target_os = "macos")]
            {
                volume = if state.active.contains("channel:0")
                    && base.channels.playback(&base.default_device) == Some(Channel::Global)
                {
                    platform::MonitorVolume::discover()
                } else {
                    None
                };
            }
            if prev.as_ref() != Some(&state) {
                log::debug!(
                    "scan apps={} inputs={} outputs={} active={:?} playing={}",
                    state.apps.len(),
                    state.inputs.len(),
                    state.outputs.len(),
                    state.active,
                    state.playing
                );
                for err in &state.errors {
                    if !err.contains(" · ") {
                        log::error!("{err}");
                    }
                }
                save(&dir.join("status.json"), &state)?;
                prev = Some(state);
            }
            if no_ui && (!cfg.running || !cfg.fallback_silent || cfg.apps.is_empty()) {
                break;
            }
        }
        #[cfg(target_os = "macos")]
        {
            let next = volume
                .as_ref()
                .and_then(platform::MonitorVolume::gain)
                .unwrap_or(1.);
            if gain != next {
                gain = next;
                let _ = tx.send(Command::SystemGain(gain));
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    #[cfg(target_os = "macos")]
    if let Err(e) = takeover(path, &cfg, &Status::default()) {
        log::error!("restore input: {e}");
    }
    drop(current);
    drop(tx);
    worker
        .join()
        .map_err(|_| io::Error::other("mixer thread panicked"))?;
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/engine.rs"]
mod tests;
