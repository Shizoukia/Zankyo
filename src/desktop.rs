use super::*;

#[cfg(target_os = "macos")]
pub const ICON_LABEL: &str = "隐藏 Dock 图标";
#[cfg(not(target_os = "macos"))]
pub const ICON_LABEL: &str = "隐藏任务栏图标";

#[derive(Default)]
pub struct Desktop {
    hidden: bool,
    exit_requested: bool,
    icon_error: bool,
}

impl Desktop {
    pub fn request_exit(&mut self) {
        self.exit_requested = true;
    }

    pub fn confirm_exit(&mut self, ui: &mut Ui) -> bool {
        if std::mem::take(&mut self.exit_requested) && !ui.is_dialog_open("exit") {
            ui.open_dialog("exit");
        }
        ui.alert_dialog("exit", t("退出 Zankyo？"))
            .description(t("退出后将停止混音和直播输出。"))
            .cancel(t("取消"))
            .confirm(t("停止并退出"))
            .danger()
            .confirmed()
    }

    pub fn shown(&mut self) {
        #[cfg(windows)]
        {
            self.hidden = false;
        }
        self.icon_error = false;
    }

    pub fn sync_icon(&mut self, ui: &Ui, hide: bool, tray: Option<&tray::Tray>) {
        let hide = hide && tray.is_some_and(tray::Tray::available);
        if self.hidden == hide {
            self.icon_error = false;
        } else if !self.icon_error {
            if set_hidden(ui, hide) {
                self.hidden = hide;
            } else {
                self.icon_error = true;
                log::warn!("Could not change the desktop icon");
            }
        }
    }

    pub fn setting(&mut self, ui: &mut Ui, hide: &mut bool, tray: Option<&tray::Tray>) {
        let available = tray.is_some_and(tray::Tray::available) && supported(ui);
        if !available {
            ui.text(t("需要可用的系统托盘和桌面支持"))
                .muted()
                .text_size(12);
        } else if self.icon_error {
            ui.text(t("无法切换图标")).muted();
        }
        let disabled = !available && !*hide;
        if ui
            .switch(hide, "")
            .aria_label(t(ICON_LABEL))
            .disabled(disabled)
            .changed()
        {
            self.icon_error = false;
        }
    }
}

impl Mixer {
    pub fn stop_for_exit(&mut self) {
        if let Some(guide) = &mut self.startup.guide {
            guide.stop();
        }
        self.cfg.running = false;
        if let Err(e) = save(&self.path, &self.cfg) {
            log::error!("Saving settings on exit: {e}");
        }
    }
}

#[cfg(target_os = "macos")]
fn set_hidden(_: &Ui, hide: bool) -> bool {
    crate::mac_chrome::hide_dock_icon(hide)
}

#[cfg(not(target_os = "linux"))]
fn supported(_: &Ui) -> bool {
    true
}

#[cfg(windows)]
fn set_hidden(ui: &Ui, hide: bool) -> bool {
    use cpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::HWND,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::Shell::{ITaskbarList, TaskbarList},
    };
    let Ok(handle) = ui.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(window) = handle.as_raw() else {
        return false;
    };
    let hwnd = HWND(window.hwnd.get() as *mut _);
    unsafe {
        let Ok(list): windows::core::Result<ITaskbarList> =
            CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        else {
            return false;
        };
        list.HrInit()
            .and_then(|_| {
                if hide {
                    list.DeleteTab(hwnd)
                } else {
                    list.AddTab(hwnd)
                }
            })
            .is_ok()
    }
}

#[cfg(target_os = "linux")]
fn x11_window(ui: &Ui) -> Option<u32> {
    use cpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match ui.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(w) => Some(w.window as u32),
        RawWindowHandle::Xcb(w) => Some(w.window.get()),
        _ => None,
    }
}
#[cfg(target_os = "linux")]
fn supported(ui: &Ui) -> bool {
    x11_window(ui).is_some()
}

#[cfg(target_os = "linux")]
fn set_hidden(ui: &Ui, hide: bool) -> bool {
    use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask};
    fn send(window: u32, hide: bool) -> Result<(), Box<dyn std::error::Error>> {
        let (conn, _) = x11rb::connect(None)?;
        let root = conn.get_geometry(window)?.reply()?.root;
        let state = conn.intern_atom(false, b"_NET_WM_STATE")?.reply()?.atom;
        let skip = conn
            .intern_atom(false, b"_NET_WM_STATE_SKIP_TASKBAR")?
            .reply()?
            .atom;
        let message = ClientMessageEvent::new(32, window, state, [u32::from(hide), skip, 0, 1, 0]);
        conn.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            message,
        )?
        .check()?;
        Ok(())
    }
    x11_window(ui).is_some_and(|window| send(window, hide).is_ok())
}
