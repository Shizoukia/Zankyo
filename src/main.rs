#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod about;
mod audio;
mod balance;
#[cfg(any(windows, test))]
mod cable;
mod channels;
mod config;
mod desktop;
mod diagnostics;
mod dsp;
mod engine;
mod global;
mod icons;
mod lang;
#[cfg(target_os = "macos")]
mod mac_chrome;
mod navigation;
mod overview;
mod panels;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod platform;
mod plugins;
mod quick;
mod service;
mod startup;
mod toolbar;
mod track;
mod tray;
mod updates;

#[cfg(test)]
#[path = "../tests/unit/ui.rs"]
mod ui_tests;
#[cfg(test)]
use ui_tests::*;

use channels::{Channel, Channels, Source};
use config::{Bus, Chain, Config, Effect, FX, PRESETS, load, preset, save};
use cpui::{App, Color, IconName as I, Options, Rect, Theme, Ui};
use lang::t;
use navigation::{FULL, MIN_LABELS, Navigation, RAIL, chrome};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const NAV: [(&str, I); 9] = [
    ("合成器", I::Layers),
    ("游戏", I::PlaySquare),
    ("聊天", I::MessageCircle),
    ("媒体", I::Music),
    ("辅助输入", I::Usb),
    ("麦克风", I::Mic),
    ("输出与混音", I::Headphones),
    ("设置", I::Settings),
    ("插件", I::Plug),
];
struct Mixer {
    startup: startup::Startup,
    settings_search: String,
    #[cfg(windows)]
    cable_name: String,
    #[cfg(not(target_os = "linux"))]
    start_hidden: bool,
    plugins: Vec<PathBuf>,
    pending_link: Option<usize>,
    save_for: Option<usize>,
    add_for: Option<usize>,
    cfg: Config,
    nav: Navigation,
    log: toolbar::SessionLog,
    tray: Option<tray::Tray>,
    tray_failed: bool,
    desktop: desktop::Desktop,
    updates: updates::Check,
    confirm: bool,
    name: String,
    scene: String,
    state: engine::Status,
    levels: Vec<u8>,
    poll: Instant,
    autostart: bool,
    child: Option<std::process::Child>,

    path: PathBuf,
    error: String,
}
fn action(ui: &mut Ui, icon: I, label: &str) -> bool {
    ui.button(label)
        .icon(icon)
        .icon_only()
        .tooltip(label)
        .ghost()
        .clicked()
}
fn mute_icon(ui: &mut Ui, muted: &mut bool, mic: bool) -> bool {
    let icon = match (mic, *muted) {
        (true, true) => I::MicOff,
        (true, false) => I::Mic,
        (false, true) => I::VolumeOff,
        (false, false) => I::Volume,
    };
    let label = t(if *muted {
        "取消静音"
    } else if mic {
        "麦克风静音"
    } else {
        "静音"
    });
    let b = ui.button(label).icon(icon).icon_only().tooltip(label);
    let clicked = if *muted {
        b.outline().clicked()
    } else {
        b.ghost().clicked()
    };
    if clicked {
        *muted = !*muted
    }
    clicked
}
impl Mixer {
    fn poll_engine(&mut self, ui: &mut Ui) {
        let dir = self.path.parent().unwrap();
        ui.request_repaint_after(Duration::from_millis(if self.state.playing {
            66
        } else {
            450
        }));
        if Instant::now() >= self.poll {
            self.poll = Instant::now() + Duration::from_millis(700);
            if self
                .child
                .as_mut()
                .is_none_or(|c| !matches!(c.try_wait(), Ok(None)))
                && engine::lock(&dir.join("engine.lock")).is_ok()
            {
                match std::env::current_exe()
                    .and_then(|exe| std::process::Command::new(exe).arg("--engine").spawn())
                {
                    Ok(child) => {
                        log::info!("engine spawned pid={}", child.id());
                        self.child = Some(child);
                    }
                    Err(e) => self.error = e.to_string(),
                }
            }
            if let Some(s) = fs::read(dir.join("status.json"))
                .ok()
                .and_then(|v| serde_json::from_slice(&v).ok())
            {
                self.state = s;
            }
        }
        self.levels
            .resize(self.cfg.chains.len() + 1 + self.cfg.microphones.len(), 0);
        self.levels.fill(0);
        if self.state.playing
            && let Ok(mut file) = fs::File::open(dir.join("levels"))
            && file
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|v| v < Duration::from_millis(300)))
        {
            use std::io::Read;
            if file.read_exact(&mut self.levels).is_err() {
                self.levels.fill(0);
            }
        }
    }
}

