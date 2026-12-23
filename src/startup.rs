use super::*;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};

#[derive(Default)]
enum Splash {
    #[default]
    Off,
    Pending,
    Playing(Instant),
}
#[derive(Default)]
pub struct Startup {
    animation: Splash,
    pub guide: Option<Guide>,
}

impl Startup {
    pub fn new(cfg: &Config, hidden: bool) -> Self {
        Self {
            animation: if cfg.animate_start && !hidden {
                Splash::Pending
            } else {
                Splash::Off
            },
            guide: (!cfg.setup_done).then(|| Guide::new(cfg)),
        }
    }
    pub fn visible(&self) -> bool {
        !matches!(self.animation, Splash::Off) || self.guide.is_some()
    }
    pub fn splash(&mut self, ui: &mut Ui) -> bool {
        let start = match self.animation {
            Splash::Off => return false,
            Splash::Pending => {
                let now = Instant::now();
                self.animation = Splash::Playing(now);
                now
            }
            Splash::Playing(start) => start,
        };
        let fraction = start.elapsed().as_secs_f32() / 0.68;
        if fraction >= 1.
            || ui.theme().motion == 0.
            || ui.input().pressed
            || ui.key_pressed(cpui::Key::Escape)
        {
            self.animation = Splash::Off;
            ui.request_repaint();
            return false;
        }
        ui.request_repaint_after(Duration::from_millis(16));
        Self::paint(ui, fraction);
        true
    }
    #[cfg(test)]
    pub fn preview(&mut self, progress: f32) {
        self.animation = Splash::Playing(Instant::now() - Duration::from_secs_f32(progress * 0.68));
    }
    fn paint(ui: &mut Ui, t: f32) {
        let fade = (t * 7.).min(1.).min((1. - t) * 6.);
        ui.column().fill().center().children(|ui| {
            ui.column()
                .items_center()
                .gap(14)
                .opacity(fade)
                .children(|ui| {
                    ui.canvas(116, 84).pointer_events_none().paint(|p| {
                        let ink = p.theme().accent;
                        for (n, h) in [16., 33., 54., 73., 54., 33., 16.].iter().enumerate() {
                            let s = (t * 2. - n as f32 * 0.074).clamp(0., 1.);
                            let h = 7.
                                + (h - 7.) * (1. - (1. - s).powi(3))
                                + 10. * (s * std::f32::consts::TAU).sin();
                            p.rounded(
                                Rect::new(8. + n as f32 * 15., 42. - h / 2., 10., h),
                                5.,
                                ink,
                            );
                        }
                    });
                    ui.text("Zankyo").font_bold().text_size(24);
                });
        });
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Check {
    #[default]
    Idle,
    Waiting,
    Signal,
    Silent,
    Failed,
    #[cfg(target_os = "macos")]
    Denied,
}
#[derive(Default)]
struct Probe {
    status: Check,
    peak: f32,
    receiver: Option<Receiver<Result<f32, Check>>>,
}
impl Probe {
    fn start(&mut self, id: String, app: bool) {
        let (send, rx) = mpsc::sync_channel(4);
        *self = Self {
            receiver: Some(rx),
            status: Check::Waiting,
            peak: 0.,
        };
        std::thread::spawn(move || {
            if let Err(reason) = measure(&id, app, &send) {
                let _ = send.try_send(Err(reason));
            }
        });
    }
    fn update(&mut self) {
        let Some(rx) = &self.receiver else { return };
        loop {
            match rx.try_recv() {
                Ok(Ok(peak)) => {
                    self.peak = peak;
                    if peak > 0.0001 {
                        self.status = Check::Signal;
                    }
                }
                Ok(Err(error)) => self.status = error,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.stop();
                    return;
                }
            }
        }
    }
    fn stop(&mut self) {
        self.receiver = None;
        if self.status == Check::Waiting {
            self.status = Check::Silent;
        }
    }
    fn render(&mut self, ui: &mut Ui, id: &str, app: bool) {
        self.update();
        let running = self.receiver.is_some();
        let label = if running {
            "停止测试"
        } else if app {
            "测试应用音频"
        } else {
            "测试麦克风"
        };
        if ui
            .button(t(label))
            .outline()
            .disabled(id.is_empty())
            .clicked()
        {
            if running {
                self.stop()
            } else {
                self.start(id.to_owned(), app);
            }
        }
    }
    fn meter(&self, ui: &mut Ui, default: &str) {
        let message = match self.status {
            Check::Idle => default,
            Check::Waiting => "等待信号，请说话或播放声音",
            Check::Signal => "已检测到声音",
            Check::Silent => "未检测到声音，请检查权限和音量",
            #[cfg(target_os = "macos")]
            Check::Denied => "麦克风权限未开启，请在隐私设置中允许",
            Check::Failed => "无法采集，请检查设备和权限",
        };
        ui.row().w_fill().items_center().gap(12).children(|ui| {
            ui.text(t(message)).muted().text_size(12);
            ui.spacer();
            if self.receiver.is_some() {
                ui.progress(self.peak.sqrt().min(1.) as f64).w(148);
                ui.request_repaint_after(Duration::from_millis(40));
            }
        });
    }
}
fn measure(id: &str, app: bool, send: &SyncSender<Result<f32, Check>>) -> Result<(), Check> {
    #[cfg(target_os = "macos")]
    if !app && !platform::request_mic() {
        return Err(Check::Denied);
    }
    if send.try_send(Ok(0.)).is_err() {
        return Ok(());
    }
    let (writer, mut reader) = audio::pipe();
    let failure = |err: String| {
        log::warn!("setup capture: {err}");
        Check::Failed
    };
    #[cfg(target_os = "macos")]
    let (_tap, _mic) = if app {
        let mut writer = writer;
        (
            Some(
                platform::test_capture(id, Box::new(move |data, rate| writer.push(data, rate)))
                    .map_err(failure)?,
            ),
            None,
        )
    } else {
        (None, Some(audio::input(id, writer).map_err(failure)?))
    };
    #[cfg(not(target_os = "macos"))]
    let _mic = {
        if app {
            return Err(Check::Failed);
        }
        audio::input(id, writer).map_err(failure)?
    };
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(40));
        let mut peak = 0f32;
        while let Ok([left, right]) = reader.pop() {
            peak = peak.max(left.abs()).max(right.abs());
        }
        if let Err(mpsc::TrySendError::Disconnected(_)) = send.try_send(Ok(peak)) {
            break;
        }
    }
    Ok(())
}

