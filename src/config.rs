use crate::{
    Channel, FULL, NAV,
    balance::{self, Balance},
    t,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) const FX: [&str; 6] = ["AI 降噪", "噪声门", "均衡器", "压缩器", "限幅器", "增益"];
pub(crate) const PRESETS: [(&str, &[usize]); 4] = [
    ("原声", &[]),
    ("清晰通话", &[0, 3, 4]),
    ("控制突发大声", &[4, 0]),
    ("对白增强", &[2, 3]),
];

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Effect {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) plugin: Option<PathBuf>,
    pub(crate) kind: usize,
    pub(crate) enabled: bool,
    pub(crate) amount: u8,
}
impl Effect {
    fn valid(&self) -> bool {
        if let Some(p) = &self.plugin {
            self.kind == FX.len()
                && p.extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("vst3"))
        } else {
            self.kind < FX.len()
        }
    }
}
pub(crate) type Chain = Vec<Effect>;
pub(crate) fn preset(i: usize) -> Chain {
    PRESETS[i]
        .1
        .iter()
        .map(|&kind| Effect {
            plugin: None,
            kind,
            enabled: true,
            amount: 50,
        })
        .collect()
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Bus {
    pub(crate) enabled: bool,
    #[serde(default)]
    pub(crate) device: String,
    pub(crate) name: String,
    pub(crate) level: Vec<u8>,
    pub(crate) mute: Vec<bool>,
}
impl Bus {
    pub(crate) fn connected(&self) -> bool {
        self.enabled && !self.device.is_empty()
    }
    pub(crate) fn sends_voice(&self, i: usize) -> bool {
        self.connected() && !self.mute[0] && !self.mute[i] && self.level[0] > 0 && self.level[i] > 0
    }
    fn new(name: &str) -> Self {
        Self {
            enabled: false,
            name: name.into(),
            device: String::new(),
            level: vec![100; 6],
            mute: vec![false, false, false, false, false, true],
        }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Microphone {
    #[serde(rename = "mics")]
    pub devices: BTreeSet<String>,
    #[serde(rename = "mic_level")]
    pub level: u8,
    #[serde(rename = "mic_muted")]
    pub muted: bool,
    #[cfg(target_os = "macos")]
    pub echo_cancellation: bool,
}
impl Default for Microphone {
    fn default() -> Self {
        Self {
            devices: BTreeSet::new(),
            level: 100,
            muted: false,
            #[cfg(target_os = "macos")]
            echo_cancellation: true,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Config {
    pub(crate) setup_done: bool,
    #[cfg(windows)]
    pub(crate) windows_notice_seen: bool,
    pub(crate) animate_start: bool,
    pub(crate) hide_app_icon: bool,
    pub(crate) vst_sources: BTreeSet<PathBuf>,
    pub(crate) fallback_silent: bool,
    pub(crate) accent: Option<u32>,
    pub(crate) mode: u8,
    pub(crate) running: bool,
    pub(crate) takeover: bool,
    #[serde(flatten)]
    pub(crate) mic: Microphone,
    pub(crate) microphones: BTreeMap<usize, Microphone>,
    pub(crate) mute_all_mics: bool,
    #[cfg(any(windows, test))]
    pub(crate) cables: BTreeMap<crate::cable::Cable, Channel>,
    pub(crate) shortcuts: [String; 6],
    pub(crate) virtual_bus: Bus,
    #[serde(default)]
    pub(crate) icons: BTreeMap<usize, String>,
    pub(crate) track_colors: BTreeMap<usize, u32>,
    pub(crate) balances: Vec<Balance>,
    pub(crate) language: String,
    pub(crate) volumes: BTreeMap<String, u8>,
    pub(crate) muted: BTreeSet<String>,
    pub(crate) scenes: BTreeMap<String, Scene>,
    pub(crate) order: Vec<usize>,
    pub(crate) collapsed: bool,
    pub(crate) sidebar_width: u16,
    pub(crate) outputs: Vec<Bus>,
    pub(crate) stream: Bus,
    pub(crate) chains: Vec<Chain>,
    #[serde(default)]
    pub(crate) custom: Vec<String>,
    pub(crate) system_tracks: BTreeMap<usize, Channel>,
    pub(crate) saved: BTreeMap<String, Chain>,
    pub(crate) apps: BTreeMap<String, usize>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            setup_done: true,
            #[cfg(windows)]
            windows_notice_seen: false,
            animate_start: true,
            hide_app_icon: false,
            vst_sources: BTreeSet::new(),
            fallback_silent: false,
            mode: 0,
            accent: None,
            running: false,
            takeover: false,
            mic: Microphone::default(),
            microphones: BTreeMap::new(),
            mute_all_mics: false,
            #[cfg(any(windows, test))]
            cables: BTreeMap::new(),
            shortcuts: Default::default(),
            virtual_bus: Bus {
                enabled: true,
                device: Channel::Microphone.name().into(),
                mute: vec![false, true, true, true, true, false],
                ..Bus::new("虚拟麦克风")
            },
            icons: Default::default(),
            track_colors: Default::default(),
            balances: vec![Balance {
                pair: [1, 2],
                balance: 0,
            }],
            language: String::new(),
            volumes: BTreeMap::new(),
            muted: BTreeSet::new(),
            scenes: BTreeMap::new(),
            order: vec![0, 1, 2, 3, 4, 5],
            collapsed: false,
            sidebar_width: FULL,
            outputs: vec![
                Bus {
                    enabled: true,
                    device: "default".into(),
                    ..Bus::new("输出 1")
                },
                Bus::new("输出 2"),
            ],
            stream: Bus {
                device: Channel::Stream.name().into(),
                ..Bus::new("Stream")
            },
            chains: vec![vec![]; 6],
            custom: vec![],
            system_tracks: BTreeMap::new(),
            saved: Default::default(),
            apps: Default::default(),
        }
    }
}
impl Config {
    pub(crate) fn move_card(&mut self, from: usize, to: usize) {
        if from == 0 || to == 0 {
            return;
        }
        let Some(a) = self.order.iter().position(|&i| i == from) else {
            return;
        };
        let Some(b) = self.order.iter().position(|&i| i == to) else {
            return;
        };
        if a < b {
            self.order[a..=b].rotate_left(1)
        } else {
            self.order[b..=a].rotate_right(1)
        }
    }
    pub(crate) fn add(&mut self, confirmed: bool) -> bool {
        let n = self.outputs.len() + 1;
        if n >= 3 && !confirmed {
            return false;
        }
        let mut b = Bus::new(&format!("输出 {n}"));
        b.level.resize(self.chains.len(), 100);
        b.mute.resize(self.chains.len(), false);
        for &i in self.microphones.keys() {
            b.mute[i] = true;
        }
        self.outputs.push(b);
        true
    }
    pub(crate) fn label(&self, i: usize) -> &str {
        for (j, (name, _)) in PRESETS.iter().enumerate() {
            if self.chains[i] == preset(j) {
                return name;
            }
        }
        self.saved
            .iter()
            .find(|(_, c)| **c == self.chains[i])
            .map_or("自定义", |(k, _)| k)
    }
}

fn unity_level() -> u8 {
    100
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Scene {
    #[cfg(any(windows, test))]
    #[serde(default)]
    cables: BTreeMap<crate::cable::Cable, Channel>,
    #[serde(default = "unity_level")]
    mic_level: u8,
    #[serde(default)]
    microphones: BTreeMap<usize, Microphone>,
    outputs: Vec<Bus>,
    stream: Bus,
    chains: Vec<Chain>,
    #[serde(default)]
    custom: Vec<String>,
    #[serde(default)]
    system_tracks: BTreeMap<usize, Channel>,
    apps: BTreeMap<String, usize>,
    #[serde(default)]
    icons: BTreeMap<usize, String>,
    #[serde(default)]
    track_colors: BTreeMap<usize, u32>,
    balances: Vec<Balance>,
    virtual_bus: Bus,
    mics: BTreeSet<String>,
    volumes: BTreeMap<String, u8>,
    muted: BTreeSet<String>,
}
impl Config {
    pub(crate) fn scene(&self) -> Scene {
        Scene {
            #[cfg(any(windows, test))]
            cables: self.cables.clone(),
            mic_level: self.mic.level,
            microphones: self.microphones.clone(),
            outputs: self.outputs.clone(),
            stream: self.stream.clone(),
            chains: self.chains.clone(),
            custom: self.custom.clone(),
            system_tracks: self.system_tracks.clone(),
            apps: self.apps.clone(),
            icons: self.icons.clone(),
            track_colors: self.track_colors.clone(),
            balances: self.balances.clone(),
            virtual_bus: self.virtual_bus.clone(),
            mics: self.mic.devices.clone(),
            volumes: self.volumes.clone(),
            muted: self.muted.clone(),
        }
    }
    pub(crate) fn apply(&mut self, s: Scene) {
        #[cfg(any(windows, test))]
        {
            self.cables = s.cables;
        }
        self.mic.level = s.mic_level;
        self.microphones = s.microphones;
        self.outputs = s.outputs;
        self.stream = s.stream;
        self.chains = s.chains;
        self.custom = s.custom;
        self.system_tracks = s.system_tracks;
        self.order.retain(|i| *i < self.chains.len());
        for i in 0..self.chains.len() {
            if !self.order.contains(&i) {
                self.order.push(i);
            }
        }
        self.apps = s.apps;
        self.icons = s.icons;
        self.track_colors = s.track_colors;
        self.balances = s.balances;
        self.virtual_bus = s.virtual_bus;
        self.mic.devices = s.mics;
        self.volumes = s.volumes;
        self.muted = s.muted;
    }
}
fn migrate_outputs(doc: &mut serde_json::Value) {
    let live = doc.get("live").and_then(|v| v.as_bool()).unwrap_or(false);
    if let Some(stream) = doc.get_mut("stream").filter(|v| v.is_object()) {
        if stream.get("enabled").is_none() {
            stream["enabled"] = live.into();
        }
        stream["device"] = Channel::Stream.name().into();
    }
    if let Some(bus) = doc.get_mut("virtual_bus").filter(|v| v.is_object())
        && bus.get("enabled").is_none()
    {
        bus["enabled"] = bus["device"].as_str().is_some_and(|s| !s.is_empty()).into();
    }
    if let Some(bus) = doc.get_mut("virtual_bus").filter(|v| v.is_object())
        && bus["device"].as_str().unwrap_or_default().is_empty()
    {
        bus["device"] = Channel::Microphone.name().into();
    }
    if let Some(outputs) = doc.get_mut("outputs").and_then(|v| v.as_array_mut()) {
        for (index, bus) in outputs.iter_mut().enumerate() {
            if bus.is_object() && bus.get("enabled").is_none() {
                bus["enabled"] =
                    (index == 0 || bus["device"].as_str().is_some_and(|s| !s.is_empty())).into();
            }
        }
    }
}
pub(crate) fn load(path: &Path) -> io::Result<Config> {
    let mut c: Config = if path.try_exists()? {
        let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
        if doc.get("balances").is_none() && doc["accent"].as_u64() == Some(0x53ccba) {
            doc["accent"] = serde_json::Value::Null;
        }
        balance::migrate(&mut doc);
        migrate_outputs(&mut doc);
        if let Some(scenes) = doc.get_mut("scenes").and_then(|s| s.as_object_mut()) {
            for scene in scenes.values_mut() {
                migrate_outputs(scene);
            }
        }
        serde_json::from_value(doc)?
    } else {
        Config::default()
    };
    let valid = |s: &Scene| {
        #[cfg(any(windows, test))]
        if s.cables.values().collect::<BTreeSet<_>>().len() != s.cables.len()
            || s.cables.values().any(|ch| {
                Channel::CUSTOM.contains(ch) && !s.system_tracks.values().any(|v| v == ch)
            })
        {
            return false;
        }
        s.outputs.len() >= 2
            && s.chains.len() == 6 + s.custom.len()
            && s.microphones
                .keys()
                .all(|i| (6..s.chains.len()).contains(i) && !s.system_tracks.contains_key(i))
            && s.system_tracks
                .iter()
                .all(|(i, ch)| (6..s.chains.len()).contains(i) && Channel::CUSTOM.contains(ch))
            && s.system_tracks.values().collect::<BTreeSet<_>>().len() == s.system_tracks.len()
            && s.outputs
                .iter()
                .chain([&s.stream, &s.virtual_bus])
                .all(|b| b.level.len() == s.chains.len() && b.mute.len() == s.chains.len())
            && balance::valid(&s.balances, s.chains.len())
            && s.chains.iter().flatten().all(|f| f.valid())
    };
    if !valid(&c.scene())
        || !c.scenes.values().all(valid)
        || c.saved.values().flatten().any(|f| !f.valid())
    {
        return Err(io::Error::other("Invalid mixer.json"));
    }
    let mut order = c.order.clone();
    order.sort();
    if !order.iter().copied().eq(0..c.chains.len()) {
        c.order = (0..c.chains.len()).collect();
    }
    if let Some(pos) = c.order.iter().position(|i| *i == 0) {
        c.order[..=pos].rotate_right(1);
    }
    c.apps.retain(|_, v| {
        *v != 5 && !c.microphones.contains_key(v) && (1..c.chains.len()).contains(v)
    });
    Ok(c)
}
pub(crate) fn save(path: &Path, c: &impl Serialize) -> io::Result<()> {
    let mut f = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer_pretty(&mut f, c)?;
    f.persist(path)?;
    Ok(())
}

impl Config {
    pub(crate) fn track_name(&self, i: usize) -> &str {
        if i < 6 {
            t(NAV[i].0)
        } else {
            let n = &self.custom[i - 6];
            if n.trim().is_empty() { t("输出") } else { n }
        }
    }
    pub(crate) fn microphone(&self, i: usize) -> Option<&Microphone> {
        if i == 5 {
            Some(&self.mic)
        } else {
            self.microphones.get(&i)
        }
    }
    pub(crate) fn microphone_mut(&mut self, i: usize) -> &mut Microphone {
        if i == 5 {
            &mut self.mic
        } else {
            self.microphones.get_mut(&i).expect("microphone track")
        }
    }
    pub(crate) fn mic_tracks(&self) -> impl Iterator<Item = (usize, &Microphone)> {
        std::iter::once((5, &self.mic)).chain(self.microphones.iter().map(|(&i, mic)| (i, mic)))
    }
    pub(crate) fn add_microphone(&mut self) -> usize {
        let i = self.add_track();
        let mut n = 2;
        while self.custom.contains(&format!("{} {n}", t("麦克风"))) {
            n += 1;
        }
        self.custom[i - 6] = format!("{} {n}", t("麦克风"));
        self.microphones.insert(i, Microphone::default());
        for b in self.outputs.iter_mut().chain([&mut self.stream]) {
            b.mute[i] = true;
        }
        self.virtual_bus.mute[i] = false;
        i
    }
    pub(crate) fn channel(&self, i: usize) -> Option<Channel> {
        Channel::PLAYBACK
            .get(i)
            .or_else(|| self.system_tracks.get(&i))
            .copied()
    }

    pub(crate) fn playback(&self) -> impl Iterator<Item = (usize, Channel)> + '_ {
        Channel::PLAYBACK
            .into_iter()
            .enumerate()
            .chain(self.system_tracks.iter().map(|(&i, &ch)| (i, ch)))
    }

    pub(crate) fn channel_name(&self, ch: Channel) -> String {
        #[cfg(not(windows))]
        if let Some((&i, _)) = self.system_tracks.iter().find(|(_, v)| **v == ch) {
            let name = self
                .track_name(i)
                .trim()
                .replace(['\r', '\n'], " ")
                .chars()
                .take(48)
                .collect::<String>();
            return format!("Zankyo - {name}");
        }
        ch.name().into()
    }

    #[cfg(any(not(windows), test))]
    pub(crate) fn free_channel(&self) -> Option<Channel> {
        Channel::CUSTOM
            .into_iter()
            .find(|ch| !self.system_tracks.values().any(|v| v == ch))
    }

    pub(crate) fn add_track(&mut self) -> usize {
        let id = self.chains.len();
        let mut n = self.custom.len() + 1;
        while self.custom.contains(&format!("{} {n}", t("自定义"))) {
            n += 1;
        }
        self.custom.push(format!("{} {n}", t("自定义")));
        self.chains.push(vec![]);
        self.order.push(id);
        for b in self.outputs.iter_mut().chain([&mut self.stream]) {
            b.level.push(100);
            b.mute.push(false);
        }
        self.virtual_bus.level.push(100);
        self.virtual_bus.mute.push(true);
        id
    }
    pub(crate) fn unlink_device(&mut self, id: usize) {
        let _device = self.system_tracks.remove(&id);
        #[cfg(any(windows, test))]
        if let Some(ch) = _device {
            self.cables.retain(|_, role| *role != ch);
        }
    }
    pub(crate) fn remove_track(&mut self, id: usize) {
        if id < 6 || id >= self.chains.len() {
            return;
        }
        self.chains.remove(id);
        self.unlink_device(id);
        self.custom.remove(id - 6);
        fn remove_entry<T>(map: &mut BTreeMap<usize, T>, id: usize) {
            map.remove(&id);
            for (k, v) in map.split_off(&id) {
                map.insert(k - 1, v);
            }
        }
        remove_entry(&mut self.microphones, id);
        remove_entry(&mut self.system_tracks, id);
        remove_entry(&mut self.icons, id);
        remove_entry(&mut self.track_colors, id);
        self.order.retain(|&v| v != id);
        for b in self
            .outputs
            .iter_mut()
            .chain([&mut self.stream, &mut self.virtual_bus])
        {
            b.level.remove(id);
            b.mute.remove(id);
        }
        self.apps.retain(|_, v| *v != id);
        self.balances.retain(|b| !b.pair.contains(&id));
        for v in self
            .apps
            .values_mut()
            .chain(self.order.iter_mut())
            .chain(self.balances.iter_mut().flat_map(|g| g.pair.iter_mut()))
        {
            if *v > id {
                *v -= 1;
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/config.rs"]
mod tests;
