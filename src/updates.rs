use crate::{Ui, t};
use semver::Version;
use serde::Deserialize;
use std::{
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

const API: &str = "repos/Shizoukia/Zankyo/releases?per_page=100";
pub const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

#[derive(Default)]
pub enum Check {
    #[default]
    Idle,
    Checking(Receiver<Check>, Instant),
    Current,
    Empty,
    Available(Version),
    Failed,
}

fn latest(data: &[u8], current: &Version) -> Check {
    let Ok(items) = serde_json::from_slice::<Vec<Release>>(data) else {
        return Check::Failed;
    };
    let version = items
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let v = Version::parse(r.tag_name.trim_start_matches('v')).ok()?;
            if current.pre.is_empty() && (r.prerelease || !v.pre.is_empty()) {
                return None;
            }
            Some(v)
        })
        .max();
    match version {
        Some(v) if v.cmp_precedence(current).is_gt() => Check::Available(v),
        Some(_) => Check::Current,
        None => Check::Empty,
    }
}

fn fetch() -> Check {
    let version = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
    #[cfg(target_os = "macos")]
    let gh = ["/opt/homebrew/bin/gh", "/usr/local/bin/gh"]
        .into_iter()
        .find(|path| std::path::Path::new(path).is_file())
        .unwrap_or("gh");
    #[cfg(not(target_os = "macos"))]
    let gh = "gh";
    let mut cli = Command::new(gh);
    cli.args([
        "api",
        "--hostname",
        "github.com",
        API,
        "--jq",
        "[.[] | {tag_name,draft,prerelease}]",
    ])
    .env("GH_PROMPT_DISABLED", "1")
    .env("GH_NO_UPDATE_NOTIFIER", "1");
    let mut public = Command::new("curl");
    public
        .args([
            "-q",
            "--silent",
            "--fail",
            "--max-time",
            "8",
            "--max-filesize",
            "4194304",
        ])
        .arg(format!("https://api.github.com/{API}"));
    for mut cmd in [cli, public] {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        if let Ok(result) = cmd.stdin(Stdio::null()).stderr(Stdio::null()).output()
            && result.status.success()
        {
            return latest(&result.stdout, &version);
        }
    }
    Check::Failed
}

impl Check {
    pub fn button(&mut self, ui: &mut Ui) {
        if let Self::Checking(rx, started) = self {
            match rx.try_recv() {
                Ok(result) => *self = result,
                Err(TryRecvError::Empty) if started.elapsed() < Duration::from_secs(20) => {
                    ui.request_repaint_after(Duration::from_millis(200))
                }
                Err(_) => *self = Self::Failed,
            }
        }
        let busy = matches!(self, Self::Checking(..));
        if ui
            .button(t(if busy {
                "正在检查…"
            } else {
                "检查更新"
            }))
            .small()
            .outline()
            .disabled(busy)
            .clicked()
        {
            let (tx, rx) = mpsc::channel();
            *self = Self::Checking(rx, Instant::now());
            let wake = ui.waker();
            std::thread::spawn(move || {
                if tx.send(fetch()).is_ok() {
                    wake.wake();
                }
            });
            ui.request_repaint();
        }
    }

    pub fn status(&self, ui: &mut Ui) -> bool {
        let message = match self {
            Self::Idle | Self::Checking(..) => return false,
            Self::Available(v) => format!("{} v{v}", t("发现新版本")),
            Self::Current => t("已是最新版本").to_owned(),
            Self::Empty => t("暂无可用版本").to_owned(),
            Self::Failed => t("无法检查更新，请检查网络或用 gh 登录私有仓库").to_owned(),
        };
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            ui.text(message).muted().text_size(12);
            ui.spacer();
            !matches!(self, Self::Current) && ui.button(t("查看发布页")).small().ghost().clicked()
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/updates.rs"]
mod tests;
