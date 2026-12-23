use super::*;
use cpui::Bitmap;
use std::{process::Command, sync::LazyLock};

pub static ICON: LazyLock<Bitmap> = LazyLock::new(|| {
    Bitmap::from_png(include_bytes!("../assets/Zankyo.png")).expect("Zankyo icon")
});
static AVATAR: LazyLock<Bitmap> = LazyLock::new(|| {
    Bitmap::from_png(include_bytes!("../assets/Shizoukia.png")).expect("Shizoukia avatar")
});

const BUILD: &str = env!("ZANKYO_BUILD_DATE");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const EMAIL: &str = "im@shizoukia.dev";

fn heading(ui: &mut Ui, title: &str) {
    ui.text(t(title)).font_semibold().text_size(15);
    ui.separator();
}

impl Mixer {
    fn open_link(&mut self, target: &'static str) {
        #[cfg(target_os = "macos")]
        let opener = "open";
        #[cfg(target_os = "linux")]
        let opener = "xdg-open";
        #[cfg(windows)]
        let opener = "explorer.exe";
        if let Err(e) = Command::new(opener).arg(target).spawn() {
            self.error = e.to_string();
        }
    }

    pub fn about(&mut self, ui: &mut Ui) {
        let bg = panels::card_color(ui.theme());
        let version = if VERSION == "0.1.0-pre.1" {
            "0.1 Pre-Release"
        } else {
            VERSION
        };
        ui.column().w_fill().gap(14).children(|ui| {
            ui.column().w_fill().gap(10).children(|ui| {
                heading(ui, "关于");
                ui.row().w_fill().items_center().gap(11).children(|ui| {
                    ui.image(&ICON).size(74, 74);
                    ui.column().gap(4).children(|ui| {
                        ui.text("Zankyo").font_bold().text_size(21);
                        ui.text(format!("{version}  ·  {} {BUILD}", t("构建")))
                            .text_size(12)
                            .muted();
                        ui.text(format!("© {} Shizoukia Development", &BUILD[..4]))
                            .text_size(12)
                            .muted();
                    });
                    ui.spacer();
                    if action(ui, I::Copy, t("复制版本信息")) {
                        ui.copy_text(format!(
                            "Zankyo v{VERSION} ({BUILD}) · {} {}",
                            std::env::consts::OS,
                            std::env::consts::ARCH
                        ));
                    }
                });
                ui.row().gap(8).children(|ui| {
                    self.updates.button(ui);
                    if ui
                        .button(t("GitHub 主页"))
                        .icon(I::ExternalLink)
                        .outline()
                        .small()
                        .clicked()
                    {
                        self.open_link(env!("CARGO_PKG_REPOSITORY"));
                    }
                    if ui
                        .button(t("反馈问题"))
                        .icon(I::Mail)
                        .outline()
                        .small()
                        .clicked()
                    {
                        self.open_link(concat!(
                            "mailto:im@shizoukia.dev?subject=Zankyo%20v",
                            env!("CARGO_PKG_VERSION")
                        ));
                    }
                });
                if self.updates.status(ui) {
                    self.open_link(updates::RELEASES);
                }
            });
            ui.column().w_fill().gap(10).children(|ui| {
                heading(ui, "贡献者");
                ui.row()
                    .w_fill()
                    .p(13)
                    .items_center()
                    .gap(13)
                    .rounded_lg()
                    .bg(bg)
                    .bordered()
                    .children(|ui| {
                        ui.avatar("Shizoukia").image(&AVATAR).size(48);
                        ui.column().gap(3).children(|ui| {
                            ui.text("Shizoukia").font_semibold().text_size(15);
                            ui.text(EMAIL).muted().text_size(12);
                            ui.text(t("创意与界面设计")).text_size(12).muted();
                        });
                        ui.spacer();
                        if action(ui, I::Copy, t("复制邮箱")) {
                            ui.copy_text(EMAIL);
                        }
                    });
            });
            ui.column().w_fill().gap(8).children(|ui| {
                heading(ui, "许可证");
                ui.row().w_fill().items_center().gap(10).children(|ui| {
                    ui.text(format!("Zankyo  ·  {}", env!("CARGO_PKG_LICENSE")))
                        .text_size(13)
                        .muted();
                    ui.spacer();
                    if ui
                        .button(t("查看许可证"))
                        .small()
                        .ghost()
                        .icon(I::ExternalLink)
                        .clicked()
                    {
                        self.open_link("https://www.gnu.org/licenses/gpl-3.0.html");
                    }
                });
            });
        });
    }
}
