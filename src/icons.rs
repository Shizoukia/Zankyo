use super::*;

const SYMBOLS: [I; 15] = [
    I::PlaySquare,
    I::MessageCircle,
    I::Music,
    I::Usb,
    I::Mic,
    I::Headphones,
    I::VolumeHigh,
    I::Video,
    I::Monitor,
    I::Globe,
    I::Bell,
    I::Star,
    I::Heart,
    I::MusicNote,
    I::Bookmark,
];

impl Config {
    pub fn track_theme(&self, theme: Theme, track: usize) -> Theme {
        match self.track_colors.get(&track) {
            Some(&rgb) => theme.with_accent(Color::hex(rgb)),
            None => theme,
        }
    }

    pub fn color_menu(&mut self, ui: &mut Ui, track: usize) {
        ui.menu_label(t("通道颜色"));
        ui.row().gap(3).px(6).py(4).children(|ui| {
            for rgb in panels::ACCENTS {
                let color = Color::hex(rgb);
                let selected = self.track_colors.get(&track) == Some(&rgb);
                let swatch = ui
                    .canvas(23, 24)
                    .focusable()
                    .aria_role(cpui::accesskit::Role::Button)
                    .aria_label(format!("#{rgb:06X}"))
                    .paint(|p| {
                        let center = (11.5, 12.);
                        p.rounded(Rect::new(3.5, 4., 16., 16.), 8., color);
                        if selected || p.response().hovered() || p.response().focused() {
                            p.circle(center, 10., 1.5, p.theme().foreground);
                        }
                    });
                #[cfg(test)]
                if rgb == panels::ACCENTS[1] {
                    COLOR_SWATCH.set(swatch.rect());
                }
                if swatch.clicked()
                    || ui.key_pressed_on(&swatch, cpui::Key::Enter)
                    || ui.key_pressed_on(&swatch, cpui::Key::Space)
                {
                    self.track_colors.insert(track, rgb);
                }
            }
        });
        if ui.menu_item(t("跟随主题色")).icon(I::RotateCcw).clicked() {
            self.track_colors.remove(&track);
        }
    }

    pub fn track_icon(&self, track: usize) -> I {
        self.icons
            .get(&track)
            .and_then(|name| SYMBOLS.iter().copied().find(|icon| icon.name() == name))
            .unwrap_or_else(|| {
                if track < 6 {
                    NAV[track].1
                } else if self.microphone(track).is_some() {
                    I::Mic
                } else {
                    I::Volume
                }
            })
    }

    pub fn icon_picker(&mut self, ui: &mut Ui, track: usize) {
        let chosen = self.track_icon(track);
        let mut style = self.track_theme(ui.theme(), track).with_font_size(19);
        style.foreground = style.accent;
        let trigger = ui.with_theme(style, |ui| {
            ui.button(t("更换图标"))
                .icon(chosen)
                .icon_only()
                .ghost()
                .tooltip(t("更换图标"))
                .response()
        });
        #[cfg(test)]
        ICON_HITS.with_borrow_mut(|h| h[0] = trigger.rect());
        ui.popover(&trigger).w(211).children(|ui| {
            ui.grid_cols(5).w_fill().gap(4).children(|ui| {
                for symbol in SYMBOLS {
                    let button = ui
                        .button(symbol.name())
                        .icon(symbol)
                        .icon_only()
                        .tooltip(symbol.name());
                    let result = if symbol == chosen {
                        button
                    } else {
                        button.ghost()
                    }
                    .response();
                    #[cfg(test)]
                    if symbol == I::Star {
                        ICON_HITS.with_borrow_mut(|h| h[1] = result.rect());
                    }
                    if result.clicked() {
                        self.icons.insert(track, symbol.name().to_owned());
                        ui.close_popover();
                    }
                }
            });
            ui.separator();
            if ui
                .button(t("还原"))
                .icon(I::RotateCcw)
                .ghost()
                .w_fill()
                .clicked()
            {
                self.icons.remove(&track);
                ui.close_popover();
            }
        });
    }
}
