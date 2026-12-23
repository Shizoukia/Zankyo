use super::*;
use cpui::Appearance;
const ACCENTS: [u32; 7] = [
    0x007aff, 0xfc772d, 0x53ccba, 0x956fff, 0xe76fa2, 0x39b974, 0xe3ae34,
];

impl Config {
    pub fn appearance(&self) -> Appearance {
        match self.mode {
            1 => Appearance::Light,
            2 => Appearance::Dark,
            _ => Appearance::System,
        }
    }
    pub fn themes(&self) -> (Theme, Theme) {
        let build = |mut theme: Theme,
                     background,
                     surface,
                     muted,
                     border,
                     foreground,
                     secondary,
                     accent| {
            theme.background = Color::hex(background);
            theme.surface = Color::hex(surface);
            theme.muted = Color::hex(muted);
            theme.border = Color::hex(border);
            theme.foreground = Color::hex(foreground);
            theme.muted_foreground = Color::hex(secondary);
            theme.secondary = theme.muted;
            theme.secondary_foreground = theme.foreground;
            theme
                .with_font_size(13)
                .with_accent(Color::hex(self.accent.unwrap_or(accent)))
        };
        (
            build(
                Theme::light(),
                0xf5f5f5,
                0xffffff,
                0xe5e5e5,
                0xd1d1d1,
                0x1d1d1f,
                0x86868b,
                0x007aff,
            ),
            build(
                Theme::dark(),
                0x1e1e1e,
                0x383838,
                0x383838,
                0x3d3d3d,
                0xf5f5f7,
                0x98989d,
                0x0a84ff,
            ),
        )
    }
}

