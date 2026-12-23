use super::pulse::{APP, Pulse, Result};
use libpulse_binding::{callbacks::ListResult, proplist::Proplist};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

#[derive(Default)]
pub struct Graph {
    pub sinks: BTreeMap<u32, Device>,
    pub sources: Vec<Device>,
    pub streams: Vec<Playback>,
    pub modules: Vec<Module>,
}

pub struct Device {
    pub name: String,
    pub label: String,
    pub monitor: bool,
    pub module: Option<u32>,
}

pub struct Playback {
    pub index: u32,
    pub sink: u32,
    pub id: String,
    pub label: String,
}

pub struct Module {
    pub index: u32,
    pub kind: String,
    pub args: String,
}

impl Graph {
    pub fn read(pulse: &mut Pulse) -> Result<Self> {
        let graph = Rc::new(RefCell::new(Self::default()));
        let introspect = pulse.ctx.introspect();
        let state = graph.clone();
        pulse.wait(introspect.get_sink_info_list(move |value| {
            if let ListResult::Item(info) = value
                && let Some(name) = info.name.as_deref()
            {
                state.borrow_mut().sinks.insert(
                    info.index,
                    Device {
                        name: name.into(),
                        label: info.description.as_deref().unwrap_or(name).into(),
                        monitor: false,
                        module: info.owner_module,
                    },
                );
            }
        }))?;
        let state = graph.clone();
        pulse.wait(introspect.get_source_info_list(move |value| {
            if let ListResult::Item(info) = value
                && let Some(name) = info.name.as_deref()
            {
                state.borrow_mut().sources.push(Device {
                    name: name.into(),
                    label: info.description.as_deref().unwrap_or(name).into(),
                    monitor: info.monitor_of_sink.is_some(),
                    module: info.owner_module,
                });
            }
        }))?;
        let state = graph.clone();
        pulse.wait(introspect.get_sink_input_info_list(move |value| {
            if let ListResult::Item(info) = value
                && let Some((id, label)) = application(&info.proplist)
            {
                state.borrow_mut().streams.push(Playback {
                    index: info.index,
                    sink: info.sink,
                    id,
                    label,
                });
            }
        }))?;
        let state = graph.clone();
        pulse.wait(introspect.get_module_info_list(move |value| {
            if let ListResult::Item(info) = value
                && let (Some(kind), Some(args)) = (info.name.as_deref(), info.argument.as_deref())
                && matches!(kind, "module-null-sink" | "module-remap-source")
            {
                state.borrow_mut().modules.push(Module {
                    index: info.index,
                    kind: kind.into(),
                    args: args.into(),
                });
            }
        }))?;
        Ok(graph.take())
    }

    pub fn device(&self, id: &str) -> Option<&Device> {
        self.sinks
            .values()
            .chain(&self.sources)
            .find(|d| d.name == id)
    }

    pub fn location(&self, index: u32) -> Option<&str> {
        let stream = self.streams.iter().find(|s| s.index == index)?;
        self.sinks.get(&stream.sink).map(|s| s.name.as_str())
    }
}

fn application(props: &Proplist) -> Option<(String, String)> {
    let get = |key| props.get_str(key).filter(|s| !s.is_empty());
    let name = get("application.name");
    let id = get("application.id")
        .or_else(|| get("application.process.binary"))
        .or_else(|| name.clone())?;
    if id == APP
        || name.as_deref() == Some("Zankyo")
        || get("device.class").as_deref() == Some("filter")
    {
        return None;
    }
    Some((id.clone(), name.unwrap_or(id)))
}
