use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Balance {
    pub pair: [usize; 2],
    pub balance: i16,
}

impl Balance {
    pub fn gain(&self, track: usize) -> f32 {
        let pan = f32::from(self.balance.clamp(-100, 100)) / 100.;
        let loss = if self.pair[0] == track {
            pan
        } else if self.pair[1] == track {
            -pan
        } else {
            return 1.;
        };
        let loss = loss.max(0.);
        (1. - loss) / (1. + loss)
    }
}

pub fn migrate(doc: &mut serde_json::Value) {
    if let Some(scenes) = doc.get_mut("scenes").and_then(|v| v.as_object_mut()) {
        for scene in scenes.values_mut() {
            migrate(scene);
        }
    }
    if let Some(obj) = doc.as_object_mut()
        && !obj.contains_key("balances")
        && let Some(pair) = obj.remove("pair")
    {
        let balance = obj.remove("balance").unwrap_or_else(|| 0.into());
        obj.insert(
            "balances".into(),
            serde_json::json!([{"pair":pair,"balance":balance}]),
        );
    }
}

pub fn valid(groups: &[Balance], n: usize) -> bool {
    let mut seen = BTreeSet::new();
    groups.iter().all(|group| {
        let [a, b] = group.pair;
        a != b
            && a.min(b) > 0
            && a.max(b) < n
            && (-100..=100).contains(&group.balance)
            && seen.insert((a.min(b), a.max(b)))
    })
}

const COLS: usize = 6;
#[derive(Debug, PartialEq)]
struct Span {
    index: usize,
    start: usize,
    end: usize,
    reverse: bool,
}

fn layout(order: &[usize], balances: &[Balance], row: usize) -> Vec<Vec<Span>> {
    let mut spans = Vec::new();
    for (index, g) in balances.iter().enumerate() {
        let [Some(a), Some(b)] = g.pair.map(|track| order.iter().position(|&v| v == track)) else {
            continue;
        };
        let (first, last) = (a.min(b), a.max(b));
        if last / COLS != row {
            continue;
        }
        let (start, end) = if first / COLS == row {
            (first % COLS, last % COLS + 1)
        } else {
            let left = (last % COLS).min(COLS - 2);
            (left, left + 2)
        };
        spans.push(Span {
            index,
            start,
            end,
            reverse: a > b,
        });
    }
    spans.sort_by_key(|s| (s.start, s.end));
    let mut rows: Vec<Vec<Span>> = Vec::new();
    for span in spans {
        if let Some(line) = rows
            .iter_mut()
            .find(|line| line.last().is_some_and(|s| s.end <= span.start))
        {
            line.push(span);
        } else {
            rows.push(vec![span]);
        }
    }
    rows
}

pub struct Cable(pub usize);

impl Mixer {
    pub fn connect(&mut self, a: usize, b: usize) {
        self.pending_link = None;
        if a != b
            && a.min(b) > 0
            && a.max(b) < self.cfg.chains.len()
            && !self
                .cfg
                .balances
                .iter()
                .any(|g| g.pair.contains(&a) && g.pair.contains(&b))
        {
            self.cfg.balances.push(Balance {
                pair: [a, b],
                balance: 0,
            });
        }
    }