pub fn card_color(theme: Theme) -> Color {
    Color::hex(if theme.is_dark() { 0x2c2c2e } else { 0xffffff })
}
fn group(ui: &mut Ui, title: &str, f: impl FnOnce(&mut Ui)) {
    let card_bg = card_color(ui.theme());
    ui.column().w_fill().gap(10).py(5).children(|ui| {
        ui.text(title).text_size(15).font_semibold();
        ui.column()
            .w_fill()
            .bordered()
            .rounded_lg()
            .bg(card_bg)
            .children(f);
    });
}
fn row(ui: &mut Ui, title: &str, f: impl FnOnce(&mut Ui)) {
    ui.row()
        .w_fill()
        .px(16)
        .py(10)
        .items_center()
        .gap(10)
        .children(|ui| {
            ui.text(title).font_medium();
            ui.spacer();
            f(ui);
        });
}
#[cfg(target_os = "macos")]
fn toggle(ui: &mut Ui, value: &mut bool, label: &str) {
    ui.switch(value, "").aria_label(label);
}
fn meter(ui: &mut Ui, title: &str, v: u8) {
    ui.row().w_fill().items_center().gap(10).children(|ui| {
        ui.text(title).text_size(12).muted();
        ui.progress(v as f64 / 100.).w_fill();
    });
}
fn selector(
    ui: &mut Ui,
    b: &mut Bus,
    state: &engine::Status,
    monitor: bool,
    virtual_mic: bool,
    used: &[String],
) {
    let mut options = vec![];
    if b.device.is_empty() {
        options.push((String::new(), t("选择设备").to_string()));
    }
    if monitor {
        options.push(("default".into(), state.monitor_label().into()));
    } else if virtual_mic {
        let channel = Channel::Microphone;
        let name = channel.name();
        let target = state.send_label(channel);
        let label = if state.channels.send(channel).is_some() || !state.native_devices() {
            target.to_owned()
        } else {
            format!("{} · {}", name, t("设备离线"))
        };
        options.push((name.into(), label));
    }
    for (id, name) in &state.outputs {
        if virtual_mic && cfg!(not(windows)) && !state.inputs.iter().any(|(input, _)| input == id) {
            continue;
        }
        options.push((id.clone(), name.clone()));
    }
    if !options.iter().any(|(id, _)| id == &b.device) {
        options.push((
            b.device.clone(),
            t(if virtual_mic {
                "请选择虚拟声卡"
            } else {
                "设备离线"
            })
            .to_owned(),
        ));
    }
    let mut blocked: Vec<String> = used.iter().filter(|id| !id.is_empty()).cloned().collect();
    let actual = if b.device == "default" {
        &state.default_device
    } else {
        &b.device
    };
    if monitor
        && (blocked.contains(&state.default_device)
            || state.channels.reserved(&state.default_device))
    {
        blocked.push("default".into());
    }
    let conflict = !actual.is_empty() && blocked.contains(actual);
    if b.enabled {
        if conflict {
            for (id, label) in &mut options {
                if *id == b.device {
                    *label = t("设备已被占用").into();
                }
            }
        }
        blocked.push(String::new());
        ui.select(&mut b.device, &options)
            .disabled_options(&blocked)
            .w(if monitor { 240 } else { 192 });
    }
    if !monitor {
        let title = if virtual_mic {
            t("虚拟麦克风")
        } else {
            t("附加输出")
        };
        if ui.switch(&mut b.enabled, "").aria_label(title).changed() && b.enabled && conflict {
            b.device.clear();
        }
    }
}
fn send(ui: &mut Ui, b: &mut Bus, i: usize, title: &str, enabled: bool) {
    ui.row()
        .w_fill()
        .px(16)
        .py(9)
        .items_center()
        .gap(12)
        .children(|ui| {
            ui.text(title).font_medium();
            ui.spacer();
            if b.mute[0] || b.level[0] == 0 {
                ui.text(t("主控已静音")).muted();
            }
            ui.slider(&mut b.level[i], 0..=100).w(162);
            ui.text(format!("{}%", b.level[i]));
            let mut on = !b.mute[i];
            if ui
                .switch(&mut on, "")
                .aria_label(title)
                .disabled(!enabled)
                .changed()
            {
                b.mute[i] = !on;
            }
        });
}
impl Mixer {
    pub fn settings(&mut self, ui: &mut Ui) {
        let categories = [
            (
                I::Sun,
                "外观",
                &["界面语言", "明暗", "主题色", "启动动画"][..],
            ),
            (
                I::Monitor,
                "启动与设备",
                &[
                    "设置向导",
                    "登录时启动",
                    desktop::ICON_LABEL,
                    "系统声音设置",
                    #[cfg(target_os = "linux")]
                    "清理虚拟设备",
                    #[cfg(target_os = "macos")]
                    "卸载虚拟音频驱动",
                    #[cfg(target_os = "macos")]
                    "清理驱动",
                    "主程序离线或主输出异常",
                    "自动路由",
                    "无声",
                    "设为系统默认输入",
                ][..],
            ),
            (I::Keyboard, "应用内快捷键", &["监听", "Stream"][..]),
            (
                I::Info,
                "关于",
                &[
                    "Zankyo",
                    "Shizoukia",
                    "版本",
                    "检查更新",
                    "贡献者",
                    "许可证",
                    "GitHub 主页",
                    "反馈问题",
                ][..],
            ),
        ];
        ui.row().w_fill().items_start().gap(18).children(|ui| {
            let mut page = self.nav.current.tab.min(categories.len() - 1);
            let mut results = Vec::new();
            ui.column().w(178).gap(5).children(|ui| {
                ui.text_input(&mut self.settings_search)
                    .placeholder(t("搜索设置"))
                    .w_fill();
                let q = self.settings_search.trim().to_lowercase();
                for (n, (icon, title, keys)) in categories.iter().enumerate() {
                    if !std::iter::once(title)
                        .chain(keys.iter())
                        .any(|s| t(s).to_lowercase().contains(&q))
                    {
                        continue;
                    }
                    results.push(n);
                    ui.sidebar_item(&mut page, n, t(title))
                        .icon(*icon)
                        .tooltip(t(title));
                }
            });
            if results.is_empty() {
                ui.text(t("没有匹配的设置")).muted();
                return;
            }
            if !results.contains(&page) {
                page = results[0];
            }
            if page != self.nav.current.tab {
                self.nav.visit(7, page);
            }
            ui.column().w_fill().gap(10).children(|ui| match page {
                0 => self.appearance_settings(ui),
                1 => self.device_settings(ui),
                3 => self.about(ui),
                _ => {
                    let bg = card_color(ui.theme());
                    ui.column()
                        .w_fill()
                        .p(15)
                        .rounded_lg()
                        .bg(bg)
                        .bordered()
                        .gap(11)
                        .children(|ui| self.cfg.bindings(ui));
                }
            });
        });
    }
    fn appearance_settings(&mut self, ui: &mut Ui) {
        group(ui, t("外观"), |ui| {
            row(ui, t("界面语言"), |ui| {
                ui.select(
                    &mut self.cfg.language,
                    &[
                        (String::new(), t("跟随系统")),
                        ("zh".to_owned(), "简体中文"),
                        ("en".to_owned(), "English"),
                    ],
                )
                .w(170);
            });
            ui.separator();
            row(ui, t("明暗"), |ui| {
                ui.segmented(&mut self.cfg.mode)
                    .aria_label(t("明暗"))
                    .children(|g| {
                        g.item(0, t("跟随系统")).icon(I::Monitor);
                        g.item(1, t("浅色")).icon(I::Sun);
                        g.item(2, t("深色")).icon(I::Moon);
                    });
            });
            ui.separator();
            row(ui, t("启动动画"), |ui| {
                ui.switch(&mut self.cfg.animate_start, "")
                    .aria_label(t("启动动画"));
            });
            ui.separator();
            row(ui, t("主题色"), |ui| {
                let mut color = ui.theme().accent;

                if ui
                    .color_picker(&mut color)
                    .presets(&ACCENTS.map(Color::hex))
                    .changed()
                {
                    let byte = |v: f32| (v * 255.).round() as u32;
                    self.cfg.accent =
                        Some(byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b));
                }
                if ui
                    .button(t("还原"))
                    .icon(I::RotateCcw)
                    .icon_only()
                    .tooltip(t("还原"))
                    .ghost()
                    .clicked()
                {
                    self.cfg.accent = None;
                }
            });
        });
    }
    fn device_settings(&mut self, ui: &mut Ui) {
        group(ui, t("启动与设备"), |ui| {
            row(ui, t("设置向导"), |ui| {
                if ui
                    .button(t("设置向导"))
                    .ghost()
                    .icon(I::ChevronRight)
                    .icon_only()
                    .tooltip(t("设置向导"))
                    .clicked()
                {
                    self.startup.guide = Some(startup::Guide::new(&self.cfg));
                }
            });
            ui.separator();
            row(ui, t("登录时启动"), |ui| {
                if ui
                    .switch(&mut self.autostart, "")
                    .aria_label(t("登录时启动"))
                    .changed()
                    && let Err(e) = service::set_enabled(self.autostart)
                {
                    self.autostart = service::enabled();
                    self.error = e;
                }
            });
            ui.separator();
            row(ui, t(desktop::ICON_LABEL), |ui| {
                self.desktop
                    .setting(ui, &mut self.cfg.hide_app_icon, self.tray.as_ref());
            });
            #[cfg(target_os = "macos")]
            {
                ui.separator();
                row(ui, t("设为系统默认输入"), |ui| {
                    toggle(ui, &mut self.cfg.takeover, t("设为系统默认输入"));
                });
                ui.separator();
                row(ui, t("虚拟音频驱动"), |ui| {
                    let installed = platform::driver_installed();
                    let running = self.cfg.running || self.state.playing;
                    if !installed {
                        ui.text(t("未安装")).muted();
                    } else if running {
                        ui.text(t("请先关闭音频引擎")).muted();
                    }
                    if ui
                        .button(t("清理驱动"))
                        .icon(I::Trash)
                        .tooltip(t("卸载虚拟音频驱动"))
                        .small()
                        .disabled(!installed || running)
                        .clicked()
                        && let Err(e) = platform::remove_driver(&self.path)
                    {
                        self.error = e;
                    }
                });
            }
            #[cfg(target_os = "linux")]
            {
                ui.separator();
                row(ui, t("虚拟音频设备"), |ui| {
                    let running = self.cfg.running || self.state.playing;
                    if running {
                        ui.text(t("请先关闭音频引擎")).muted();
                    }
                    if ui
                        .button(t("清理虚拟设备"))
                        .icon(I::Trash)
                        .small()
                        .disabled(running)
                        .clicked()
                        && let Err(e) = platform::cleanup()
                    {
                        self.error = e;
                    }
                });
            }
            ui.separator();
            row(ui, t("主程序离线或主输出异常"), |ui| {
                ui.segmented(&mut self.cfg.fallback_silent)
                    .aria_label(t("主程序离线或主输出异常"))
                    .children(|g| {
                        g.item(false, t("自动路由")).icon(I::Headphones);
                        g.item(true, t("无声")).icon(I::VolumeOff);
                    });
            });
            ui.separator();
            row(ui, t("系统声音设置"), |ui| {
                if action(ui, I::ExternalLink, t("系统声音设置")) {
                    #[cfg(target_os = "linux")]
                    let result = platform::sound_settings();
                    #[cfg(windows)]
                    let result = std::process::Command::new("explorer.exe")
                        .arg("ms-settings:sound")
                        .spawn();
                    #[cfg(target_os = "macos")]
                    let result = std::process::Command::new("open")
                        .arg("x-apple.systempreferences:com.apple.Sound-Settings.extension")
                        .spawn();
                    if let Err(e) = result {
                        self.error = e.to_string();
                    }
                }
            });
        });
    }
    pub(super) fn mic_selector(&mut self, ui: &mut Ui, i: usize, width: u32) {
        let mic = self.cfg.microphone(i).unwrap();
        let mut selected: Vec<_> = mic.devices.iter().cloned().collect();
        let mut choices = self.state.inputs.clone();
        choices.retain(|(id, _)| {
            mic.devices.contains(id)
                || ![&self.cfg.stream, &self.cfg.virtual_bus]
                    .iter()
                    .any(|b| b.connected() && b.device == *id)
        });
        for id in &selected {
            if !choices.iter().any(|(key, _)| key == id) {
                choices.push((id.clone(), t("设备离线").into()));
            }
        }
        let input = ui
            .multi_combobox(&mut selected, &choices)
            .placeholder(t("选择设备"))
            .aria_label(t("麦克风输入"))
            .w(width)
            .response();
        #[cfg(test)]
        MIC_SELECTOR.set(input.rect());
        if input.changed() {
            self.cfg.microphone_mut(i).devices = selected.into_iter().collect();
        }
    }
    pub(super) fn mic_input_level(&self, i: usize) -> u8 {
        self.cfg
            .mic_tracks()
            .position(|(track, _)| track == i)
            .and_then(|n| self.levels.get(self.cfg.chains.len() + n))
            .copied()
            .unwrap_or(0)
    }

    pub fn mic(&mut self, ui: &mut Ui, i: usize) {
        group(ui, t("麦克风输入"), |ui| {
            row(ui, t("麦克风采集"), |ui| {
                self.mic_selector(ui, i, 340);
                let mut capture = !self.cfg.microphone(i).unwrap().muted;
                let label = t("麦克风采集");
                let toggle = ui
                    .switch(&mut capture, "")
                    .aria_label(label)
                    .tooltip(label)
                    .response();
                #[cfg(test)]
                MIC_CAPTURE.set(toggle.rect());
                if toggle.changed() {
                    self.cfg.microphone_mut(i).muted = !capture;
                }
            });
            #[cfg(target_os = "macos")]
            {
                ui.separator();
                row(ui, t("外放回声消除"), |ui| {
                    ui.switch(&mut self.cfg.microphone_mut(i).echo_cancellation, "")
                        .aria_label(t("外放回声消除"))
                        .tooltip(t("仅在使用 Mac 内置麦克风和内置扬声器时生效"));
                });
            }
            ui.separator();
            row(ui, t("输入音量"), |ui| {
                let level = &mut self.cfg.microphone_mut(i).level;
                ui.slider(level, 0..=100).w(162);
                ui.text(format!("{level}%"));
            });
            ui.separator();
            ui.row()
                .w_fill()
                .px(16)
                .py(12)
                .gap(16)
                .items_center()
                .children(|ui| {
                    if self.cfg.microphone(i).unwrap().devices.is_empty() {
                        ui.text(t("未选择麦克风")).muted();
                        ui.spacer();
                    } else if !self.cfg.running {
                        ui.text(t("引擎已关闭")).muted();
                        ui.spacer();
                    } else if self.cfg.mute_all_mics {
                        ui.text(t("总静音")).muted();
                        ui.spacer();
                    } else if self.cfg.microphone(i).unwrap().muted {
                        ui.text(t("静音")).muted();
                        ui.spacer();
                    } else if !self.cfg.voice_destination(i, &self.state.active) {
                        ui.text(t("开启耳机试听或发送后采集")).muted();
                        ui.spacer();
                    } else if !self.state.mic_active(&self.cfg, i) {
                        ui.text(t("请检查麦克风权限或输入设备")).muted();
                        ui.spacer();
                        if ui.button(t("设置向导")).small().clicked() {
                            self.startup.guide = Some(startup::Guide::new(&self.cfg));
                        }
                    } else {
                        let input = self.mic_input_level(i);
                        meter(ui, t("输入电平"), input);
                        let label = if input > 0 && self.levels[i] == 0 {
                            t("效果后无声")
                        } else {
                            t("处理后")
                        };
                        meter(ui, label, self.levels[i]);
                    }
                    #[cfg(target_os = "macos")]
                    if self.cfg.running && !self.cfg.mute_all_mics && !self.cfg.microphone(i).unwrap().muted && !self.cfg.microphone(i).unwrap().devices.is_empty()
                        && !self.state.mic_authorized
                        && action(ui, I::ExternalLink, t("隐私设置"))
                        && let Err(e) = std::process::Command::new("/usr/bin/open")
                            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
                            .spawn()
                    {
                        self.error = e.to_string();
                    }
                });
            for gate in self.cfg.chains[i]
                .iter_mut()
                .filter(|fx| fx.plugin.is_none() && fx.kind == 1)
            {
                ui.separator();
                row(ui, t("噪声门"), |ui| {
                    ui.text(format!("{:.1} dB", dsp::gate_db(gate.amount)))
                        .muted()
                        .tooltip(t("门限越低，越容易收进轻声"));
                    let toggle = ui
                        .switch(&mut gate.enabled, "")
                        .aria_label(t("噪声门"))
                        .response();
                    #[cfg(test)]
                    MIC_GATE.set(toggle.rect());
                    #[cfg(not(test))]
                    let _ = toggle;
                });
            }
        });
        group(ui, t("发送音量"), |ui| {
            let can_listen = !self.cfg.outputs[0].device.is_empty();
            send(ui, &mut self.cfg.outputs[0], i, t("耳机试听"), can_listen);
            ui.separator();
            if self.cfg.stream.connected() {
                send(ui, &mut self.cfg.stream, i, t("发送到 Stream"), true);
            } else {
                row(ui, t("Stream 输出"), |ui| {
                    self.stream_toggle(ui);
                });
            }
        });
    }
    pub fn stream_toggle(&mut self, ui: &mut Ui) {
        let toggle = ui
            .switch(&mut self.cfg.stream.enabled, "")
            .aria_label("Stream")
            .tooltip(self.state.send_label(Channel::Stream))
            .response();
        #[cfg(test)]
        STREAM_TOGGLE.set(toggle.rect());
        #[cfg(not(test))]
        let _ = toggle;
    }
    pub fn occupied(&self, skip: usize) -> Vec<String> {
        self.occupied_bus(&self.cfg.outputs[skip])
    }
    fn occupied_bus(&self, skip: &Bus) -> Vec<String> {
        self.cfg
            .outputs
            .iter()
            .chain([&self.cfg.stream, &self.cfg.virtual_bus])
            .filter(|bus| !std::ptr::eq(*bus, skip) && bus.connected())
            .map(|bus| {
                if bus.device == "default" {
                    self.state.default_device.clone()
                } else {
                    bus.device.clone()
                }
            })
            .collect()
    }
    pub fn quick_monitor(&mut self, ui: &mut Ui) {
        let used = self.occupied(0);
        selector(
            ui,
            &mut self.cfg.outputs[0],
            &self.state,
            true,
            false,
            &used,
        );
    }
    #[cfg(windows)]
    fn rename_button(&mut self, ui: &mut Ui, cable: cable::Cable, role: Option<Channel>) {
        let Some(pair) = self.state.cables.0.get(&cable) else {
            return;
        };
        let trigger = ui.button(t("重命名")).small().ghost().response();
        if trigger.clicked() {
            self.cable_name = role
                .map(|ch| self.cfg.channel_name(ch))
                .or_else(|| self.state.cable_names.get(&pair.playback).cloned())
                .unwrap_or_else(|| cable.name().into());
        }
        ui.popover(&trigger)
            .align(cpui::Align::End)
            .w(314)
            .children(|ui| {
                ui.column().w_fill().gap(10).p(8).children(|ui| {
                    ui.text(format!("{} · {}", cable.name(), t("系统设备名称")))
                        .font_semibold();
                    ui.text(t("同时更改 Windows 中的播放和录音名称。"))
                        .muted()
                        .text_size(12);
                    let submit = ui.text_input(&mut self.cable_name).w_fill().submitted();
                    ui.row().w_fill().gap(6).items_center().children(|ui| {
                        ui.spacer();
                        if ui.button(t("取消")).small().ghost().clicked() {
                            ui.close_popover();
                        }
                        if ui.button(t("应用")).small().primary().clicked() || submit {
                            self.error = match platform::rename_cable(cable, pair, &self.cable_name)
                            {
                                Ok(()) => String::new(),
                                Err(e) => {
                                    format!("{} · {e}", t("改名失败，可在系统声音设置中手动重命名"))
                                }
                            };
                            ui.close_popover();
                        }
                    });
                });
            });
    }
    #[cfg(any(windows, test))]
    fn cable_settings(&mut self, ui: &mut Ui) {
        group(ui, "VB-CABLE", |ui| {
            let cables = self
                .state
                .cables
                .0
                .keys()
                .chain(self.cfg.cables.keys())
                .copied()
                .collect::<BTreeSet<_>>();
            row(
                ui,
                t("应用可直接拖到通道。虚拟设备需单独安装 VB-CABLE。"),
                |ui| {
                    if ui
                        .button(t("驱动官网"))
                        .small()
                        .icon(I::ExternalLink)
                        .clicked()
                        && let Err(e) = std::process::Command::new("explorer.exe")
                            .arg("https://vb-audio.com/Cable/")
                            .spawn()
                    {
                        self.error = e.to_string();
                    }
                },
            );
            if cables.is_empty() {
                return;
            }
            let mut options = vec![
                (None, t("未分配线路").to_string()),
                (Some(Channel::Microphone), t("虚拟麦克风").into()),
                (Some(Channel::Stream), "Stream (OBS)".into()),
            ];
            options.extend(self.cfg.playback().map(|(i, ch)| {
                (
                    Some(ch),
                    if i == 0 {
                        "Global".into()
                    } else {
                        self.cfg.track_name(i).to_string()
                    },
                )
            }));
            for cable in cables {
                ui.separator();
                row(ui, cable.name(), |ui| {
                    let mut role = self.cfg.cables.get(&cable).copied();
                    let ready = self.state.cables.ready(cable);
                    let used = self.state.cables.0.get(&cable).is_some_and(|pair| {
                        self.cfg.outputs.iter().any(|bus| {
                            bus.connected()
                                && (bus.device == pair.playback
                                    || bus.device == "default"
                                        && self.state.default_device == pair.playback)
                        }) || self
                            .cfg
                            .mic_tracks()
                            .any(|(_, mic)| mic.devices.contains(&pair.recording))
                    });
                    if !ready {
                        ui.text(t("设备离线")).muted();
                    } else if used {
                        ui.text(t("设备已被占用")).muted();
                    } else if let Some(ch) = role {
                        let side = if Channel::SENDS.contains(&ch) {
                            "Output"
                        } else {
                            "Input"
                        };
                        let current = self.state.cables.0.get(&cable).and_then(|pair| {
                            let id = if Channel::SENDS.contains(&ch) {
                                &pair.recording
                            } else {
                                &pair.playback
                            };
                            self.state.cable_names.get(id)
                        });
                        ui.text(
                            current
                                .cloned()
                                .unwrap_or_else(|| format!("{} {side}", cable.name())),
                        )
                        .muted()
                        .truncate();
                    }
                    #[cfg(windows)]
                    if ready {
                        self.rename_button(ui, cable, role);
                    }
                    let blocked: Vec<_> = options
                        .iter()
                        .filter_map(|(opt, _)| {
                            let ch = (*opt)?;
                            (!ready
                                || used
                                || self
                                    .cfg
                                    .cables
                                    .iter()
                                    .any(|(line, v)| *line != cable && *v == ch))
                            .then_some(Some(ch))
                        })
                        .collect();
                    let select = ui
                        .select(&mut role, &options)
                        .disabled_options(&blocked)
                        .w(182)
                        .response();
                    #[cfg(test)]
                    CABLE_SELECT.with_borrow_mut(|h| {
                        h.insert(cable, select.rect());
                    });
                    if select.changed() {
                        if let Some(ch) = role {
                            self.cfg.cables.insert(cable, ch);
                            if ch == Channel::Microphone {
                                self.cfg.virtual_bus.device = ch.name().into();
                            }
                        } else {
                            self.cfg.cables.remove(&cable);
                        }
                    }
                });
            }
            ui.separator();
            row(
                ui,
                t("播放应用选 Input，OBS 和语音软件选对应线路的 Output。"),
                |ui| {
                    if action(ui, I::ExternalLink, t("系统声音设置"))
                        && let Err(e) = std::process::Command::new("explorer.exe")
                            .arg("ms-settings:sound")
                            .spawn()
                    {
                        self.error = e.to_string();
                    }
                },
            );
        });
    }
    pub fn outputs(&mut self, ui: &mut Ui) {
        let devices: Vec<_> = (0..self.cfg.outputs.len())
            .map(|i| self.occupied(i))
            .collect();
        let others = self.occupied_bus(&self.cfg.virtual_bus);
        group(ui, t("输出设备"), |ui| {
            row(ui, t("监听设备"), |ui| {
                selector(
                    ui,
                    &mut self.cfg.outputs[0],
                    &self.state,
                    true,
                    false,
                    &devices[0],
                )
            });
            ui.separator();
            row(ui, t("Stream 输出"), |ui| {
                if !self.state.native_devices() {
                    ui.text(self.state.send_label(Channel::Stream)).muted();
                }
                self.stream_toggle(ui)
            });
            #[cfg(windows)]
            if !self.state.cable_mode
                && self.cfg.stream.connected()
                && self.cfg.stream.device == Channel::Stream.name()
                && self.state.channels.send(Channel::Stream).is_none()
            {
                row(ui, t("首次启用需要管理员权限"), |ui| {
                    if ui.button(t("安装直播设备")).small().clicked()
                        && let Err(e) = platform::install_stream()
                    {
                        self.error = e;
                    }
                });
            }
            ui.separator();
            row(ui, t("虚拟麦克风"), |ui| {
                selector(
                    ui,
                    &mut self.cfg.virtual_bus,
                    &self.state,
                    false,
                    true,
                    &others,
                )
            });
        });
        #[cfg(any(windows, test))]
        if !self.state.native_devices() {
            self.cable_settings(ui);
        }
        if self.cfg.virtual_bus.connected()
            && (self.state.native_devices()
                || self.state.channels.send(Channel::Microphone).is_some()
                || self.cfg.virtual_bus.device != Channel::Microphone.name())
        {
            group(ui, t("混入虚拟麦克风"), |ui| {
                bus_controls(ui, &mut self.cfg.virtual_bus, true, &self.cfg.custom);
            });
        }
        if self.state.native_devices() {
            group(ui, t("双向音频设备"), |ui| {
                ui.row().w_fill().px(16).py(10).children(|ui| {
                    ui.text(t("在播放和录音软件中选择同名设备，即可传送该通道原声。"))
                        .muted();
                });
                ui.row().w_fill().px(16).py(10).children(|ui| {
                    ui.text(t(
                        "引擎会将系统默认输出切换为 Zankyo - Global，混音后送到监听设备。",
                    ))
                    .muted();
                });
                for (i, channel) in self.cfg.playback() {
                    ui.separator();
                    row(
                        ui,
                        if i == 0 {
                            t("主控")
                        } else {
                            self.cfg.track_name(i)
                        },
                        |ui| {
                            ui.text(self.cfg.channel_name(channel));
                            let status =
                                if self.state.active.contains(&format!("channel:{i}")) {
                                    "已连接"
                                } else if self.state.channels.0.get(&channel).is_some_and(|p| {
                                    !p.playback.is_empty() && !p.recording.is_empty()
                                }) {
                                    "待机"
                                } else {
                                    "设备离线"
                                };
                            ui.text(t(status)).muted();
                        },
                    );
                }
            });
        }
        group(ui, t("附加输出"), |ui| {
            let mut remove = None;
            for (j, b) in self.cfg.outputs.iter_mut().enumerate().skip(1) {
                row(ui, &lang::bus(&b.name), |ui| {
                    selector(ui, b, &self.state, false, false, &devices[j]);
                    if j >= 2
                        && ui
                            .button(t("删除输出"))
                            .icon(I::Trash)
                            .icon_only()
                            .tooltip(t("删除输出"))
                            .ghost()
                            .clicked()
                    {
                        remove = Some(j);
                    }
                });
                if b.connected() {
                    bus_controls(ui, b, false, &self.cfg.custom);
                }
                ui.separator();
            }
            if let Some(j) = remove {
                self.cfg.outputs.remove(j);
                for (i, b) in self.cfg.outputs.iter_mut().enumerate() {
                    b.name = format!("输出 {}", i + 1);
                }
            }
            ui.row()
                .w_fill()
                .px(12)
                .py(8)
                .items_center()
                .gap(8)
                .children(|ui| {
                    if self.confirm {
                        ui.text(t("三个及以上输出可能增加处理负担，仍要添加吗？"));
                        ui.spacer();
                        if ui.button(t("取消")).clicked() {
                            self.confirm = false;
                        }
                        if ui.button(t("继续添加")).primary().clicked() {
                            self.cfg.add(true);
                            self.confirm = false;
                        }
                    } else if action(ui, I::Plus, t("添加输出")) {
                        self.confirm = true;
                    }
                });
        });
    }
}
fn bus_controls(ui: &mut Ui, b: &mut Bus, voice: bool, custom: &[String]) {
    for (i, name) in NAV
        .iter()
        .take(6)
        .map(|e| e.0)
        .chain(custom.iter().map(String::as_str))
        .enumerate()
    {
        if voice && i == 2 {
            continue;
        }
        ui.row()
            .w_fill()
            .px(16)
            .py(6)
            .gap(12)
            .items_center()
            .children(|ui| {
                ui.text(if i == 0 { t("主控") } else { t(name) });
                ui.slider(&mut b.level[i], 0..=100).w_fill();
                ui.text(format!("{}%", b.level[i]));
                mute_icon(ui, &mut b.mute[i], false);
            });
    }
}
