use super::*;

pub const RAIL: f32 = 50.;
pub const FULL: u16 = 178;
pub const MIN_LABELS: u16 = 120;

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Location {
    pub page: usize,
    pub tab: usize,
}

#[derive(Default)]
pub struct Navigation {
    pub current: Location,
    past: Vec<Location>,
    future: Vec<Location>,
    transition: Option<(Instant, f32)>,
    pub selection: Option<BTreeSet<usize>>,
}

impl Navigation {
    pub fn visit(&mut self, page: usize, tab: usize) {
        let dest = Location { page, tab };
        if dest == self.current {
            return;
        }
        if self.past.len() == 100 {
            self.past.remove(0);
        }
        self.past.push(self.current);
        self.future.clear();
        self.go(dest, 1.);
    }
    fn go(&mut self, dest: Location, direction: f32) {
        self.current = dest;
        self.selection = None;
        self.transition = Some((Instant::now(), direction));
    }
    fn back(&mut self) {
        if let Some(dest) = self.past.pop() {
            self.future.push(self.current);
            self.go(dest, -1.);
        }
    }
    fn forward(&mut self) {
        if let Some(dest) = self.future.pop() {
            self.past.push(self.current);
            self.go(dest, 1.);
        }
    }
    pub fn discard_custom(&mut self, removed: Option<usize>) {
        self.selection = None;
        let update = |loc: &mut Location| {
            let Some(id) = removed else {
                return loc.page < NAV.len();
            };
            if loc.page == id {
                return false;
            }
            if loc.page > id {
                loc.page -= 1;
            }
            true
        };
        self.past.retain_mut(update);
        self.future.retain_mut(update);
        if !update(&mut self.current) {
            self.go(Location::default(), -1.);
            if self.past.last() == Some(&self.current) {
                self.past.pop();
            }
        }
    }
    pub fn motion(&mut self, ui: &mut Ui) -> (f32, f32) {
        if let Some((start, dir)) = self.transition {
            let time = start.elapsed().as_secs_f32();
            if time < 0.17 && ui.theme().motion_enabled(cpui::MotionEffect::Feedback) {
                let rest = (1. - time / 0.17).powi(3);
                ui.request_repaint();
                return (dir * rest * 18., 1. - 0.38 * rest);
            }
            self.transition = None;
        }
        (0., 1.)
    }
    pub fn controls(&mut self, ui: &mut Ui) {
        let mut button = |icon: I, label: &str, disabled| {
            let result = ui
                .button(label)
                .icon(icon)
                .icon_only()
                .ghost()
                .tooltip(label)
                .disabled(disabled)
                .response();
            #[cfg(test)]
            NAV_HITS.with_borrow_mut(|h| {
                h[usize::from(matches!(icon, I::ChevronRight))] = result.rect()
            });
            result.clicked()
        };
        let back = button(I::ChevronLeft, t("后退"), self.past.is_empty());
        let forward = button(I::ChevronRight, t("前进"), self.future.is_empty());
        if back || ui.back_pressed() {
            self.back();
        } else if forward || ui.forward_pressed() {
            self.forward();
        }
    }
    fn item(
        &mut self,
        ui: &mut Ui,
        id: usize,
        name: &str,
        icon: I,
        compact: bool,
    ) -> cpui::Response {
        let active = self.current.page == id;
        let mut theme = ui.theme().with_font_size(14);
        let ink = theme.foreground;
        let accent = theme.accent;
        theme.row_height = 34.;
        theme.radius_sm = 8.;
        if active {
            theme.muted = theme
                .background
                .mix(accent, if theme.is_dark() { 0.23 } else { 0.15 });
            theme.foreground = ink.mix(accent, 0.25);
        } else if !compact {
            theme.muted = Color::hex(if theme.is_dark() { 0x454545 } else { 0xe2e2e2 });
        }
        let response = ui.with_theme(theme, |ui| {
            if compact {
                let mut rail = theme;
                rail.radius = 18.;
                rail.secondary = theme.muted;
                rail.secondary_foreground = theme.foreground;
                ui.with_theme(rail, |ui| {
                    ui.row().w_fill().center().children(|ui| {
                        let b = ui.button(name).icon(icon).icon_only().tooltip(name);
                        if active {
                            b.response()
                        } else {
                            b.ghost().response()
                        }
                    })
                })
            } else {
                let mut page = self.current.page;
                ui.sidebar_item(&mut page, id, name)
                    .icon(icon)
                    .tooltip(name)
                    .response()
            }
        });
        if response.clicked() || response.changed() {
            self.visit(id, 0);
        }
        response
    }
}

struct SidebarTrack(usize);

fn add_button(ui: &mut Ui, label: &str) -> cpui::Response {
    let mut style = ui.theme().with_font_size(11);
    style.foreground = style.muted_foreground;
    ui.with_theme(style, |ui| {
        ui.button(label)
            .small()
            .icon(I::Plus)
            .icon_only()
            .tooltip(label)
            .ghost()
            .response()
    })
}

impl Mixer {
    pub fn remove_tracks(&mut self, tracks: &BTreeSet<usize>) {
        for &i in tracks.iter().rev() {
            if !(6..self.cfg.chains.len()).contains(&i) {
                continue;
            }
            self.cfg.remove_track(i);
            self.nav.discard_custom(Some(track_page(i)));
        }
        self.pending_link = None;
        self.add_for = None;
        self.save_for = None;
        self.nav.selection = None;
    }