fn track_page(i: usize) -> usize {
    if i >= 6 { i + 3 } else { i }
}
impl Mixer {
    fn title_bar(&mut self, ui: &mut Ui, sidebar: Color) {
        let bar = ui.title_bar_insets();
        #[cfg(windows)]
        platform::disable_maximize(ui);
        #[cfg(target_os = "macos")]
        mac_chrome::align_window_buttons(ui, bar.height.max(46.), self.tray.is_some());
        let (_, drag) = ui
            .row()
            .w_fill()
            .h(bar.height.max(46.))
            .pr(bar.right.max(if cfg!(windows) { 6. } else { 16. }))
            .gap(6)
            .items_center()
            .children_with_response(|ui| {
                if self.startup.visible() {
                    ui.spacer();
                } else {
                    ui.row()
                        .items_center()
                        .gap(6)
                        .pl((bar.left + 6.).max(12.))
                        .children(|ui| self.sidebar_toggle(ui, sidebar));
                    ui.row()
                        .gap(1)
                        .items_center()
                        .children(|ui| self.nav.controls(ui));
                    ui.spacer();
                    self.engine_controls(ui);
                }
                #[cfg(windows)]
                {
                    let divider = ui.theme().foreground.alpha(0.16);
                    ui.column().w(1).h(18).mx(6).bg(divider).children(|_| {});
                    if action(ui, I::Minus, t("最小化")) {
                        ui.minimize_window();
                    }
                    if action(ui, I::Close, t("关闭窗口")) {
                        if self.tray.is_some() {
                            if let Some(guide) = &mut self.startup.guide {
                                guide.stop();
                            }
                            ui.hide_window();
                        } else {
                            ui.request_close();
                        }
                    }
                }
            });
        if drag.pressed() && ui.input().pressed {
            ui.drag_window();
        }
    }
    fn sidebar_toggle(&mut self, ui: &mut Ui, background: Color) {
        let shortcut = cpui::Shortcut::command('s').shift();
        #[cfg(windows)]
        {
            let accent = ui.theme().accent;
            ui.icon(I::VolumeHigh).size(19).text_color(accent);
        }
        let label = t("显示/隐藏侧边栏");
        let toggle = ui
            .canvas(28, 28)
            .focusable()
            .aria_role(cpui::accesskit::Role::Button)
            .aria_label(label)
            .rounded(14)
            .paint(|p| {
                let ink = p.theme().foreground;
                let r = p.response();
                if r.hovered() || r.pressed() || r.focused() {
                    p.rounded(
                        Rect::new(0., 0., 28., 28.),
                        14.,
                        ink.alpha(if r.pressed() { 0.18 } else { 0.1 }),
                    );
                }
                p.rounded(Rect::new(4.5, 6.5, 19., 15.), 4.5, ink);
                let bg = background;
                p.rounded(Rect::new(5.7, 7.7, 16.6, 12.6), 3.3, bg);
                p.rounded(Rect::new(7., 9., 4., 10.), 1.5, ink);
            });
        if toggle.hovered() {
            ui.set_cursor(cpui::CursorIcon::Pointer);
        }
        ui.tooltip_with(&toggle, label)
            .side(cpui::Side::Bottom)
            .children(|ui| {
                ui.row().gap(9).items_center().children(|ui| {
                    ui.text(label);
                    ui.kbd(shortcut);
                });
            });
        if toggle.clicked()
            || ui.shortcut_pressed(shortcut)
            || ui.key_pressed_on(&toggle, cpui::Key::Space)
            || ui.key_pressed_on(&toggle, cpui::Key::Enter)
        {
            self.cfg.collapsed = !self.cfg.collapsed;
        }
    }

