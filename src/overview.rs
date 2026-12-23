use super::*;

struct AppRoute(String);
struct Card(usize);

fn fader(ui: &mut Ui, b: &mut Bus, i: usize, stream: bool, ready: bool) -> bool {
    let mut setup = false;
    let label = if stream { "Stream" } else { t("监听") };
    let hint = if !ready {
        if stream {
            t("请先开启直播")
        } else {
            t("未选择监听设备")
        }
    } else if i != 0 && (b.mute[0] || b.level[0] == 0) {
        t("主控已静音")
    } else if stream {
        t(if b.mute[i] {
            "发送到 Stream"
        } else {
            "停止发送到 Stream"
        })
    } else if b.mute[i] {
        t("仅自己听，建议佩戴耳机")
    } else {
        t("关闭监听")
    };
    let off = b.mute[i] || b.mute[0] || b.level[i] == 0 || b.level[0] == 0 || !ready;
    let color = if off {
        ui.theme().muted_foreground
    } else {
        ui.theme().accent
    };

    ui.column().gap(3).items_center().children(|ui| {
        let mut style = ui.theme();
        style.foreground = color;
        let icon = ui.with_theme(style, |ui| {
            ui.button(label)
                .icon(if stream { I::Send } else { I::Headphones })
                .icon_only()
                .small()
                .ghost()
                .tooltip(hint)
                .response()
        });
        #[cfg(test)]
        if i == 5 && stream {
            MIC_SEND.set(icon.rect());
        }
        let v = &mut b.level[i];
        let r = ui.canvas(37, 99).paint(|p| {
            let (w, h) = p.size();
            let x = w / 2.;
            let y = 8. + (h - 16.) * (1. - *v as f32 / 100.);
            let t = p.theme();
            let (ink, accent, base) = (t.foreground, t.accent, t.muted_foreground);
            p.rounded(Rect::new(x - 2., 7., 4., h - 14.), 2., base);
            if !off {
                p.rounded(Rect::new(x - 2., y, 4., h - 7. - y), 2., accent);
            }
            p.rounded(Rect::new(x - 12., y - 7., 24., 14.), 4., ink);
            p.rounded(Rect::new(x - 8., y - 1., 16., 2.), 1., color);
        });
        if (r.pressed() || r.clicked())
            && let Some((_, y)) = ui.pointer()
        {
            *v = ((1. - (y - r.rect().y - 8.) / (r.rect().h - 16.)) * 100.)
                .round()
                .clamp(0., 100.) as u8;
        }
        ui.text(format!("{v}%")).text_size(12).font_medium();
        if ui
            .button(label)
            .small()
            .icon(if !ready {
                I::Link
            } else if b.mute[i] {
                I::VolumeOff
            } else {
                I::Volume
            })
            .icon_only()
            .tooltip(hint)
            .clicked()
            || icon.clicked()
        {
            if ready {
                b.mute[i] = !b.mute[i];
            } else {
                setup = true;
            }
        }
    });
    setup
}

