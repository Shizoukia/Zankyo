use crate::{Config, channels::Pair, engine::Status};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum Cable {
    Standard,
    HiFi,
    A,
    B,
    C,
    D,
}

impl Cable {
    pub fn name(self) -> &'static str {
        match self {
            Self::Standard => "CABLE",
            Self::HiFi => "Hi-Fi Cable",
            Self::A => "CABLE-A",
            Self::B => "CABLE-B",
            Self::C => "CABLE-C",
            Self::D => "CABLE-D",
        }
    }

    #[cfg(not(target_os = "linux"))]
    pub fn identify(label: &str) -> Option<Self> {
        let name = label.trim().to_ascii_lowercase();
        let driver = name
            .rsplit_once('(')
            .and_then(|(_, s)| s.strip_suffix(')'))
            .unwrap_or(&name);
        match driver {
            "vb-audio virtual cable" => Some(Self::Standard),
            "vb-audio hi-fi cable" | "vb-audio hifi cable" => Some(Self::HiFi),
            "vb-audio cable a" | "vb-audio virtual cable a" => Some(Self::A),
            "vb-audio cable b" | "vb-audio virtual cable b" => Some(Self::B),
            "vb-audio cable c" | "vb-audio virtual cable c" => Some(Self::C),
            "vb-audio cable d" | "vb-audio virtual cable d" => Some(Self::D),
            _ => None,
        }
    }
}

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cables(pub BTreeMap<Cable, Pair>);

impl Cables {
    #[cfg(not(target_os = "linux"))]
    pub fn observe(&mut self, id: &str, info: &cpal::DeviceDescription) -> bool {
        let Some(cable) = info
            .driver()
            .into_iter()
            .chain(info.extended().iter().map(String::as_str))
            .chain([info.name()])
            .find_map(Cable::identify)
        else {
            return false;
        };
        let pair = self.0.entry(cable).or_default();
        if info.supports_input() {
            pair.recording = id.into();
        } else if info.supports_output() && !info.name().to_ascii_lowercase().contains("16ch") {
            pair.playback = id.into();
        }
        true
    }

    pub fn ready(&self, cable: Cable) -> bool {
        self.0
            .get(&cable)
            .is_some_and(|p| !p.playback.is_empty() && !p.recording.is_empty())
    }

    pub fn feeds_back(&self, output: &str, input: &str) -> bool {
        self.0
            .values()
            .any(|p| p.playback == output && p.recording == input)
    }
}

#[cfg(any(windows, test))]
pub fn rename_pair(
    pair: &Pair,
    label: &str,
    read: impl Fn(&str, bool) -> Result<String, String>,
    write: impl Fn(&str, &str) -> Result<(), String>,
) -> Result<(), String> {
    let name = label.trim();
    if name.is_empty()
        || name.encode_utf16().count() > 64
        || name.chars().any(char::is_control)
        || name.to_ascii_lowercase().contains("16ch")
    {
        return Err(crate::t("名称需为 1 到 64 个字符，不能含控制字符或 16ch").into());
    }
    let endpoints = [
        (pair.playback.as_str(), false),
        (pair.recording.as_str(), true),
    ];
    if pair.playback == pair.recording || endpoints.iter().any(|(id, _)| id.is_empty()) {
        return Err(crate::t("设备离线").into());
    }
    let previous = [read(&pair.playback, false)?, read(&pair.recording, true)?];
    let mut changed = Vec::new();
    let update = (|| {
        for (i, (id, input)) in endpoints.iter().copied().enumerate() {
            if previous[i] == name {
                continue;
            }
            write(id, name)?;
            changed.push(i);
            if read(id, input)? != name {
                return Err(crate::t("Windows 未返回新名称").to_string());
            }
        }
        Ok(())
    })();
    if let Err(mut error) = update {
        for i in changed.into_iter().rev() {
            let (id, input) = endpoints[i];
            if write(id, &previous[i]).is_err() || read(id, input).as_ref() != Ok(&previous[i]) {
                error.push_str(crate::t("，部分名称未能恢复，请检查系统声音设置"));
            }
        }
        return Err(error);
    }
    Ok(())
}

impl Status {
    pub fn bind_cables(&mut self, cfg: &Config) {
        self.cable_mode = self.channels.0.is_empty();
        if !self.cable_mode {
            return;
        }
        for (&cable, &channel) in &cfg.cables {
            if self.cables.ready(cable) {
                self.channels
                    .0
                    .insert(channel, self.cables.0[&cable].clone());
            }
        }
        self.inputs.retain(|(id, _)| !self.channels.reserved(id));
        self.outputs.retain(|(id, _)| !self.channels.reserved(id));
    }
}

#[cfg(test)]
#[path = "../tests/unit/cable.rs"]
mod tests;