pub struct Guide {
    step: usize,
    monitor: String,
    mic: String,
    mic_test: Probe,
    #[cfg(target_os = "macos")]
    app: String,
    #[cfg(target_os = "macos")]
    app_test: Probe,
    start: bool,
    original_mic: String,
}
impl Guide {
    pub fn new(cfg: &Config) -> Self {
        let original_mic = cfg.mic.devices.first().cloned().unwrap_or_default();
        Self {
            step: 0,
            monitor: cfg.outputs[0].device.clone(),
            mic: original_mic.clone(),
            original_mic,
            mic_test: Probe::default(),
            #[cfg(target_os = "macos")]
            app: String::new(),
            #[cfg(target_os = "macos")]
            app_test: Probe::default(),
            start: cfg.running,
        }
    }
    pub fn stop(&mut self) {
        self.mic_test.stop();
        #[cfg(target_os = "macos")]
        self.app_test.stop();
    }
    fn devices(&mut self, ui: &mut Ui, m: &mut Mixer) {
        line(ui, I::Globe, "界面语言", |ui| {
            ui.select(
                &mut m.cfg.language,
                &[
                    (String::new(), t("跟随系统")),
                    ("zh".into(), "简体中文"),
                    ("en".into(), "English"),
                ],
            )
            .w(246);
        });
        ui.separator();
        let mut choices = vec![("default".to_owned(), m.state.monitor_label().to_owned())];
        choices.extend(m.state.outputs.iter().cloned());
        if !choices.iter().any(|(id, _)| id == &self.monitor) {
            choices.push((self.monitor.clone(), t("设备离线").into()));
        }
        let mut blocked = m.occupied(0);
        if blocked.contains(&m.state.default_device)
            || m.state.channels.reserved(&m.state.default_device)
        {
            blocked.push("default".into());
        }
        line(ui, I::Headphones, "监听设备", |ui| {
            ui.select(&mut self.monitor, &choices)
                .disabled_options(&blocked)
                .w(246);
        });
        ui.separator();
        line(ui, I::Mic, "麦克风", |ui| {
            let mut inputs = vec![(String::new(), t("暂不使用麦克风").to_owned())];
            inputs.extend(
                m.state
                    .inputs
                    .iter()
                    .filter(|(id, _)| {
                        (!m.cfg.virtual_bus.connected() || id != &m.cfg.virtual_bus.device)
                            && (!m.cfg.stream.connected() || id != &m.cfg.stream.device)
                    })
                    .cloned(),
            );
            if !inputs.iter().any(|(id, _)| id == &self.mic) {
                inputs.push((self.mic.clone(), t("设备离线").into()));
            }
            if ui.select(&mut self.mic, &inputs).w(246).changed() {
                self.mic_test = Probe::default();
            }
        });
    }
    fn permissions(&mut self, ui: &mut Ui, m: &mut Mixer) {
        #[cfg(target_os = "macos")]
        {
            let mut apps: Vec<_> = m
                .state
                .apps
                .iter()
                .map(|(id, name)| (id.clone(), name.clone()))
                .collect();
            if apps.is_empty() {
                apps.push((String::new(), t("先打开一个应用播放声音").into()));
            }
            if !apps.iter().any(|(id, _)| id == &self.app) && self.app_test.receiver.is_none() {
                self.app = apps[0].0.clone();
                self.app_test = Probe::default();
            }
            line(ui, I::Monitor, "应用音频", |ui| {
                if ui.select(&mut self.app, &apps).w(196).changed() {
                    self.app_test = Probe::default();
                }
                self.app_test.render(ui, &self.app, true);
            });
            self.app_test
                .meter(ui, "点击测试后，根据系统提示允许访问。");
        }
        #[cfg(not(target_os = "macos"))]
        line(ui, I::Monitor, "应用音频", |ui| {
            ui.text(t("播放声音后，可在合成器里分配应用。")).muted();
        });
        ui.separator();
        line(ui, I::Mic, "麦克风", |ui| {
            if self.mic.is_empty() {
                ui.text(t("暂不使用麦克风")).muted();
            } else {
                self.mic_test.render(ui, &self.mic, false);
            }
        });
        if !self.mic.is_empty() {
            self.mic_test.meter(ui, "麦克风测试通过后才会加入混音。");
        }
        ui.row().w_fill().items_center().children(|ui| {
            #[cfg(windows)]
            ui.text(t("如无法使用麦克风，请允许桌面应用访问麦克风。"))
                .muted()
                .text_size(12);
            ui.spacer();
            if ui
                .button(t(if cfg!(target_os = "linux") {
                    "系统声音设置"
                } else {
                    "隐私设置"
                }))
                .small()
                .ghost()
                .icon(I::ExternalLink)
                .clicked()
            {
                #[cfg(target_os = "macos")]
                let result = std::process::Command::new("open")
                    .arg("x-apple.systempreferences:com.apple.preference.security?Privacy")
                    .spawn();
                #[cfg(windows)]
                let result = std::process::Command::new("explorer.exe")
                    .arg("ms-settings:privacy-microphone")
                    .spawn();
                #[cfg(target_os = "linux")]
                let result = platform::sound_settings();
                if let Err(e) = result {
                    m.error = e.to_string();
                }
            }
        });
    }
    fn available(&self, m: &Mixer) -> bool {
        let actual = if self.monitor == "default" {
            &m.state.default_device
        } else {
            &self.monitor
        };
        !actual.is_empty()
            && m.state.outputs.iter().any(|(id, _)| id == actual)
            && !m.occupied(0).contains(actual)
    }
    fn summary(&mut self, ui: &mut Ui, m: &Mixer) {
        let ready = self.available(m);
        let selected = m.state.inputs.iter().find(|(id, _)| {
            *id == self.mic
                && (self.mic == self.original_mic || self.mic_test.status == Check::Signal)
        });
        line(ui, I::Mic, "麦克风", |ui| {
            ui.text(selected.map_or(t("未启用麦克风"), |(_, name)| name.as_str()))
                .muted()
                .truncate();
        });
        ui.separator();
        line(ui, I::VolumeHigh, "音频引擎", |ui| {
            ui.switch(&mut self.start, "")
                .aria_label(t("音频引擎"))
                .disabled(!ready);
        });
        if !ready {
            ui.text(t("请返回选择可用的监听设备。"))
                .muted()
                .text_size(12);
        }
        for (symbol, text) in [
            (I::Headphones, "左推子调节自己听到的音量。"),
            (
                I::Send,
                if m.state.native_devices() {
                    "开启直播后，右推子调节发送到 Zankyo - Stream 的音量。"
                } else {
                    "在输出与混音中分配 VB-CABLE 线路，右推子调节直播音量。"
                },
            ),
        ] {
            ui.row().gap(9).items_center().children(|ui| {
                ui.icon(symbol).size(14);
                ui.text(t(text)).text_size(13).muted();
            });
        }
    }
    fn apply(&self, m: &mut Mixer) {
        if self.available(m) {
            m.cfg.outputs[0].device = self.monitor.clone();
            m.cfg.running = self.start;
        }
        if self.original_mic != self.mic {
            if self.mic.is_empty() {
                m.cfg.mic.devices.clear();
            } else if self.mic_test.status == Check::Signal {
                m.cfg.mic.devices = BTreeSet::from([self.mic.clone()]);
            }
        }
        m.cfg.setup_done = true;
        m.nav.visit(0, 0);
    }
    fn show(&mut self, ui: &mut Ui, m: &mut Mixer) -> bool {
        let mut done = false;
        let card = panels::card_color(ui.theme());
        let accent = ui.theme().accent;
        let border = ui.theme().border;
        let (title, sub) = match self.step {
            0 => ("设置你的混音台", "选择界面语言和你自己听声音的设备。"),
            1 => ("检查音频权限", "按需测试，音频仅在本机用于显示电平。"),
            _ => (
                "开始混音",
                if m.state.native_devices() {
                    "在应用内选择对应的 Zankyo 播放设备，也可拖动应用来分配。"
                } else {
                    "将播放中的应用拖到对应通道即可开始混音。"
                },
            ),
        };
        ui.column().fill().center().children(|ui| {
            ui.column().w(606).gap(15).children(|ui| {
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.icon(I::VolumeHigh).size(20).text_color(accent);
                    ui.text("Zankyo").font_semibold();
                    ui.spacer();
                    for i in 0..3 {
                        ui.column()
                            .w(30)
                            .h(4)
                            .rounded(2)
                            .bg(if i <= self.step { accent } else { border })
                            .children(|_| {});
                    }
                    ui.text(format!("{} / 3", self.step + 1))
                        .muted()
                        .text_size(12);
                });
                ui.column().w_fill().gap(6).children(|ui| {
                    ui.text(t(title)).font_bold().text_size(24);
                    ui.text(t(sub)).text_size(14).muted();
                });
                ui.column()
                    .w_fill()
                    .p(18)
                    .gap(10)
                    .rounded(14)
                    .bg(card)
                    .bordered()
                    .children(|ui| match self.step {
                        0 => self.devices(ui, m),
                        1 => self.permissions(ui, m),
                        _ => self.summary(ui, m),
                    });
                ui.row().w_fill().gap(10).items_center().children(|ui| {
                    if ui
                        .button(t(if m.cfg.setup_done {
                            "取消设置"
                        } else {
                            "跳过设置"
                        }))
                        .ghost()
                        .clicked()
                    {
                        m.cfg.setup_done = true;
                        done = true;
                    }
                    ui.spacer();
                    if self.step > 0 && ui.button(t("上一步")).ghost().clicked() {
                        self.stop();
                        self.step -= 1;
                    }
                    let r = ui
                        .button(t(if self.step == 2 {
                            "进入合成器"
                        } else {
                            "下一步"
                        }))
                        .primary()
                        .icon_end(I::ChevronRight)
                        .response();
                    #[cfg(test)]
                    NEXT.set(r.rect());
                    if r.clicked() {
                        self.stop();
                        if self.step == 2 {
                            self.apply(m);
                            done = true;
                        } else {
                            self.step += 1;
                        }
                    }
                });
            });
        });
        done
    }
}
fn line(ui: &mut Ui, icon: I, label: &str, body: impl FnOnce(&mut Ui)) {
    ui.row()
        .w_fill()
        .h(37)
        .items_center()
        .gap(10)
        .children(|ui| {
            ui.icon(icon).size(17);
            ui.text(t(label)).font_medium();
            ui.spacer();
            body(ui);
        });
}
impl Mixer {
    pub fn show_startup(&mut self, ui: &mut Ui) -> bool {
        if !self.startup.visible() {
            return false;
        }
        let bg = ui.theme().background;
        ui.column()
            .fill()
            .mx(7)
            .mb(7)
            .rounded(13)
            .bg(bg)
            .children(|ui| {
                if self.startup.splash(ui) {
                    return;
                }
                if let Some(mut guide) = self.startup.guide.take()
                    && !guide.show(ui, self)
                {
                    self.startup.guide = Some(guide);
                }
            });
        true
    }
}

#[cfg(test)]
#[path = "../tests/unit/startup.rs"]
mod tests;