impl Mixer {
    pub(super) fn overview(&mut self, ui: &mut Ui) {
        let card_bg = panels::card_color(ui.theme());
        ui.row().gap(8).items_center().w_fill().children(|ui| {
            let mut tab = self.nav.current.tab;
            ui.segmented(&mut tab)
                .aria_label(t("合成器"))
                .children(|g| {
                    for (j, label) in ["混音台", "应用路由", "场景"].iter().enumerate() {
                        g.item(j, t(label))
                            .icon([I::Layers, I::GitBranch, I::Bookmark][j])
                            .icon_only()
                            .tooltip(t(label));
                    }
                });
            if tab != self.nav.current.tab {
                self.nav.visit(0, tab);
            }
            if self.nav.current.tab == 0 && !self.cfg.custom.is_empty() {
                if let Some(selected) = &mut self.nav.selection {
                    let mut all = selected.len() == self.cfg.custom.len();
                    let select_all = ui.checkbox(&mut all, t("全选")).response();
                    #[cfg(test)]
                    SELECT_ALL.set(select_all.rect());
                    if select_all.changed() {
                        selected.clear();
                        if all {
                            selected.extend(6..self.cfg.chains.len());
                        }
                    }
                    let remove = ui
                        .button(format!("{} ({})", t("删除"), selected.len()))
                        .danger()
                        .small()
                        .disabled(selected.is_empty())
                        .response();
                    #[cfg(test)]
                    DELETE_SELECTED.set(remove.rect());
                    if remove.clicked() {
                        let tracks = self.nav.selection.take().unwrap();
                        self.remove_tracks(&tracks);
                    } else if ui.button(t("取消")).small().ghost().clicked()
                        || ui.key_pressed(cpui::Key::Escape)
                    {
                        self.nav.selection = None;
                    }
                } else {
                    let select = ui
                        .button(t("多选删除"))
                        .icon(I::SquareCheck)
                        .ghost()
                        .small()
                        .response();
                    #[cfg(test)]
                    SELECT_TRACKS.set(select.rect());
                    if select.clicked() {
                        self.nav.selection = Some(BTreeSet::new());
                    }
                }
            }
            ui.spacer();
            if self.nav.current.tab == 0 {
                ui.icon(I::Send).tooltip(t("Stream 输出"));
                ui.text("Stream").font_medium();
                self.stream_toggle(ui);
            }
            mute_icon(ui, &mut self.cfg.mute_all_mics, true);
        });
        if self.nav.current.tab == 2 {
            return self.scenes(ui);
        }
        if self.nav.current.tab == 1 {
            return self.apps(ui);
        }

        let mut moved = None;
        if ui.key_pressed(cpui::Key::Escape) {
            self.pending_link = None;
        }
        let mut reorder = None;
        ui.grid_cols(6)
            .w_fill()
            .items_stretch()
            .gap(6)
            .children(|ui| {
                for (row, tracks) in self.cfg.order.clone().chunks(6).enumerate() {
                    for &i in tracks {
                        let name = self.cfg.track_name(i).to_owned();
                        let icon = self.cfg.track_icon(i);
                        let theme = self.cfg.track_theme(ui.theme(), i);
                        let card = |ui: &mut Ui| {
                            let tint = ui.theme().accent;
                            let grip = ui.theme().muted_foreground;
                            let dragging = i != 0
                                && ui
                                    .drag_payload::<balance::Cable>()
                                    .is_some_and(|p| p.0 != i)
                                || i != 0 && ui.drag_payload::<Card>().is_some()
                                || self.cfg.microphone(i).is_none()
                                    && ui.drag_payload::<AppRoute>().is_some();
                            let border = ui.theme().border;
                            let (_, area) = ui
                                .column()
                                .w_fill()
                                .bg(card_bg)
                                .border(1, if dragging { tint } else { border })
                                .rounded_lg()
                                .p(6)
                                .gap(6)
                                .children_with_response(|ui| {
                                    let title = if i == 0 { t("主控") } else { name.as_str() };
                                    let (_, header) = ui
                                        .row()
                                        .w_fill()
                                        .h(24)
                                        .gap(3)
                                        .items_center()
                                        .children_with_response(|ui| {
                                            ui.icon(icon).size(15).text_color(tint);
                                            ui.text(title).font_semibold().truncate();
                                            ui.spacer();
                                            if i >= 6
                                                && let Some(selected) = &mut self.nav.selection
                                            {
                                                let mut check = selected.contains(&i);
                                                if ui
                                                    .checkbox(&mut check, "")
                                                    .aria_label(title)
                                                    .changed()
                                                {
                                                    if check {
                                                        selected.insert(i);
                                                    } else {
                                                        selected.remove(&i);
                                                    }
                                                }
                                            } else if i == 0 {
                                                self.quick(ui);
                                            } else {
                                                ui.icon(I::GripVertical).size(13).text_color(grip);
                                            }
                                        });
                                    #[cfg(test)]
                                    if i < 6 {
                                        HITS.with_borrow_mut(|h| h[i] = header.rect());
                                    }
                                    ui.context_menu(&header)
                                        .children(|ui| self.cfg.color_menu(ui, i));
                                    if header.clicked() && self.nav.selection.is_none() {
                                        self.nav.visit(if i == 0 { 6 } else { track_page(i) }, 0);
                                    }
                                    if i != 0 && ui.drag_source(&header, || Card(i)) {
                                        ui.drag_preview(|ui| {
                                            ui.badge(title);
                                        });
                                    }
                                    ui.text(if i == 0 {
                                        t("总音量")
                                    } else {
                                        t(self.cfg.label(i))
                                    })
                                    .text_size(12)
                                    .muted()
                                    .truncate();
                                    ui.progress(self.levels[i] as f64 / 100.).w_fill();
                                    ui.row().w_fill().center().gap(6).children(|ui| {
                                        let monitor = self.cfg.outputs[0].connected();
                                        let stream = self.cfg.stream.connected();
                                        if fader(ui, &mut self.cfg.outputs[0], i, false, monitor) {
                                            self.nav.visit(6, 0);
                                        }
                                        if fader(ui, &mut self.cfg.stream, i, true, stream) {
                                            self.nav.visit(6, 0);
                                        }
                                    });
                                    ui.separator();
                                    if let Some(mic) = self.cfg.microphone(i) {
                                        let raw = self.mic_input_level(i);
                                        let status = if mic.devices.is_empty() {
                                            t("未选择麦克风")
                                        } else if self.cfg.mute_all_mics {
                                            t("总静音")
                                        } else if mic.muted {
                                            t("静音")
                                        } else if !self.cfg.running {
                                            t("引擎已关闭")
                                        } else if mic.level == 0 {
                                            t("静音")
                                        } else if self.state.mic_active(&self.cfg, i) {
                                            if raw > 0 && self.levels[i] == 0 {
                                                t("效果后无声")
                                            } else if self.cfg.stream.enabled
                                                && self.cfg.stream.mute[i]
                                            {
                                                t("未送直播")
                                            } else {
                                                t("已连接")
                                            }
                                        } else {
                                            t("待机")
                                        };
                                        ui.row().h(46).items_center().w_fill().children(|ui| {
                                            ui.text(status).text_size(12).muted().truncate();
                                            ui.spacer();
                                            if action(ui, I::Settings, t("调麦克风")) {
                                                self.nav.visit(track_page(i), 0)
                                            }
                                        });
                                        self.port(ui, i);
                                        return;
                                    }
                                    if i == 0 {
                                        ui.text(t("待分配")).muted();
                                    }
                                    ui.scroll()
                                        .w_fill()
                                        .h(if i == 0 { 48 } else { 46 })
                                        .children(|ui| {
                                            ui.column().w_fill().gap(4).children(|ui| {
                                                for (id, name) in &self.state.apps {
                                                    if let Some(channels) =
                                                        self.state.routed.get(id)
                                                    {
                                                        if self.cfg.channel(i).is_some_and(|ch| {
                                                            channels.contains(&ch)
                                                        }) {
                                                            ui.text(name).text_size(12).truncate();
                                                        }
                                                        continue;
                                                    }
                                                    if self.cfg.apps.get(id).copied().unwrap_or(0)
                                                        != i
                                                    {
                                                        continue;
                                                    }
                                                    let short = if name.chars().count() > 12 {
                                                        format!(
                                                            "{}…",
                                                            name.chars()
                                                                .take(11)
                                                                .collect::<String>()
                                                        )
                                                    } else {
                                                        name.clone()
                                                    };
                                                    let r = ui
                                                        .button(&short)
                                                        .small()
                                                        .w_fill()
                                                        .tooltip(name)
                                                        .response();
                                                    #[cfg(test)]
                                                    HITS.with_borrow_mut(|h| h[6] = r.rect());
                                                    if ui.drag_source(&r, || AppRoute(id.clone())) {
                                                        ui.drag_preview(|ui| {
                                                            ui.badge(name);
                                                        });
                                                    }
                                                    if let Some(AppRoute(other)) =
                                                        ui.drop_target::<AppRoute>(&r).drop()
                                                    {
                                                        moved = Some((other, i));
                                                    }
                                                }
                                            });
                                        });
                                    if i != 0 {
                                        self.port(ui, i);
                                    }
                                });
                            ui.context_menu(&area)
                                .children(|ui| self.cfg.color_menu(ui, i));
                            if i != 0
                                && let Some(balance::Cable(from)) =
                                    ui.drop_target::<balance::Cable>(&area).drop()
                            {
                                self.connect(from, i);
                            }
                            if i != 0
                                && let Some(Card(src)) = ui.drop_target::<Card>(&area).drop()
                            {
                                reorder = Some((src, i));
                            }
                            if self.cfg.microphone(i).is_none()
                                && let Some(AppRoute(id)) = ui.drop_target::<AppRoute>(&area).drop()
                            {
                                moved = Some((id, i));
                            }
                        };
                        ui.key(i, |ui| ui.with_theme(theme, card));
                    }
                    if tracks.len() < 6 {
                        ui.column()
                            .col_span((6 - tracks.len()) as u32)
                            .children(|_| {});
                    }
                    self.balance_rows(ui, row);
                }
            });
        if let Some((from, to)) = reorder {
            self.cfg.move_card(from, to);
        }
        if let Some((id, i)) = moved {
            if i == 0 {
                self.cfg.apps.remove(&id);
            } else {
                self.cfg.apps.insert(id, i);
            }
        }
        if self.state.apps.is_empty() {
            ui.text(t("正在等待应用播放音频")).muted();
        }
    }
    fn apps(&mut self, ui: &mut Ui) {
        let card_bg = panels::card_color(ui.theme());
        if self.state.apps.is_empty() {
            ui.text(t("正在等待应用播放音频")).muted();
        }
        let choices: Vec<_> = std::iter::once((0, t("待分配").to_owned()))
            .chain(
                (1..self.cfg.chains.len())
                    .filter(|i| self.cfg.microphone(*i).is_none())
                    .map(|i| (i, self.cfg.track_name(i).to_owned())),
            )
            .collect();
        for (id, name) in &self.state.apps {
            ui.key(id, |ui| {
                ui.row()
                    .w_fill()
                    .gap(14)
                    .p(14)
                    .items_center()
                    .bg(card_bg)
                    .bordered()
                    .rounded_lg()
                    .children(|ui| {
                        ui.icon(I::Music);
                        ui.text(name);
                        ui.spacer();
                        if let Some(channels) = self.state.routed.get(id) {
                            for channel in channels {
                                ui.badge(self.cfg.channel_name(*channel));
                            }
                            return;
                        }
                        let mut track = self.cfg.apps.get(id).copied().unwrap_or(0);
                        if track != 0 {
                            let active = self.state.active.iter().any(|k| {
                                k.starts_with("a:") && k.splitn(3, ':').nth(2) == Some(id.as_str())
                            });
                            ui.text(if active {
                                t("已连接")
                            } else {
                                t("待连接")
                            })
                            .muted();
                            let mut volume = *self.cfg.volumes.get(id).unwrap_or(&100);
                            if ui.slider(&mut volume, 0..=100).w(150).changed() {
                                self.cfg.volumes.insert(id.clone(), volume);
                            }
                            let mut muted = self.cfg.muted.contains(id);
                            if mute_icon(ui, &mut muted, false) {
                                if muted {
                                    self.cfg.muted.insert(id.clone());
                                } else {
                                    self.cfg.muted.remove(id);
                                }
                            }
                        }
                        if ui.select(&mut track, &choices).w(130).changed() {
                            if track == 0 {
                                self.cfg.apps.remove(id);
                            } else {
                                self.cfg.apps.insert(id.clone(), track);
                            }
                        }
                    })
            });
        }
    }
    fn scenes(&mut self, ui: &mut Ui) {
        let card_bg = panels::card_color(ui.theme());
        ui.row().w_fill().items_center().gap(8).children(|ui| {
            ui.text(t("场景")).font_semibold().text_size(15);
            ui.badge(self.cfg.scenes.len());
        });
        ui.row()
            .w_fill()
            .gap(10)
            .items_center()
            .p(14)
            .bg(card_bg)
            .bordered()
            .rounded_lg()
            .children(|ui| {
                let enter = ui
                    .text_input(&mut self.scene)
                    .w_fill()
                    .placeholder(t("场景名称"))
                    .submitted();
                let key = self.scene.trim();
                let duplicate = self.cfg.scenes.contains_key(key);
                let save = ui
                    .button(t(if duplicate {
                        "更新场景"
                    } else {
                        "保存当前场景"
                    }))
                    .icon(I::Save)
                    .primary()
                    .disabled(key.is_empty())
                    .clicked();
                if !key.is_empty() && (save || enter) {
                    self.cfg.scenes.insert(key.into(), self.cfg.scene());
                    self.scene.clear();
                }
            });
        if self.cfg.scenes.is_empty() {
            ui.column()
                .w_fill()
                .items_center()
                .py(32)
                .gap(10)
                .children(|ui| {
                    ui.icon(I::Bookmark).size(22);
                    ui.text(t("暂无场景")).font_medium();
                    ui.text(t("保存当前的通道、路由和效果，随时切换"))
                        .muted()
                        .text_size(12);
                });
        }
        let mut apply = None;
        let mut delete = None;
        for (key, s) in &self.cfg.scenes {
            ui.row()
                .w_fill()
                .items_center()
                .p(14)
                .bg(card_bg)
                .rounded_lg()
                .gap(10)
                .children(|ui| {
                    ui.text(key);
                    ui.spacer();
                    if action(ui, I::Play, t("应用")) {
                        apply = Some(s.clone());
                    }
                    if action(ui, I::Trash, t("删除")) {
                        delete = Some(key.clone());
                    }
                });
        }
        if let Some(s) = apply {
            self.nav.discard_custom(None);
            self.cfg.apply(s)
        }
        if let Some(k) = delete {
            self.cfg.scenes.remove(&k);
        }
    }
}
