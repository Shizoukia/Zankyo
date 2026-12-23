pub(crate) mod worker;
use super::*;
use crate::dsp::{Block, N, SILENT};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
};

fn is_vst(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("vst3"))
}

pub fn pick(folder: bool) -> Option<PathBuf> {
    if folder {
        rfd::FileDialog::new()
            .set_title(t("添加文件夹"))
            .pick_folder()
    } else {
        rfd::FileDialog::new()
            .set_title(t("添加插件"))
            .add_filter("VST3", &["vst3"])
            .pick_file()
            .filter(|p| is_vst(p))
    }
}

pub fn insert(path: &Path) -> Effect {
    Effect {
        kind: FX.len(),
        plugin: Some(path.to_owned()),
        amount: 100,
        enabled: true,
    }
}

impl Mixer {
    pub fn plugin_page(&mut self, ui: &mut Ui) {
        if !ui.local("scanned", || false) {
            self.plugins = scan(&self.cfg.vst_sources);
            ui.local_mut("scanned", || false, |v| *v = true);
        }
        let mut refresh = false;
        let card = panels::card_color(ui.theme());
        ui.row().w_fill().gap(8).items_center().children(|ui| {
            ui.text("VST3").font_semibold().text_size(15);
            ui.badge(self.plugins.len());
            ui.spacer();
            refresh = action(ui, I::RotateCcw, t("重新扫描"));
            let folder = ui
                .button(t("添加文件夹"))
                .icon(I::Folder)
                .outline()
                .clicked();
            let file = ui.button(t("添加插件")).icon(I::Plus).primary().clicked();
            if (file || folder)
                && let Some(path) = pick(folder)
            {
                self.cfg.vst_sources.insert(path);
                refresh = true;
            }
        });
        let mut forget = None;
        for path in &self.cfg.vst_sources {
            if is_vst(path) && path.exists() {
                continue;
            }
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.icon(I::Folder).size(16);
                ui.text(path.display())
                    .muted()
                    .truncate()
                    .tooltip(path.display());
                ui.spacer();
                if action(ui, I::Close, t("移除")) {
                    forget = Some(path.clone());
                }
            });
        }
        if let Some(path) = forget.take() {
            self.cfg.vst_sources.remove(&path);
            refresh = true;
        }
        if refresh {
            self.plugins = scan(&self.cfg.vst_sources);
        }
        if self.plugins.is_empty() {
            ui.column()
                .w_fill()
                .items_center()
                .rounded_lg()
                .bg(card)
                .bordered()
                .py(36)
                .gap(10)
                .children(|ui| {
                    ui.icon(I::Plug).size(24);
                    ui.text(t("未发现 VST3 效果器")).font_medium();
                    ui.text(t("选择 .vst3 文件或插件所在文件夹"))
                        .muted()
                        .text_size(12);
                });
            return;
        }
        let choices: Vec<_> = std::iter::once((0, t("添加到通道").to_owned()))
            .chain(
                self.cfg
                    .order
                    .iter()
                    .copied()
                    .filter(|&i| i != 0)
                    .map(|i| (i, self.cfg.track_name(i).to_owned())),
            )
            .collect();
        let mut add = None;
        for path in &self.plugins {
            ui.row()
                .w_fill()
                .items_center()
                .p(12)
                .gap(10)
                .bg(card)
                .bordered()
                .rounded_lg()
                .children(|ui| {
                    ui.icon(I::Plug).size(18);
                    ui.column().w_fill().gap(3).children(|ui| {
                        ui.text(name(path)).font_semibold().truncate();
                        ui.text(path.display())
                            .muted()
                            .text_size(12)
                            .truncate()
                            .tooltip(path.display());
                    });
                    let mut dest = 0;
                    if ui.select(&mut dest, &choices).w(146).changed() && dest != 0 {
                        add = Some((dest, path.clone()));
                    }
                    if self.cfg.vst_sources.contains(path) && action(ui, I::Close, t("移除")) {
                        forget = Some(path.clone());
                    }
                });
        }
        if let Some(path) = forget {
            self.cfg.vst_sources.remove(&path);
            self.plugins = scan(&self.cfg.vst_sources);
        }
        if let Some((id, path)) = add {
            self.cfg.chains[id].push(insert(&path));
            self.nav.visit(track_page(id), 0);
        }
    }
}

