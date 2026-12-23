mod graph;
mod pulse;
mod stream;

use crate::{Channel, Config, Source, channels::Pair, engine::Status};
use graph::{Graph, Module};
use pulse::{Pulse, Result};
pub use pulse::{default_output, set_default_output};
use std::{
    collections::BTreeMap,
    io,
    process::{Child, Command},
};
pub use stream::{Endpoint, input, output};

const SINK: &str = "module-null-sink";
const SOURCE: &str = "module-remap-source";
const OWNER: &str = "zankyo.owner=dev.shizoukia.zankyo";
const PRIVATE: &str = "zankyo_app_";

fn sink(ch: Channel) -> String {
    format!("zankyo_{ch:?}").to_ascii_lowercase()
}

fn properties(label: &str) -> String {
    let safe = label.replace(
        |c: char| c.is_control() || matches!(c, '"' | '\'' | '\\'),
        " ",
    );
    format!("'device.description=\"{safe}\" {OWNER} priority.session=1'")
}

fn sink_args(id: &str, label: &str) -> String {
    format!(
        "sink_name={id} rate=48000 channels=2 sink_properties={}",
        properties(label)
    )
}

fn desired(cfg: &Config) -> BTreeMap<String, String> {
    let mut devices = BTreeMap::new();
    for ch in cfg
        .playback()
        .map(|(_, ch)| ch)
        .chain([Channel::Microphone])
        .chain(cfg.stream.enabled.then_some(Channel::Stream))
    {
        let id = sink(ch);
        let label = cfg.channel_name(ch);
        devices.insert(id.clone(), sink_args(&id, &label));
        let props = properties(&label);
        let args = format!(
            "source_name={id}_in master={id}.monitor channels=2 rate=48000 source_properties={props}"
        );
        devices.insert(format!("{id}_in"), args);
    }
    devices
}

impl Module {
    fn owned(&self) -> Option<&str> {
        let (first, _) = self.args.split_once(' ')?;
        let id = first.strip_prefix(if self.kind == SINK {
            "sink_name="
        } else {
            "source_name="
        })?;
        (id.starts_with("zankyo_") && self.args.split_ascii_whitespace().any(|s| s == OWNER))
            .then_some(id)
    }
}

fn wait_for_devices(pulse: &mut Pulse, ids: &[&str], present: bool) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    for _ in 0..25 {
        let current = Graph::read(pulse)?;
        if ids.iter().all(|id| current.device(id).is_some() == present) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Err(format!(
        "PulseAudio: timed out waiting for {}",
        ids.join(", ")
    ))
}

fn reconcile(
    pulse: &mut Pulse,
    graph: &Graph,
    mut wanted: BTreeMap<String, String>,
    clean: bool,
) -> Result<bool> {
    let mut remove = Vec::new();
    for id in wanted.keys() {
        if let Some(device) = graph.device(id)
            && !graph
                .modules
                .iter()
                .any(|m| m.owned() == Some(id) && device.module == Some(m.index))
        {
            return Err(format!("PulseAudio: {id} already exists"));
        }
    }
    for module in &graph.modules {
        let Some(id) = module.owned() else { continue };
        if id.starts_with(PRIVATE)
            && !clean
            && graph
                .streams
                .iter()
                .any(|s| graph.location(s.index) == Some(id))
        {
            continue;
        }
        if wanted.get(id) == Some(&module.args)
            && graph
                .device(id)
                .is_some_and(|d| d.module == Some(module.index))
        {
            wanted.remove(id);
        } else {
            remove.push(module);
        }
    }
    if remove.is_empty() && wanted.is_empty() {
        return Ok(false);
    }
    let (sink, source) = pulse.defaults()?;
    remove.sort_by_key(|m| m.kind == SINK);
    let sync = (|| {
        for m in &remove {
            pulse.unload(m.index)?;
        }
        let removed: Vec<_> = remove.iter().filter_map(|m| m.owned()).collect();
        wait_for_devices(pulse, &removed, false)?;
        for source in [false, true] {
            let mut added = Vec::new();
            for (id, args) in &wanted {
                if id.ends_with("_in") != source {
                    continue;
                }
                let kind = if source { SOURCE } else { SINK };
                pulse.load(kind, args)?;
                added.push(id.as_str());
            }
            wait_for_devices(pulse, &added, true)?;
        }
        Ok(true)
    })();
    let (now, input) = pulse.defaults()?;
    if !sink.starts_with("zankyo_")
        && now != sink
        && now.starts_with("zankyo_")
        && graph.sinks.values().any(|d| d.name == sink)
    {
        pulse.set_sink(&sink)?;
    }
    if !source.starts_with("zankyo_")
        && input != source
        && input.starts_with("zankyo_")
        && graph.sources.iter().any(|d| d.name == source && !d.monitor)
    {
        pulse.set_source(&source)?;
    }
    sync
}

pub fn cleanup() -> Result<()> {
    let mut pulse = Pulse::open()?;
    let graph = Graph::read(&mut pulse)?;
    reconcile(&mut pulse, &graph, BTreeMap::new(), true)?;
    Ok(())
}