    fn sidebar_tracks(&mut self, ui: &mut Ui, compact: bool, inputs: bool) {
        let tracks: Vec<_> = self
            .cfg
            .order
            .iter()
            .copied()
            .filter(|&i| i != 0 && self.cfg.microphone(i).is_some() == inputs)
            .collect();
        for (pos, &i) in tracks.iter().enumerate() {
            let name = self.cfg.track_name(i).to_owned();
            let theme = self.cfg.track_theme(ui.theme(), i);
            let item = ui.with_theme(theme, |ui| {
                self.nav
                    .item(ui, track_page(i), &name, self.cfg.track_icon(i), compact)
            });
            #[cfg(test)]
            SIDEBAR_TRACKS.with_borrow_mut(|items| {
                items.insert(i, item.rect());
            });
            if ui.drag_source(&item, || SidebarTrack(i)) {
                ui.drag_preview(|ui| {
                    ui.badge(&name);
                });
            }
            if let Some(SidebarTrack(from)) = ui.drop_target::<SidebarTrack>(&item).drop()
                && tracks.contains(&from)
            {
                self.cfg.move_card(from, i);
            }
            let mut delete = false;
            ui.context_menu(&item).children(|ui| {
                if ui.menu_item(t("通道设置")).icon(I::Settings).clicked() {
                    self.nav.visit(track_page(i), 0);
                }
                self.cfg.color_menu(ui, i);
                ui.menu_separator();
                for (label, icon, target) in [
                    ("置顶", I::ArrowUp, 0),
                    ("上移", I::ChevronUp, pos.saturating_sub(1)),
                    ("下移", I::ChevronDown, pos + 1),
                ] {
                    if ui
                        .menu_item(t(label))
                        .icon(icon)
                        .disabled(target == pos || target >= tracks.len())
                        .clicked()
                        && let Some(&to) = tracks.get(target)
                    {
                        self.cfg.move_card(i, to);
                    }
                }
                if i >= 6 {
                    ui.menu_separator();
                    let remove = ui.menu_item(t("删除")).icon(I::Trash).danger().response();
                    #[cfg(test)]
                    DELETE_TRACK.set(remove.rect());
                    delete = remove.clicked();
                }
            });
            if delete {
                self.remove_tracks(&BTreeSet::from([i]));
                break;
            }
        }
    }

    pub fn navigation(&mut self, ui: &mut Ui, compact: bool) {
        let mut theme = ui.theme();
        theme.background = chrome(theme);
        ui.with_theme(theme, |ui| {
            ui.column()
                .fill()
                .pl(9)
                .pr(if compact { 4 } else { 9 })
                .pb(9)
                .gap(5)
                .children(|ui| {
                    self.nav.item(ui, 0, t(NAV[0].0), I::Layers, compact);
                    ui.column()
                        .w_fill()
                        .px(5)
                        .py(5)
                        .children(|ui| ui.separator());
                    ui.scroll()
                        .scrollbar(if compact {
                            cpui::Scrollbar::Never
                        } else {
                            cpui::Scrollbar::Scroll
                        })
                        .fill()
                        .children(|ui| {
                            ui.column().w_fill().gap(3).children(|ui| {
                                for inputs in [true, false] {
                                    if !inputs {
                                        ui.column()
                                            .w_fill()
                                            .px(5)
                                            .py(6)
                                            .children(|ui| ui.separator());
                                    }
                                    if compact {
                                        self.sidebar_tracks(ui, true, inputs);
                                    }
                                    ui.row().w_fill().h(26).items_center().children(|ui| {
                                        if !compact {
                                            ui.text(t(if inputs { "输入" } else { "输出" }))
                                                .ml(10)
                                                .text_size(12)
                                                .font_semibold()
                                                .muted();
                                        }
                                        ui.spacer();
                                        let add = add_button(
                                            ui,
                                            t(if inputs {
                                                "新建麦克风"
                                            } else {
                                                "新建输出通道"
                                            }),
                                        );
                                        #[cfg(test)]
                                        if inputs {
                                            ADD_INPUT.set(add.rect());
                                        } else {
                                            ADD_OUTPUT.set(add.rect());
                                        }
                                        if compact {
                                            ui.spacer();
                                        }
                                        if add.clicked() {
                                            let i = if inputs {
                                                self.cfg.add_microphone()
                                            } else {
                                                self.cfg.add_track()
                                            };
                                            self.nav.visit(track_page(i), 0);
                                        }
                                    });
                                    if !compact {
                                        self.sidebar_tracks(ui, false, inputs);
                                    }
                                }
                            });
                        });
                    ui.column()
                        .w_fill()
                        .px(5)
                        .py(5)
                        .children(|ui| ui.separator());
                    for i in [6, 8, 7] {
                        let (label, icon) = NAV[i];
                        self.nav.item(ui, i, t(label), icon, compact);
                    }
                });
        });
    }
}

pub fn chrome(theme: Theme) -> Color {
    if theme.is_dark() {
        Color::hex(0x2b2b2b)
    } else {
        Color::hex(0xe8e8e8)
    }
}

#[cfg(test)]
#[path = "../tests/unit/navigation.rs"]
mod tests;