    pub fn port(&mut self, ui: &mut Ui, i: usize) {
        let selected = self.pending_link == Some(i);
        let active = selected || self.cfg.balances.iter().any(|g| g.pair.contains(&i));
        let hint = t("拖到另一通道以连接");
        let r = ui
            .canvas(cpui::Sizing::FILL, 18)
            .focusable()
            .aria_role(cpui::accesskit::Role::Button)
            .aria_label(hint)
            .paint(|p| {
                let x = p.size().0 * 0.5;
                let hover = p.response().hovered() || p.response().focused();
                let color = if active || hover {
                    p.theme().accent
                } else {
                    p.theme().muted_foreground
                };
                if hover || selected {
                    p.rounded(Rect::new(x - 20., 0., 40., 18.), 9., color.alpha(0.14));
                }
                p.line((x - 13., 9.), (x - 5., 9.), 1.4, color);
                p.line((x + 5., 9.), (x + 13., 9.), 1.4, color);
                p.circle((x, 9.), 4.6, 1.5, color);
                if active {
                    p.rounded(Rect::new(x - 2., 7., 4., 4.), 2., color);
                }
            });
        #[cfg(test)]
        if i < 6 {
            PORTS.with_borrow_mut(|h| h[i] = r.rect());
        }
        if r.hovered() {
            ui.set_cursor(cpui::CursorIcon::Pointer);
        }
        if ui.drag_source(&r, || Cable(i)) {
            self.pending_link = None;
            if let Some((tx, ty)) = ui.pointer() {
                let rect = r.rect();
                let (x, y) = (rect.x + rect.w * 0.5, rect.y + 9.);
                let (left, top) = (x.min(tx) - 4., y.min(ty) - 4.);
                let (w, h) = ((x - tx).abs() + 8., (y - ty).abs() + 8.);
                ui.overlay(cpui::Place::At(left, top))
                    .w(w)
                    .h(h)
                    .children(|ui| {
                        ui.canvas(w, h).pointer_events_none().paint(|p| {
                            let ink = p.theme().accent;
                            p.line((x - left, y - top), (tx - left, ty - top), 2., ink);
                            p.circle((tx - left, ty - top), 3., 1.8, ink);
                        });
                    });
            }
        } else if r.clicked()
            || ui.key_pressed_on(&r, cpui::Key::Enter)
            || ui.key_pressed_on(&r, cpui::Key::Space)
        {
            if let Some(from) = self.pending_link.take() {
                self.connect(from, i);
            } else {
                self.pending_link = Some(i);
            }
        }
        if ui.drag_payload::<Cable>().is_none() {
            ui.tooltip(&r, hint);
        }
        if let Some(Cable(from)) = ui.drop_target::<Cable>(&r).drop() {
            self.connect(from, i);
        }
    }
    pub fn balance_rows(&mut self, ui: &mut Ui, row: usize) {
        let mut remove = None;
        for line in layout(&self.cfg.order, &self.cfg.balances, row) {
            let mut col = 0;
            for span in line {
                if span.start > col {
                    ui.column()
                        .col_span((span.start - col) as u32)
                        .children(|_| {});
                }
                col = span.end;
                let index = span.index;
                let group = self.cfg.balances[index];
                let [mut l, mut r] = group.pair;
                let direction = if span.reverse {
                    std::mem::swap(&mut l, &mut r);
                    -1
                } else {
                    1
                };
                let mut value = -group.balance * direction;
                let left = (100 + value) / 2;
                let theme = ui.theme();
                let mut slider = self.cfg.track_theme(theme, l);
                let right_color = self.cfg.track_theme(theme, r).accent;
                slider.muted = if right_color == slider.accent {
                    right_color.mix(theme.surface, 0.60)
                } else {
                    right_color
                };
                ui.column()
                    .col_span((span.end - span.start) as u32)
                    .w_fill()
                    .gap(1)
                    .px(8)
                    .py(3)
                    .rounded(9)
                    .bg(theme.surface.mix(theme.accent, 0.055))
                    .children(|ui| {
                        if self
                            .cfg
                            .order
                            .chunks(COLS)
                            .nth(row)
                            .is_some_and(|line| line.contains(&l) && line.contains(&r))
                        {
                            ui.canvas(cpui::Sizing::FILL, 6)
                                .pointer_events_none()
                                .paint(|p| {
                                    let w = p.size().0;
                                    let x = (w + 22.) / (2. * (span.end - span.start) as f32) - 11.;
                                    let a = slider.accent.alpha(0.75);
                                    let b = slider.muted.alpha(0.75);
                                    p.line((x, 0.), (x, 4.), 1.5, a);
                                    p.line((x, 4.), (w / 2., 4.), 1.5, a);
                                    p.line((w / 2., 4.), (w - x, 4.), 1.5, b);
                                    p.line((w - x, 4.), (w - x, 0.), 1.5, b);
                                });
                        }
                        ui.row().w_fill().items_center().gap(4).children(|ui| {
                            ui.text(self.cfg.track_name(l))
                                .text_size(12)
                                .font_semibold()
                                .truncate();
                            ui.spacer();
                            if ui
                                .button(t("居中"))
                                .small()
                                .icon(I::RotateCcw)
                                .ghost()
                                .icon_only()
                                .tooltip(t("居中"))
                                .clicked()
                            {
                                value = 0;
                            }
                            if ui
                                .button(t("断开连接"))
                                .small()
                                .ghost()
                                .icon(I::Unlink)
                                .icon_only()
                                .tooltip(t("断开连接"))
                                .clicked()
                            {
                                remove = Some(index);
                            }
                            ui.spacer();
                            ui.text(self.cfg.track_name(r))
                                .text_size(12)
                                .font_semibold()
                                .truncate();
                        });
                        ui.row().w_fill().items_center().gap(6).children(|ui| {
                            if ui
                                .button(format!("{left}%"))
                                .w(44)
                                .small()
                                .ghost()
                                .tooltip(t("偏向此通道"))
                                .clicked()
                            {
                                value = 30;
                            }
                            ui.with_theme(slider, |ui| {
                                let bar = ui
                                    .slider(&mut value, -100..=100)
                                    .step(2)
                                    .w_fill()
                                    .aria_label(format!(
                                        "{} / {}",
                                        self.cfg.track_name(l),
                                        self.cfg.track_name(r)
                                    ))
                                    .response();
                                #[cfg(test)]
                                if index == 0 {
                                    BALANCE_BAR.set(bar.rect());
                                }
                                #[cfg(not(test))]
                                let _ = bar;
                            });
                            if ui
                                .button(format!("{}%", 100 - left))
                                .w(44)
                                .small()
                                .ghost()
                                .tooltip(t("偏向此通道"))
                                .clicked()
                            {
                                value = -30;
                            }
                        });
                    });
                self.cfg.balances[index].balance = -value * direction;
            }
            if col < COLS {
                ui.column().col_span((COLS - col) as u32).children(|_| {});
            }
        }
        if let Some(i) = remove {
            self.cfg.balances.remove(i);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/balance.rs"]
mod tests;