pub fn scan(status: &mut Status, sync: Option<&Config>) -> Result<Vec<Source>> {
    let mut pulse = Pulse::open()?;
    let mut graph = Graph::read(&mut pulse)?;
    if let Some(cfg) = sync {
        match reconcile(&mut pulse, &graph, desired(cfg), false) {
            Ok(false) => {}
            result => {
                if let Err(e) = result {
                    status.errors.push(e);
                }
                graph = Graph::read(&mut pulse)?;
            }
        }
    }
    status.default_device = pulse.defaults()?.0;
    for ch in Channel::all() {
        let id = sink(ch);
        let source = format!("{id}_in");
        if graph.sinks.values().any(|d| d.name == id)
            && graph.modules.iter().any(|m| m.owned() == Some(&id))
            && graph.modules.iter().any(|m| m.owned() == Some(&source))
            && graph.sources.iter().any(|d| d.name == source)
        {
            let recording = if Channel::SENDS.contains(&ch) {
                source
            } else {
                format!("{id}.monitor")
            };
            status.channels.0.insert(
                ch,
                Pair {
                    playback: id,
                    recording,
                },
            );
        }
    }
    for device in graph
        .sinks
        .values()
        .filter(|d| !d.name.starts_with("zankyo_") && d.name != "auto_null")
    {
        status
            .outputs
            .push((device.name.clone(), device.label.clone()));
    }
    for device in graph
        .sources
        .iter()
        .filter(|d| !d.monitor && !d.name.starts_with("zankyo_"))
    {
        status
            .inputs
            .push((device.name.clone(), device.label.clone()));
    }
    Ok(graph
        .streams
        .into_iter()
        .filter_map(|s| {
            let sink = &graph.sinks.get(&s.sink)?.name;
            let channel = status.channels.playback(sink);
            if channel.is_some_and(|ch| Channel::SENDS.contains(&ch)) {
                return None;
            }
            Some(Source {
                id: s.id,
                name: s.label,
                pid: s.index,
                channels: channel.into_iter().collect(),
            })
        })
        .collect())
}

pub struct Capture {
    index: u32,
    original: String,
    private: String,
    module: u32,
    stream: Option<Endpoint>,
}

impl Capture {
    pub fn failed(&self) -> bool {
        self.stream.as_ref().is_none_or(Endpoint::failed)
    }
}

pub fn capture(index: u32, receive: stream::Receive) -> Result<Capture> {
    let mut pulse = Pulse::open()?;
    let graph = Graph::read(&mut pulse)?;
    let old = graph.location(index).ok_or("Audio stream closed")?;
    let private = format!("{PRIVATE}{index}");
    let original = if old.starts_with(PRIVATE) {
        pulse.defaults()?.0
    } else {
        old.to_owned()
    };
    let args = sink_args(&private, &format!("Zankyo - App {index}"));
    let module = if let Some(m) = graph.modules.iter().find(|m| m.args == args) {
        m.index
    } else {
        if graph.sinks.values().any(|d| d.name == private) {
            return Err(format!("PulseAudio: {private} already exists"));
        }
        pulse.load(SINK, &args)?
    };
    let mut route = Capture {
        index,
        original,
        private,
        module,
        stream: None,
    };
    route.stream = Some(stream::record(
        &format!("{}.monitor", route.private),
        receive,
    )?);
    for _ in 0..4 {
        pulse.move_stream(index, &route.private)?;
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            let check = Graph::read(&mut pulse)?;
            match check.location(index) {
                Some(id) if id == route.private => return Ok(route),
                Some(id) if id != old => return Err(format!("Stream {index} moved to {id}")),
                _ => {}
            }
        }
    }
    Err(format!("PulseAudio: could not move stream {index}"))
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stream.take();
        let Ok(mut pulse) = Pulse::open() else { return };
        let Ok(graph) = Graph::read(&mut pulse) else {
            return;
        };
        if !graph
            .modules
            .iter()
            .any(|m| m.index == self.module && m.owned() == Some(&self.private))
        {
            return;
        }
        if graph.location(self.index) == Some(&self.private) {
            let destination = if self.original == sink(Channel::Global) {
                pulse
                    .defaults()
                    .map(|v| v.0)
                    .unwrap_or_else(|_| self.original.clone())
            } else {
                self.original.clone()
            };
            let _ = pulse.move_stream(self.index, &destination);
        }
        if let Err(e) = pulse.unload(self.module) {
            log::warn!("Release {}: {e}", self.private);
        }
    }
}

pub fn sound_settings() -> io::Result<Child> {
    Command::new("pavucontrol")
        .spawn()
        .or_else(|_| Command::new("gnome-control-center").arg("sound").spawn())
        .or_else(|_| Command::new("systemsettings").arg("kcm_pulseaudio").spawn())
}

#[cfg(test)]
#[path = "../../tests/unit/linux.rs"]
mod tests;
