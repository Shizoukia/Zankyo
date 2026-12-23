use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub struct Source {
    pub id: String,
    pub name: String,
    pub pid: u32,
    pub channels: BTreeSet<Channel>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum Channel {
    Global,
    Game,
    Chat,
    Media,
    Aux,
    Microphone,
    Stream,
    Custom01,
    Custom02,
    Custom03,
    Custom04,
    Custom05,
    Custom06,
    Custom07,
    Custom08,
    Custom09,
    Custom10,
    Custom11,
    Custom12,
    Custom13,
    Custom14,
    Custom15,
    Custom16,
}

impl Channel {
    pub const PLAYBACK: [Self; 5] = [Self::Global, Self::Game, Self::Chat, Self::Media, Self::Aux];
    pub const SENDS: [Self; 2] = [Self::Microphone, Self::Stream];

    pub const CUSTOM: [Self; 16] = [
        Self::Custom01,
        Self::Custom02,
        Self::Custom03,
        Self::Custom04,
        Self::Custom05,
        Self::Custom06,
        Self::Custom07,
        Self::Custom08,
        Self::Custom09,
        Self::Custom10,
        Self::Custom11,
        Self::Custom12,
        Self::Custom13,
        Self::Custom14,
        Self::Custom15,
        Self::Custom16,
    ];

    pub fn all() -> impl Iterator<Item = Self> {
        Self::PLAYBACK
            .into_iter()
            .chain(Self::SENDS)
            .chain(Self::CUSTOM)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Global => "Zankyo - Global",
            Self::Game => "Zankyo - Game",
            Self::Chat => "Zankyo - Chat",
            Self::Media => "Zankyo - Media",
            Self::Aux => "Zankyo - Aux",
            Self::Microphone => "Zankyo - Microphone",
            Self::Stream => "Zankyo - Stream",
            Self::Custom01 => "Zankyo - Custom01",
            Self::Custom02 => "Zankyo - Custom02",
            Self::Custom03 => "Zankyo - Custom03",
            Self::Custom04 => "Zankyo - Custom04",
            Self::Custom05 => "Zankyo - Custom05",
            Self::Custom06 => "Zankyo - Custom06",
            Self::Custom07 => "Zankyo - Custom07",
            Self::Custom08 => "Zankyo - Custom08",
            Self::Custom09 => "Zankyo - Custom09",
            Self::Custom10 => "Zankyo - Custom10",
            Self::Custom11 => "Zankyo - Custom11",
            Self::Custom12 => "Zankyo - Custom12",
            Self::Custom13 => "Zankyo - Custom13",
            Self::Custom14 => "Zankyo - Custom14",
            Self::Custom15 => "Zankyo - Custom15",
            Self::Custom16 => "Zankyo - Custom16",
        }
    }

    #[cfg(target_os = "macos")]
    pub fn uid(self) -> String {
        format!("dev.shizoukia.zankyo.{self:?}")
    }
}

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pair {
    pub playback: String,
    pub recording: String,
}

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Channels(pub BTreeMap<Channel, Pair>);

impl Channels {
    pub fn playback(&self, id: &str) -> Option<Channel> {
        self.0
            .iter()
            .find_map(|(&channel, pair)| (!id.is_empty() && pair.playback == id).then_some(channel))
    }

    pub fn reserved(&self, id: &str) -> bool {
        !id.is_empty()
            && self
                .0
                .values()
                .any(|p| id == p.recording || id == p.playback)
    }

    pub fn send(&self, channel: Channel) -> Option<&str> {
        let pair = self.0.get(&channel)?;
        (!pair.playback.is_empty()
            && (!pair.recording.is_empty()
                || cfg!(target_os = "macos") && channel == Channel::Stream))
            .then_some(&pair.playback)
    }

    #[cfg(target_os = "macos")]
    pub fn scan() -> Self {
        let mut channels = Self::default();
        for ch in Channel::all() {
            let uid = ch.uid();
            let bridge = format!("{uid}.bridge");
            let mut pair = Pair::default();
            for (id, input) in [
                (uid, Channel::SENDS.contains(&ch)),
                (bridge, !Channel::SENDS.contains(&ch)),
            ] {
                if crate::platform::lookup(&id).is_some() {
                    let endpoint = cpal::DeviceId(cpal::HostId::CoreAudio, id).to_string();
                    if input {
                        pair.recording = endpoint;
                    } else {
                        pair.playback = endpoint;
                    }
                }
            }
            if pair != Pair::default() {
                channels.0.insert(ch, pair);
            }
        }
        channels
    }

    #[cfg(windows)]
    pub fn register(&mut self, id: &str, info: &cpal::DeviceDescription) -> bool {
        let Some(ch) = Channel::all().find(|ch| {
            std::iter::once(info.name())
                .chain(info.driver())
                .chain(info.extended().iter().map(String::as_str))
                .any(|name| name == ch.name() || name.contains(&format!("({})", ch.name())))
        }) else {
            return false;
        };
        let pair = self.0.entry(ch).or_default();
        if info.supports_input() {
            pair.recording = id.into();
        } else if info.supports_output() {
            pair.playback = id.into();
        }
        true
    }
}
