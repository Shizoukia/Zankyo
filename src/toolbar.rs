use super::*;
#[derive(Default)]
pub struct SessionLog {
    entries: Vec<String>,
    last_status: &'static str,
    last_error: String,
    refresh: Option<Instant>,
}
impl SessionLog {
    pub fn settings(&mut self, before: &Config, after: &Config, error: &str) {
        if before.running != after.running {
            log::info!("engine requested running={}", after.running);
        }
        if before.mic.devices != after.mic.devices
            || before.mic.muted != after.mic.muted
            || before.mic.level != after.mic.level
        {
            log::debug!(
                "mic inputs={} muted={} level={}",
                after.mic.devices.len(),
                after.mic.muted,
                after.mic.level
            );
        }
        if before.apps != after.apps {
            log::debug!("app assignments={:?}", after.apps);
        }
        if before.chains != after.chains {
            log::debug!("DSP chain updated");
        }
        if error != self.last_error {
            self.last_error = error.into();
            if !error.is_empty() {
                log::error!("{error}");
            }
        }
    }
    fn viewer(&mut self, ui: &mut Ui, dir: &Path) {
        if self
            .refresh
            .is_none_or(|last| last.elapsed() >= Duration::from_millis(450))
        {
            self.entries = diagnostics::recent(dir).unwrap_or_else(|e| vec![e.to_string()]);
            self.refresh = Some(Instant::now());
        }
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            ui.text(t("运行日志")).font_semibold().text_size(15);
            ui.text(self.entries.len()).muted().text_size(12);
            ui.spacer();
            if action(ui, I::Copy, t("复制日志")) {
                ui.copy_text(self.entries.join("\n"));
            }
            if action(ui, I::Trash, t("清空日志")) {
                match diagnostics::clear(dir) {
                    Ok(()) => self.entries.clear(),
                    Err(e) => self.entries = vec![e.to_string()],
                }
            }
            if action(ui, I::Close, t("关闭")) {
                ui.close_popover();
            }
        });
        ui.separator();
        let theme = ui.theme();
        ui.scroll().w_fill().h(300).children(|ui| {
            ui.column().w_fill().gap(8).children(|ui| {
                if self.entries.is_empty() {
                    ui.text(t("暂无日志")).muted();
                }
                for line in &self.entries {
                    if let Some((meta, message)) = line.split_once(" | ") {
                        let ink = if meta.contains(" ERROR ") {
                            Color::hex(if theme.is_dark() { 0xf18780 } else { 0xbb3831 })
                        } else if meta.contains(" WARN ") {
                            Color::hex(if theme.is_dark() { 0xf1bb6a } else { 0x995204 })
                        } else {
                            theme.muted_foreground
                        };
                        ui.column().w_fill().gap(2).children(|ui| {
                            ui.text(meta).text_size(11).text_color(ink);
                            ui.text(message).text_size(13);
                        });
                    } else {
                        ui.text(line).text_size(12);
                    }
                }
            });
        });
    }
}
fn log_button(ui: &mut Ui) -> cpui::Response {
    let label = t("运行日志");
    let r = ui
        .canvas(28, 28)
        .focusable()
        .aria_role(cpui::accesskit::Role::Button)
        .aria_label(label)
        .rounded(8)
        .paint(|p| {
            let theme = p.theme();
            let r = p.response();
            let hover = r.hovered() || r.focused() || r.pressed();
            let ink = theme.foreground.alpha(if hover { 1. } else { 0.78 });
            if hover {
                p.rounded(
                    Rect::new(0., 0., 28., 28.),
                    8.,
                    ink.alpha(if r.pressed() { 0.18 } else { 0.10 }),
                );
            }
            for (y, w) in [(9., 10.), (14., 10.), (19., 7.)] {
                p.rounded(Rect::new(6., y - 1.2, 2.4, 2.4), 1.2, ink);
                p.rounded(Rect::new(11., y - 0.9, w, 1.8), 0.9, ink);
            }
        });
    if r.hovered() {
        ui.set_cursor(cpui::CursorIcon::Pointer);
    }
    ui.tooltip(&r, label);
    r
}

