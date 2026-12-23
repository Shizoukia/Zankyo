use super::*;
use cpui::{AppControl, Window};
use quick::Adjustment;
use std::sync::mpsc::{Receiver, Sender, channel};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::Icon;
#[cfg(not(target_os = "linux"))]
mod native;
#[cfg(not(target_os = "linux"))]
use native::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Engine,
    Stream,
    VirtualMic,
    MuteMics,
    MonitorGain(Adjustment),
    StreamGain(Adjustment),
    MicGain(Adjustment),
}

impl Control {
    fn apply(self, cfg: &mut Config) {
        match self {
            Self::Engine => cfg.running = !cfg.running,
            Self::Stream => cfg.stream.enabled = !cfg.stream.enabled,
            Self::VirtualMic => cfg.virtual_bus.enabled = !cfg.virtual_bus.enabled,
            Self::MuteMics => cfg.mute_all_mics = !cfg.mute_all_mics,
            Self::MicGain(change) => change.apply(&mut cfg.mic.level, &mut cfg.mic.muted),
            Self::MonitorGain(change) | Self::StreamGain(change) => {
                let bus = if matches!(self, Self::MonitorGain(_)) {
                    &mut cfg.outputs[0]
                } else {
                    &mut cfg.stream
                };
                change.apply(&mut bus.level[0], &mut bus.mute[0]);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Show,
    #[cfg(target_os = "linux")]
    Watcher(bool),
    #[cfg(not(target_os = "linux"))]
    Hide,
    Visit(usize, usize),
    Audio(Control),
    Exit,
}

#[derive(Clone, PartialEq, Eq)]
enum Entry {
    Item(String, Event, Option<bool>),
    Separator,
    Submenu(String, Vec<Entry>),
}

fn menu(cfg: &Config) -> Vec<Entry> {
    use Entry::*;
    use Event::*;
    let item = |label, event| Item(t(label).into(), event, None);
    let toggle = |label, control, checked| Item(t(label).into(), Audio(control), Some(checked));
    let volume = |label, level, muted, control: fn(Adjustment) -> Control| {
        let mut title = format!("{}  {level}%", t(label));
        if muted {
            title.push_str(&format!(" · {}", t("静音")));
        }
        Submenu(
            title,
            vec![
                toggle("静音", control(Adjustment::Mute), muted),
                Separator,
                Item(
                    format!("{}  +5%", t("提高音量")),
                    Audio(control(Adjustment::Up)),
                    None,
                ),
                Item(
                    format!("{}  −5%", t("降低音量")),
                    Audio(control(Adjustment::Down)),
                    None,
                ),
                item("恢复至 100%", Audio(control(Adjustment::Reset))),
            ],
        )
    };
    let monitor = &cfg.outputs[0];
    vec![
        item("显示窗口", Show),
        Separator,
        toggle("音频引擎", Control::Engine, cfg.running),
        toggle("直播", Control::Stream, cfg.stream.enabled),
        toggle("虚拟麦克风", Control::VirtualMic, cfg.virtual_bus.enabled),
        toggle("静音所有麦克风", Control::MuteMics, cfg.mute_all_mics),
        Separator,
        volume(
            "监听音量",
            monitor.level[0],
            monitor.mute[0],
            Control::MonitorGain,
        ),
        volume(
            "直播音量",
            cfg.stream.level[0],
            cfg.stream.mute[0],
            Control::StreamGain,
        ),
        volume(
            "主麦克风音量",
            cfg.mic.level,
            cfg.mic.muted,
            Control::MicGain,
        ),
        Separator,
        item("输出与混音", Visit(6, 0)),
        item("设置", Visit(7, 0)),
        item("关于", Visit(7, 3)),
        Separator,
        item("停止并退出", Exit),
    ]
}

#[derive(Clone)]
struct Dispatcher {
    sender: Sender<Event>,
    waker: cpui::Waker,
}

impl Dispatcher {
    fn send(&self, event: Event) {
        if self.sender.send(event).is_ok() {
            self.waker.wake();
        }
    }
}

pub struct Tray {
    icon: Icon,
    events: Receiver<Event>,
    dispatcher: Dispatcher,
    entries: Vec<Entry>,
}

impl Tray {
    fn install(app: &AppControl, cfg: &Config) -> Result<Self, Box<dyn std::error::Error>> {
        let (sender, events) = channel();
        let dispatcher = Dispatcher {
            sender,
            waker: app.waker(),
        };
        let entries = menu(cfg);
        let icon = Icon::new(&entries, dispatcher.clone())?;
        Ok(Self {
            icon,
            events,
            entries,
            dispatcher,
        })
    }
    pub fn request_exit(&self) {
        self.dispatcher.send(Event::Exit);
    }

    pub fn available(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            self.icon.available()
        }
        #[cfg(not(target_os = "linux"))]
        {
            true
        }
    }

    pub fn sync(&mut self, cfg: &Config) {
        let entries = menu(cfg);
        if entries != self.entries {
            self.icon.update(&entries);
            self.entries = entries;
        }
    }
    #[cfg(not(target_os = "linux"))]
    pub fn hide(&self) {
        self.dispatcher.send(Event::Hide);
    }
}

impl Mixer {
    fn tray_change(&mut self, change: impl FnOnce(&mut Config)) {
        let before = self.cfg.clone();
        change(&mut self.cfg);
        if let Err(e) = self.persist(&before) {
            self.cfg = before;
            self.error = e.to_string();
            log::error!("{}", self.error);
            if let Some(tray) = &self.tray {
                tray.icon.update(&tray.entries);
            }
        }
    }

    pub fn tray_update(&mut self, app: &mut AppControl) {
        if app.windows().is_empty() {
            app.quit();
            return;
        }
        let mut show = app.reopened();
        if self.tray.is_none() && !self.tray_failed && self.cfg.setup_done {
            lang::select(&self.cfg.language);
            match Tray::install(app, &self.cfg) {
                Ok(tray) => self.tray = Some(tray),
                Err(e) => {
                    self.tray_failed = true;
                    log::warn!("tray: {e}");
                    #[cfg(not(target_os = "linux"))]
                    {
                        self.error = e.to_string();
                    }
                }
            }
        }
        while let Some(event) = self
            .tray
            .as_ref()
            .and_then(|tray| tray.events.try_recv().ok())
        {
            match event {
                #[cfg(not(target_os = "linux"))]
                Event::Hide => app.hide_window(Window::MAIN),
                Event::Show => show = true,
                #[cfg(target_os = "linux")]
                Event::Watcher(online) => {
                    if let Some(tray) = &mut self.tray {
                        tray.icon.set_available(online);
                    }
                    show |= !online && self.cfg.hide_app_icon;
                }
                Event::Visit(page, tab) => {
                    self.settings_search.clear();
                    self.nav.visit(page, tab);
                    show = true;
                }
                Event::Audio(control) => {
                    self.tray_change(|cfg| control.apply(cfg));
                    show |= !self.error.is_empty();
                }
                Event::Exit => {
                    self.desktop.request_exit();
                    show = true;
                }
            }
        }
        if show {
            #[cfg(target_os = "macos")]
            crate::mac_chrome::unhide();
            self.desktop.shown();
            app.focus_window(Window::MAIN);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/tray.rs"]
mod tests;