    fn content(&mut self, ui: &mut Ui) {
        let theme = ui.theme();
        let (shift, alpha) = self.nav.motion(ui);
        let loc = self.nav.current;
        let track = match loc.page {
            1..=5 => Some(loc.page),
            6 => Some(0),
            9.. => Some(loc.page - 3),
            _ => None,
        };
        ui.column()
            .fill()
            .bg(theme.background)
            .rounded(13)
            .overflow_hidden()
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .px(18)
                    .h(54)
                    .gap(10)
                    .items_center()
                    .children(|ui| {
                        let label = if let Some(id @ 1..) = track {
                            self.cfg.icon_picker(ui, id);
                            self.cfg.track_name(id)
                        } else {
                            ui.icon(NAV[loc.page].1).size(20).text_color(theme.accent);
                            t(NAV[loc.page].0)
                        };
                        ui.text(label).font_bold().text_size(18).truncate();
                        if let Some(track) = track {
                            ui.spacer();
                            ui.text(t(if track == 0 {
                                "主控颜色"
                            } else {
                                "通道颜色"
                            }))
                            .text_size(12)
                            .muted();
                            let value = self.cfg.track_colors.get(&track).copied();
                            match panels::color_picker(ui, value) {
                                Some(rgb) if Some(rgb) != value => {
                                    self.cfg.track_colors.insert(track, rgb);
                                }
                                None if value.is_some() => {
                                    self.cfg.track_colors.remove(&track);
                                }
                                _ => {}
                            }
                        }
                    });
                ui.separator();
                ui.key(loc, |ui| {
                    ui.column()
                        .fill()
                        .translate(shift, 0)
                        .opacity(alpha)
                        .children(|ui| {
                            ui.scroll().fill().children(|ui| {
                                ui.column()
                                    .w_fill()
                                    .p(if self.nav.current.page == 0 { 10 } else { 20 })
                                    .gap(if self.nav.current.page == 0 { 9 } else { 14 })
                                    .children(|ui| {
                                        if !self.error.is_empty() {
                                            ui.text(&self.error);
                                        }
                                        for e in &self.state.errors {
                                            if !e.ends_with(" · duplicate output")
                                                && e != "virtual-unavailable"
                                                && !e.ends_with(" · 输出设备不能重复使用")
                                                && !e.ends_with(" · Output already in use")
                                            {
                                                ui.text(e).text_color(Color::hex(0xe08a42));
                                            }
                                        }
                                        match self.nav.current.page {
                                            0 => self.overview(ui),
                                            6 => self.outputs(ui),
                                            8 => self.plugin_page(ui),
                                            7 => {
                                                self.settings(ui);
                                            }
                                            _ => {
                                                if let Some(track) = track {
                                                    ui.with_theme(
                                                        self.cfg.track_theme(ui.theme(), track),
                                                        |ui| self.detail(ui, track),
                                                    );
                                                }
                                            }
                                        }
                                    });
                            });
                        })
                });
            });
    }
}
impl App for Mixer {
    fn update(&mut self, app: &mut cpui::AppControl) {
        self.tray_update(app);
    }
    fn close_requested(&mut self, _window: cpui::Window) -> bool {
        if let Some(tray) = &self.tray {
            tray.request_exit();
        } else {
            self.desktop.request_exit();
        }
        false
    }
    fn ui(&mut self, ui: &mut Ui) {
        lang::select(&self.cfg.language);
        self.poll_engine(ui);
        self.desktop
            .sync_icon(ui, self.cfg.hide_app_icon, self.tray.as_ref());
        #[cfg(not(target_os = "linux"))]
        if self.start_hidden
            && let Some(tray) = &self.tray
        {
            self.start_hidden = false;
            tray.hide();
        }
        if ui.window_maximized() {
            ui.set_window_maximized(false);
        }
        let before = self.cfg.clone();
        if !self.startup.visible() && !ui.is_dialog_open("exit") {
            self.cfg.audio_shortcuts(ui);
        }
        let sidebar = chrome(ui.theme());
        let width_limit = (ui.window_size().0 - 734.).clamp(f32::from(FULL), 288.);
        ui.column().fill().bg(sidebar).children(|ui| {
            self.title_bar(ui, sidebar);
            if self.show_startup(ui) {
                return;
            }
            let open = ui.animate_with(
                "show-sidebar",
                if self.cfg.collapsed { 0. } else { 1. },
                cpui::Motion::new(0.16),
            );
            ui.row()
                .fill()
                .pr(7)
                .pb(7)
                .pl(if open == 0. { 7 } else { 0 })
                .children(|ui| {
                    if open == 0. {
                        self.content(ui);
                        return;
                    }
                    let width = f32::from(self.cfg.sidebar_width).clamp(RAIL, width_limit);
                    if open < 1. {
                        ui.column()
                            .w((width + 5.) * open)
                            .h_fill()
                            .overflow_hidden()
                            .opacity(open)
                            .children(|ui| {
                                ui.column().w(width).h_fill().children(|ui| {
                                    self.navigation(ui, width < f32::from(MIN_LABELS))
                                });
                            });
                        self.content(ui);
                        return;
                    }
                    let mut sized = width;
                    let before_theme = ui.theme();
                    let mut theme = before_theme;
                    theme.border = sidebar;
                    ui.with_theme(theme, |ui| {
                        ui.resizable(&mut sized)
                            .min(RAIL)
                            .max(width_limit)
                            .first(|ui| {
                                ui.with_theme(before_theme, |ui| {
                                    let compact = ui.available_width() < f32::from(MIN_LABELS);
                                    self.navigation(ui, compact);
                                })
                            })
                            .second(|ui| ui.with_theme(before_theme, |ui| self.content(ui)));
                    });
                    if sized != width
                        || !ui.input().down && width > RAIL && width < f32::from(MIN_LABELS)
                    {
                        self.cfg.sidebar_width =
                            if !ui.input().down && width == RAIL && sized > RAIL {
                                FULL
                            } else if !ui.input().down && sized < f32::from(MIN_LABELS) {
                                RAIL as u16
                            } else {
                                sized.round() as u16
                            };
                        ui.request_repaint();
                    }
                });
        });
        if self.desktop.confirm_exit(ui) {
            self.stop_for_exit();
            ui.quit();
            return;
        }
        if self.nav.current.page != 0 || self.nav.current.tab != 0 {
            self.pending_link = None;
        }
        if before.accent != self.cfg.accent || before.mode != self.cfg.mode {
            let (light, dark) = self.cfg.themes();
            ui.set_themes(light, dark);
            ui.set_appearance(self.cfg.appearance());
        }
        if before != self.cfg {
            if let Err(e) = self.persist(&before) {
                self.error = e.to_string();
                self.log.settings(&before, &self.cfg, &self.error);
            }
        } else {
            self.log.settings(&before, &self.cfg, &self.error);
        }
    }
}
impl Mixer {
    fn persist(&mut self, before: &Config) -> io::Result<()> {
        save(&self.path, &self.cfg)?;
        self.error.clear();
        if before.language != self.cfg.language {
            lang::select(&self.cfg.language);
        }
        if let Some(tray) = &mut self.tray {
            tray.sync(&self.cfg);
        }
        #[cfg(windows)]
        if !self.state.cable_mode
            && !self.state.channels.0.is_empty()
            && !before.stream.enabled
            && self.cfg.stream.enabled
            && self.state.channels.send(Channel::Stream).is_none()
            && let Err(e) = platform::install_stream()
        {
            self.error = e;
        }
        self.log.settings(before, &self.cfg, &self.error);
        Ok(())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--vst-worker")) {
        return plugins::worker::run();
    }
    if service::dispatch() {
        return Ok(());
    }
    let dirs = directories::ProjectDirs::from("dev", "shizoukia", "AudioManager")
        .ok_or("Missing configuration directory")?;
    let dir = dirs.config_dir();
    fs::create_dir_all(dir)?;
    let role = match std::env::args().nth(1).as_deref() {
        Some("--engine") => "engine",
        Some("--probe") => "probe",
        _ => "ui",
    };
    diagnostics::init(dir, role);
    let result = run(dir);
    if let Err(e) = &result {
        log::error!("{e}");
    } else {
        log::info!("exit");
    }
    result
}
fn run(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let path = dir.join("mixer.json");
    match std::env::args().nth(1).as_deref() {
        Some("--engine") => return Ok(engine::run(&path)?),
        #[cfg(target_os = "linux")]
        Some("--cleanup") => {
            let _ui = engine::lock(&dir.join("ui.lock"))?;
            let _engine = engine::lock(&dir.join("engine.lock"))?;
            global::DefaultOutput::open(dir)?.release()?;
            platform::cleanup()?;
            service::set_enabled(false)?;
            return Ok(());
        }
        Some("--probe") => {
            let (s, _) = engine::Status::scan(&load(&path)?);
            #[cfg(windows)]
            for (cable, pair) in &s.cables.0 {
                println!(
                    "{} playback={} recording={}",
                    cable.name(),
                    !pair.playback.is_empty(),
                    !pair.recording.is_empty()
                );
            }
            for error in &s.errors {
                eprintln!("{error}");
            }
            for ch in Channel::all() {
                let pair = s.channels.0.get(&ch);
                println!(
                    "{} playback={} recording={}",
                    ch.name(),
                    pair.is_some_and(|p| !p.playback.is_empty()),
                    pair.is_some_and(|p| !p.recording.is_empty())
                );
            }
            log::info!(
                "probe apps={} inputs={} outputs={} errors={:?}",
                s.apps.len(),
                s.inputs.len(),
                s.outputs.len(),
                s.errors
            );
            println!(
                "{} apps, {} inputs, {} outputs, {} errors",
                s.apps.len(),
                s.inputs.len(),
                s.outputs.len(),
                s.errors.len()
            );
            return Ok(());
        }
        _ => {}
    }
    let _ui = engine::lock(&dir.join("ui.lock"))?;
    let mut cfg = load(&path)?;
    if !path.exists() {
        cfg.setup_done = false;
        save(&path, &cfg)?;
    }
    #[cfg(windows)]
    if !cfg.windows_notice_seen && std::env::args().nth(1).as_deref() != Some("--tray") {
        lang::select(&cfg.language);
        if platform::show_device_notice() {
            cfg.windows_notice_seen = true;
            save(&path, &cfg)?;
        }
    }
    let (light, dark) = cfg.themes();
    let options = Options::new("Zankyo");
    #[cfg(not(target_os = "macos"))]
    let options = options.icon(about::ICON.clone());
    cpui::run(
        options
            .integrated_title_bar(!cfg!(target_os = "linux"))
            .decorations(!cfg!(windows))
            .size(1000, 630)
            .min_size(940, 560)
            .themes(light, dark)
            .appearance(cfg.appearance()),
        Mixer {
            startup: startup::Startup::new(
                &cfg,
                std::env::args().nth(1).as_deref() == Some("--tray"),
            ),
            cfg,
            nav: Navigation::default(),
            log: Default::default(),
            tray: None,
            tray_failed: false,
            desktop: Default::default(),
            updates: Default::default(),
            confirm: false,
            settings_search: String::new(),
            #[cfg(windows)]
            cable_name: String::new(),
            #[cfg(not(target_os = "linux"))]
            start_hidden: std::env::args().nth(1).as_deref() == Some("--tray"),
            plugins: vec![],
            pending_link: None,
            save_for: None,
            add_for: None,
            name: String::new(),
            scene: String::new(),
            path,
            error: String::new(),
            state: Default::default(),
            levels: vec![0; 7],
            poll: Instant::now(),
            autostart: service::enabled(),
            child: None,
        },
    )?;
    Ok(())
}