impl Mixer {
    pub fn engine_controls(&mut self, ui: &mut Ui) {
        const CONTROL_HEIGHT: f32 = 28.;
        let on = self.cfg.running;
        let status = if !on {
            "已停止"
        } else if self.state.playing {
            "运行中"
        } else if self.state.errors.is_empty() {
            "连接中"
        } else {
            "设备异常"
        };
        if self.log.last_status != status {
            self.log.last_status = status;
            log::info!("{} · {}", t("音频引擎"), t(status));
        }
        let theme = ui.theme();
        let neutral = theme.foreground;
        let dim = theme.muted_foreground;
        let live = on && self.state.playing;
        let ink = if live {
            Color::hex(if theme.is_dark() { 0x74d5b0 } else { 0x177653 })
        } else if on {
            Color::hex(if theme.is_dark() { 0xf1bb6a } else { 0x995204 })
        } else {
            dim
        };
        let (_, trigger) = ui
            .row()
            .h(CONTROL_HEIGHT)
            .px(10)
            .gap(7)
            .items_center()
            .rounded(8)
            .bg(theme.surface)
            .hover(|s| s.bg(theme.surface.mix(neutral, 0.065)))
            .children_with_response(|ui| {
                ui.canvas(14, 16).pointer_events_none().paint(|p| {
                    for (n, h) in [5., 11., 8., 14., 6.].iter().enumerate() {
                        let h = if live { *h } else { 3. };
                        p.rounded(Rect::new(n as f32 * 3., 8. - h / 2., 2., h), 1., ink);
                    }
                });
                ui.text(t(status)).text_size(13).font_medium();
                ui.icon(I::ChevronDown).size(13).text_color(dim);
            });
        if trigger.hovered() {
            ui.set_cursor(cpui::CursorIcon::Pointer);
        }
        ui.popover(&trigger)
            .align(cpui::Align::End)
            .w(211)
            .children(|ui| {
                ui.column().w_fill().gap(2).children(|ui| {
                    ui.row()
                        .w_fill()
                        .h(29)
                        .px(8)
                        .gap(9)
                        .items_center()
                        .children(|ui| {
                            ui.canvas(15, 14).pointer_events_none().paint(|p| {
                                p.rounded(Rect::new(1., 0.5, 13., 13.), 6.5, ink.alpha(0.14));
                                p.rounded(Rect::new(4., 3.5, 7., 7.), 3.5, ink);
                            });
                            ui.text(t("活动音频流")).text_size(12).muted();
                            ui.spacer();
                            ui.row()
                                .rounded(5)
                                .px(7)
                                .h(19)
                                .items_center()
                                .bg(neutral.alpha(0.065))
                                .children(|ui| {
                                    ui.text(if on { self.state.active.len() } else { 0 })
                                        .font_semibold()
                                        .text_size(12);
                                });
                        });
                    ui.column().w_fill().py(4).children(|ui| ui.separator());
                    for (symbol, name, page, tab) in [
                        (I::Headphones, "输出与混音", 6, 0),
                        (I::Bookmark, "场景", 0, 2),
                    ] {
                        let (_, item) = ui
                            .row()
                            .w_fill()
                            .h(32)
                            .px(8)
                            .gap(9)
                            .items_center()
                            .rounded(6)
                            .hover(|s| s.bg(neutral.alpha(0.075)))
                            .children_with_response(|ui| {
                                ui.icon(symbol).size(15);
                                ui.text(t(name)).text_size(13);
                                ui.spacer();
                                ui.icon(I::ChevronRight).size(13).text_color(dim);
                            });
                        if item.hovered() {
                            ui.set_cursor(cpui::CursorIcon::Pointer);
                        }
                        if item.clicked() {
                            self.nav.visit(page, tab);
                            ui.close_popover();
                        }
                    }
                });
            });
        let label = t(if on {
            "关闭音频引擎"
        } else {
            "开启音频引擎"
        });
        let mut circle = theme.with_radius(CONTROL_HEIGHT / 2.);
        circle.control_height = CONTROL_HEIGHT;
        let power = ui.with_theme(circle, |ui| {
            let button = ui.button(label).icon(I::Power).icon_only().tooltip(label);
            if on {
                button.primary()
            } else {
                button.outline()
            }
            .response()
        });
        if power.clicked() {
            self.cfg.running = !on;
        }
        let log = log_button(ui);
        ui.popover(&log)
            .align(cpui::Align::End)
            .w(528)
            .children(|ui| self.log.viewer(ui, self.path.parent().unwrap()));
        #[cfg(test)]
        ENGINE_HITS.set([trigger.rect(), power.rect(), log.rect()]);
    }
}
