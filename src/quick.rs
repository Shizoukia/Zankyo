use super::*;
use cpui::{Key, KeyCode, Shortcut};

const ACTIONS: [(&str, I); 3] = [
    ("降低音量", I::Minus),
    ("提高音量", I::Plus),
    ("静音", I::VolumeOff),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adjustment {
    Down,
    Up,
    Mute,
    Reset,
}

impl Adjustment {
    pub fn apply(self, level: &mut u8, muted: &mut bool) {
        match self {
            Self::Down => *level = level.saturating_sub(5),
            Self::Up => *level = level.saturating_add(5).min(100),
            Self::Mute => *muted = !*muted,
            Self::Reset => *level = 100,
        }
    }
}

impl Config {
    pub fn audio_shortcuts(&mut self, ui: &Ui) {
        if ui.input().shortcuts.is_empty() {
            return;
        }
        for (idx, key) in self.shortcuts.iter().enumerate() {
            if let Some(binding) = Shortcut::parse(key)
                && ui.shortcut_pressed(binding)
            {
                let bus = if idx < 3 {
                    &mut self.outputs[0]
                } else {
                    &mut self.stream
                };
                let change = [Adjustment::Down, Adjustment::Up, Adjustment::Mute][idx % 3];
                change.apply(&mut bus.level[0], &mut bus.mute[0]);
                break;
            }
        }
    }
    fn bind(&mut self, idx: usize, key: Shortcut) -> Result<(), &'static str> {
        if matches!(key.key, KeyCode::Named(Key::Delete | Key::Backspace)) {
            self.shortcuts[idx].clear();
            return Ok(());
        }
        if !key.mods.alt && !key.mods.ctrl && !key.mods.cmd {
            return Err("请使用组合键");
        }
        if key == Shortcut::command('s').shift()
            || self
                .shortcuts
                .iter()
                .enumerate()
                .any(|(j, s)| j != idx && Shortcut::parse(s) == Some(key))
        {
            return Err("快捷键已占用");
        }
        self.shortcuts[idx] = key.to_text().ok_or("请使用组合键")?;
        Ok(())
    }
    pub fn bindings(&mut self, ui: &mut Ui) {
        let mut capture = ui.local("recording", || None::<usize>);
        let mut hint = ui.local("hint", || "");
        if let Some(i) = capture
            && let Some(key) = ui.input().shortcuts.first().copied()
        {
            match self.bind(i, key) {
                Ok(()) => {
                    capture = None;
                    hint = "";
                }
                Err(e) => hint = e,
            }
        }
        ui.row().items_center().gap(7).w_fill().children(|ui| {
            ui.icon(I::Keyboard);
            ui.text(t("应用内快捷键")).font_semibold();
            ui.spacer();
            if capture.is_some() {
                ui.text(t(if hint.is_empty() {
                    "退格清除"
                } else {
                    hint
                }))
                .text_size(12)
                .muted();
            }
        });
        ui.row().w_fill().gap(20).children(|ui| {
            for side in 0..2 {
                ui.column().w_fill().gap(5).children(|ui| {
                    let label = if side == 0 { t("监听") } else { "Stream" };
                    ui.text(label).text_size(12).muted();
                    for (j, (name, icon)) in ACTIONS.iter().enumerate() {
                        let idx = side * 3 + j;
                        let recording = capture == Some(idx);
                        let text = if recording {
                            t("按下组合键").to_owned()
                        } else {
                            Shortcut::parse(&self.shortcuts[idx])
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| "—".to_owned())
                        };
                        ui.row().w_fill().items_center().gap(5).children(|ui| {
                            ui.icon(*icon).size(16).tooltip(t(name));
                            let b = ui
                                .button(text)
                                .aria_label(format!("{} {}", label, t(name)))
                                .w_fill()
                                .small()
                                .tooltip(t(name));
                            let button = (if recording { b.primary() } else { b }).response();
                            #[cfg(test)]
                            if idx == 0 {
                                FIRST_BINDING.set(button.rect());
                            }
                            if button.clicked() {
                                capture = if recording { None } else { Some(idx) };
                                hint = "";
                            }
                        });
                    }
                });
            }
        });
        ui.local_mut("recording", || None::<usize>, |slot| *slot = capture);
        ui.local_mut("hint", || "", |slot| *slot = hint);
    }
}

fn gain(ui: &mut Ui, title: &str, level: &mut u8, mute: &mut bool, mic: bool) {
    ui.row().w_fill().gap(10).items_center().children(|ui| {
        ui.slider(level, 0..=100).w_fill().aria_label(title);
        ui.text(format!("{}%", *level)).font_medium();
        mute_icon(ui, mute, mic);
    });
}

impl Mixer {
    pub fn quick(&mut self, ui: &mut Ui) {
        let r = ui
            .button(t("快速配置"))
            .icon(I::Settings)
            .icon_only()
            .small()
            .ghost()
            .tooltip(t("快速配置"))
            .response();
        #[cfg(test)]
        QUICK.with(|pos| pos.set(r.rect()));
        ui.popover(&r)
            .side(cpui::Side::Right)
            .w(398)
            .children(|ui| {
                ui.column().w_fill().gap(7).children(|ui| {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.text(t("快速配置")).text_size(16).font_semibold();
                        ui.spacer();
                        if action(ui, I::Close, t("关闭")) {
                            ui.close_popover();
                        }
                    });
                    for (i, (icon, title)) in [
                        (I::Headphones, t("监听")),
                        (I::Send, "Stream"),
                        (I::Mic, t("麦克风")),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        ui.row().items_center().w_fill().gap(7).children(|ui| {
                            ui.icon(icon).size(16);
                            ui.text(title).font_medium();
                            ui.spacer();
                            match i {
                                0 => self.quick_monitor(ui),
                                1 => self.stream_toggle(ui),
                                _ => self.mic_selector(ui, 5, 240),
                            }
                        });
                        if i == 2 {
                            gain(
                                ui,
                                title,
                                &mut self.cfg.mic.level,
                                &mut self.cfg.mic.muted,
                                true,
                            );
                        } else {
                            let bus = if i == 0 {
                                &mut self.cfg.outputs[0]
                            } else {
                                &mut self.cfg.stream
                            };
                            gain(ui, title, &mut bus.level[0], &mut bus.mute[0], false);
                        }
                        ui.separator();
                    }
                    self.cfg.bindings(ui);
                });
            });
    }
}

#[cfg(test)]
#[path = "../tests/unit/quick.rs"]
mod tests;