pub fn scan(sources: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    use vst3_host::discovery::{scan_directories, scan_standard_paths};
    let mut paths = scan_standard_paths();
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        paths.push(PathBuf::from(local).join("Programs/Common/VST3"));
    }
    paths.extend(sources.iter().filter(|p| !is_vst(p)).cloned());
    paths.retain(|p| p.is_dir());
    paths
        .into_iter()
        .flat_map(|p| {
            scan_directories(&[p]).unwrap_or_else(|e| {
                log::warn!("scan VST3: {e}");
                Vec::new()
            })
        })
        .chain(sources.iter().filter(|p| is_vst(p) && p.exists()).cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
pub fn name(p: &Path) -> &str {
    p.file_stem().and_then(|s| s.to_str()).unwrap_or("VST3")
}

pub struct Insert {
    send: SyncSender<(u64, Block)>,
    receive: Receiver<(u64, Block)>,
    sequence: u64,
    delayed: Box<Block>,
    ready: bool,
}

impl Insert {
    pub fn new(path: PathBuf) -> Self {
        let (send, rx) = mpsc::sync_channel(1);
        let (tx, receive) = mpsc::sync_channel(2);
        thread::spawn(move || {
            if let Err(e) = run(&path, rx, tx) {
                log::error!("VST3 bypass {}: {e}", path.display());
            }
        });
        Self {
            send,
            receive,
            sequence: 0,
            delayed: Box::new(SILENT),
            ready: false,
        }
    }
    pub fn process(&mut self, x: &mut Block, mix: f32) {
        let mut wet = None;
        while let Ok((seq, block)) = self.receive.try_recv() {
            if seq + 1 == self.sequence {
                wet = Some(block);
            }
        }
        let sent = self.send.try_send((self.sequence, *x));
        self.sequence += 1;
        if matches!(sent, Err(mpsc::TrySendError::Disconnected(_))) {
            return;
        }
        let dry = std::mem::replace(&mut *self.delayed, *x);
        self.ready |= wet.is_some();
        if self.ready {
            *x = dry;
            if let Some(block) = wet {
                for (out, v) in x.iter_mut().flatten().zip(block.iter().flatten()) {
                    *out += (*v - *out) * mix;
                }
            }
        }
    }
}

fn run(path: &Path, rx: Receiver<(u64, Block)>, tx: SyncSender<(u64, Block)>) -> io::Result<()> {
    let dirs = directories::ProjectDirs::from("dev", "shizoukia", "AudioManager")
        .ok_or_else(|| io::Error::other("config directory"))?;
    let cfg = load(&dirs.config_dir().join("mixer.json"))?;
    if !scan(&cfg.vst_sources).iter().any(|p| p == path) {
        return Err(io::Error::other("VST3 unavailable"));
    }
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--vst-worker")
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        for line in BufReader::new(err).lines().map_while(Result::ok) {
            log::warn!("VST3: {line}");
        }
    });
    let (heartbeat, progress) = mpsc::channel();
    let worker = thread::spawn(move || -> io::Result<()> {
        let mut data = [0u8; N * 8];
        let mut first = true;
        while let Ok((seq, mut block)) = rx.recv() {
            for (s, v) in data
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(block.iter().flatten())
            {
                *s = v.to_le_bytes();
            }
            let _ = heartbeat.send(true);
            input.write_all(&data)?;
            let mut magic = [0u8; 4];
            output.read_exact(&mut magic)?;
            if magic != *b"AMFX" {
                return Err(io::Error::other("VST3 invalid packet"));
            }
            output.read_exact(&mut data)?;
            let _ = heartbeat.send(false);
            if first {
                log::info!("VST3 active");
                first = false;
            }
            for (s, v) in data
                .as_chunks::<4>()
                .0
                .iter()
                .zip(block.iter_mut().flatten())
            {
                *v = f32::from_le_bytes(*s);
            }
            let _ = tx.try_send((seq, block));
        }
        Ok(())
    });
    let mut busy = false;
    loop {
        match progress.recv_timeout(Duration::from_secs(5)) {
            Ok(state) => busy = state,
            Err(mpsc::RecvTimeoutError::Timeout) if !busy => continue,
            Err(_) => break,
        }
    }
    if child.try_wait()?.is_none() {
        let _ = child.kill();
    }
    child.wait()?;
    worker.join().map_err(|_| io::Error::other("VST3 worker"))?
}

#[cfg(test)]
#[path = "../tests/unit/plugins.rs"]
mod tests;
