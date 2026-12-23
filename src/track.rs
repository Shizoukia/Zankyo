use super::*;

impl Mixer {
    pub(super) fn detail(&mut self, ui: &mut Ui) {
        let card_bg = panels::card_color(ui.theme());
        let i = if self.nav.current.page >= 9 {
            self.nav.current.page - 3
        } else {
            self.nav.current.page
        };
        let mic = self.cfg.microphone(i).is_some();
        if i >= 6 {
            let mut delete = false;
            ui.row().w_fill().gap(12).items_center().children(|ui| {
                ui.text_input(&mut self.cfg.custom[i - 6])
                    .w_fill()
                    .placeholder(t(if mic {
                        "麦克风名称"
                    } else {
                        "输出名称"
                    }));
                delete = action(
                    ui,
                    I::Trash,
                    t(if mic {
                        "删除麦克风"
                    } else {
                        "删除输出"
                    }),
                );
            });
            if delete {
                self.remove_tracks(&BTreeSet::from([i]));
                return;
            }
        }
        #[cfg(not(windows))]
        if i >= 6 && !mic {
            ui.row().w_fill().gap(10).items_center().children(|ui| {
                let mut system = self.cfg.system_tracks.contains_key(&i);
                let free = self.cfg.free_channel();
                if ui
                    .segmented(&mut system)
                    .aria_label(t("分流方式"))
                    .children(|g| {
                        g.item(false, t("软件分流")).icon(I::GitBranch);
                        g.item(true, t("系统设备")).icon(I::Headphones);
                    })
                {
                    if !system {
                        self.cfg.unlink_device(i);
                    } else if let Some(ch) = free {
                        self.cfg.system_tracks.insert(i, ch);
                    }
                }
                if let Some(ch) = self.cfg.channel(i) {
                    let ready = self.state.channels.0.get(&ch).is_some_and(|pair| {
                        !pair.playback.is_empty() && !pair.recording.is_empty()
                    });
                    ui.text(t(if ready { "已连接" } else { "设备离线" }))
                        .muted();
                } else if free.is_none() {
                    ui.text(t("自定义系统设备已达上限")).muted();
                }
            });
        }
        if mic {
            self.mic(ui, i);
        } else {
            ui.column()
                .w_fill()
                .rounded_lg()
                .bg(card_bg)
                .bordered()
                .children(|ui| {
                    ui.row()
                        .w_fill()
                        .items_center()
                        .px(16)
                        .py(11)
                        .gap(14)
                        .children(|ui| {
                            ui.icon(I::VolumeHigh);
                            ui.text(t("通道音量")).text_size(14).font_semibold();
                            if let Some(channel) = self.cfg.channel(i) {
                                ui.badge(self.state.channel_label(&self.cfg, channel));
                            }
                            ui.progress(f64::from(*self.levels.get(i).unwrap_or(&0)) / 100.)
                                .w_fill();
                        });
                    for stream in [false, true] {
                        ui.separator();
                        ui.row()
                            .w_fill()
                            .items_center()
                            .px(16)
                            .py(9)
                            .gap(14)
                            .children(|ui| {
                                let b = if stream {
                                    &mut self.cfg.stream
                                } else {
                                    &mut self.cfg.outputs[0]
                                };
                                ui.icon(if stream { I::Send } else { I::Headphones });
                                ui.text(if stream { "Stream" } else { t("监听") });
                                ui.spacer();
                                let id = if b.device == "default" {
                                    &self.state.default_device
                                } else {
                                    &b.device
                                };
                                let device = if !b.connected() || id.is_empty() {
                                    t("关闭")
                                } else if stream
                                    && id == Channel::Stream.name()
                                    && self.state.channels.send(Channel::Stream).is_some()
                                {
                                    self.state.send_label(Channel::Stream)
                                } else {
                                    self.state
                                        .outputs
                                        .iter()
                                        .find(|(key, _)| key == id)
                                        .map_or(t("设备离线"), |(_, name)| name.as_str())
                                };
                                if ui
                                    .button(device)
                                    .small()
                                    .ghost()
                                    .tooltip(t("输出设备"))
                                    .clicked()
                                {
                                    self.nav.visit(6, 0);
                                }
                                ui.slider(&mut b.level[i], 0..=100).w(200);
                                ui.text(format!("{}%", b.level[i]));
                                mute_icon(ui, &mut b.mute[i], false);
                            });
                    }
                });
            let assigned: Vec<_> = self
                .state
                .apps
                .iter()
                .filter(|(id, _)| {
                    self.state.routed.get(*id).map_or_else(
                        || self.cfg.apps.get(*id) == Some(&i),
                        |channels| self.cfg.channel(i).is_some_and(|ch| channels.contains(&ch)),
                    )
                })
                .collect();
            ui.column()
                .w_fill()
                .rounded_lg()
                .bg(card_bg)
                .bordered()
                .children(|ui| {
                    ui.row()
                        .w_fill()
                        .px(16)
                        .py(11)
                        .items_center()
                        .gap(10)
                        .children(|ui| {
                            ui.icon(I::Layers);
                            ui.text(t("关联应用")).text_size(14).font_semibold();
                            ui.badge(assigned.len());
                            ui.spacer();
                            let options: Vec<_> =
                                std::iter::once((String::new(), t("待分配").to_owned()))
                                    .chain(
                                        self.state
                                            .apps
                                            .iter()
                                            .filter(|(k, _)| {
                                                !self.cfg.apps.contains_key(*k)
                                                    && !self.state.routed.contains_key(*k)
                                            })
                                            .map(|(id, n)| (id.clone(), n.clone())),
                                    )
                                    .collect();
                            let mut id = String::new();
                            if ui.select(&mut id, &options).w(190).changed() && !id.is_empty() {
                                self.cfg.apps.insert(id, i);
                            }
                            if action(ui, I::GitBranch, t("应用路由")) {
                                self.nav.visit(0, 1);
                            }
                        });
                    for (id, name) in assigned {
                        ui.separator();
                        ui.row()
                            .w_fill()
                            .px(16)
                            .py(8)
                            .items_center()
                            .gap(10)
                            .children(|ui| {
                                ui.icon(I::Music);
                                ui.text(name);
                                ui.spacer();
                                if self.state.routed.contains_key(id) {
                                    if let Some(channel) = self.cfg.channel(i) {
                                        ui.badge(self.cfg.channel_name(channel));
                                    }
                                    return;
                                }
                                let mut v = *self.cfg.volumes.get(id).unwrap_or(&100);
                                if ui.slider(&mut v, 0..=100).w(175).changed() {
                                    self.cfg.volumes.insert(id.clone(), v);
                                }
                                ui.text(format!("{v}%"));
                                if action(ui, I::Unlink, t("移除")) {
                                    self.cfg.apps.remove(id);
                                }
                            });
                    }
                });
        }
        self.effects(ui, i);
    }
    fn effects(&mut self, ui: &mut Ui, i: usize) {
        let card_bg = panels::card_color(ui.theme());
        let mut selected = self.cfg.label(i).to_owned();
        let mut choices: Vec<_> = PRESETS
            .iter()
            .map(|(n, _)| (n.to_string(), t(n).to_owned()))
            .chain(self.cfg.saved.keys().map(|s| (s.clone(), s.clone())))
            .collect();
        if !choices.iter().any(|(key, _)| key == &selected) {
            choices.push((selected.clone(), t(&selected).to_owned()));
        }
        ui.row().w_fill().gap(10).items_center().children(|ui| {
            ui.text(t("效果链")).text_size(15).font_semibold();
            ui.badge(self.cfg.chains[i].len());
            ui.spacer();
            ui.icon(I::Bookmark).tooltip(t("当前预设"));
            if ui.select(&mut selected, &choices).w(160).changed() {
                if let Some(j) = PRESETS.iter().position(|(n, _)| *n == selected) {
                    self.cfg.chains[i] = preset(j)
                } else if let Some(c) = self.cfg.saved.get(&selected) {
                    self.cfg.chains[i] = c.clone();
                }
            }
            if self.cfg.saved.contains_key(&selected) && action(ui, I::Trash, t("删除预设")) {
                self.cfg.saved.remove(&selected);
            }
            if action(ui, I::Save, t("另存预设")) {
                self.save_for = if self.save_for == Some(i) {
                    None
                } else {
                    Some(i)
                };
                self.name.clear();
            }
            if ui.button(t("添加效果")).icon(I::Plus).primary().clicked() {
                self.add_for = if self.add_for == Some(i) {
                    None
                } else {
                    self.plugins = plugins::scan(&self.cfg.vst_sources);
                    Some(i)
                };
            }
        });
        if self.save_for == Some(i) {
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                let submitted = ui
                    .text_input(&mut self.name)
                    .w_fill()
                    .placeholder(t("新预设名称"))
                    .submitted();
                if action(ui, I::Check, t("另存预设")) || submitted {
                    let key = self.name.trim();
                    if !key.is_empty()
                        && key != "自定义"
                        && !PRESETS.iter().any(|(n, _)| *n == key)
                        && !self.cfg.saved.contains_key(key)
                    {
                        self.cfg
                            .saved
                            .insert(key.to_owned(), self.cfg.chains[i].clone());
                        self.name.clear();
                        self.save_for = None;
                        self.error.clear();
                    } else {
                        self.error = t("请填写未使用的预设名称").to_owned();
                    }
                }
                if action(ui, I::Close, t("取消")) {
                    self.save_for = None;
                    self.error.clear();
                }
            });
        }
        let chain = &mut self.cfg.chains[i];
        if self.add_for == Some(i) {
            ui.grid_cols(3).gap(7).w_fill().children(|ui| {
                for (kind, label) in FX.iter().enumerate() {
                    if ui
                        .button(t(label))
                        .icon(I::Plus)
                        .w_fill()
                        .outline()
                        .clicked()
                    {
                        chain.push(Effect {
                            plugin: None,
                            kind,
                            enabled: true,
                            amount: 50,
                        });
                        self.add_for = None;
                    }
                }
            });
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.text("VST3").font_semibold();
                ui.badge(self.plugins.len());
                if action(ui, I::RotateCcw, t("重新扫描")) {
                    self.plugins = plugins::scan(&self.cfg.vst_sources);
                }
                if self.plugins.is_empty() {
                    ui.text(t("未发现 VST3 效果器")).muted();
                } else {
                    let mut selected = 0usize;
                    let options: Vec<_> = std::iter::once((0, t("选择插件").to_owned()))
                        .chain(
                            self.plugins
                                .iter()
                                .enumerate()
                                .map(|(n, p)| (n + 1, plugins::name(p).to_owned())),
                        )
                        .collect();
                    if ui.select(&mut selected, &options).w(264).changed() && selected > 0 {
                        chain.push(plugins::insert(&self.plugins[selected - 1]));
                        self.add_for = None;
                    }
                }
                ui.spacer();
                let folder = ui
                    .button(t("添加文件夹"))
                    .icon(I::Folder)
                    .outline()
                    .clicked();
                let file = ui.button(t("添加插件")).icon(I::Plus).primary().clicked();
                if (folder || file)
                    && let Some(p) = plugins::pick(folder)
                {
                    self.cfg.vst_sources.insert(p.clone());
                    self.plugins = plugins::scan(&self.cfg.vst_sources);
                    if self.plugins.contains(&p) {
                        chain.push(plugins::insert(&p));
                        self.add_for = None;
                    }
                }
            });
        }
        if chain.is_empty() {
            if self.add_for != Some(i) {
                ui.row()
                    .w_fill()
                    .p(18)
                    .rounded_lg()
                    .bg(card_bg)
                    .bordered()
                    .items_center()
                    .gap(12)
                    .children(|ui| {
                        ui.icon(I::Music);
                        ui.text(t("原声直通")).muted();
                        ui.spacer();
                        for j in [1, 2, 3] {
                            if ui.button(t(PRESETS[j].0)).small().ghost().clicked() {
                                *chain = preset(j);
                            }
                        }
                    });
            }
            return;
        }
        let mut reorder = None;
        let mut remove = None;
        ui.column()
            .w_fill()
            .bg(card_bg)
            .bordered()
            .rounded_lg()
            .children(|ui| {
                for (j, fx) in chain.iter_mut().enumerate() {
                    if j != 0 {
                        ui.separator();
                    }
                    ui.row()
                        .w_fill()
                        .px(12)
                        .py(10)
                        .gap(12)
                        .items_center()
                        .children(|ui| {
                            let r = ui
                                .button(
                                    fx.plugin
                                        .as_deref()
                                        .map(plugins::name)
                                        .unwrap_or_else(|| t(FX[fx.kind])),
                                )
                                .icon(I::GripVertical)
                                .ghost()
                                .w(138)
                                .response();
                            ui.drag_source(&r, || j);
                            if let Some(src) = ui.drop_target::<usize>(&r).drop() {
                                reorder = Some((src, j));
                            }
                            if fx.plugin.is_some() {
                                ui.text("VST3 · Wet").muted().text_size(12);
                            }
                            ui.slider(&mut fx.amount, 0..=100)
                                .w_fill()
                                .disabled(!fx.enabled);
                            if fx.kind == 1 && fx.plugin.is_none() {
                                ui.text(format!("{:.1} dB", dsp::gate_db(fx.amount)))
                                    .tooltip(t("门限越低，越容易收进轻声"));
                            } else {
                                ui.text(format!("{}%", fx.amount));
                            }
                            ui.switch(&mut fx.enabled, "").aria_label(t("启用"));
                            if action(ui, I::Trash, t("移除")) {
                                remove = Some(j);
                            }
                        });
                }
            });
        if let Some(j) = remove {
            chain.remove(j);
        } else if let Some((a, b)) = reorder
            && a < chain.len()
        {
            let item = chain.remove(a);
            chain.insert(b, item);
        }
    }
}
