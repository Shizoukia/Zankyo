use std::{env, io};

pub fn enabled() -> bool {
    platform::registered().unwrap_or(false)
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    platform::autostart(enabled).map_err(|e| e.to_string())
}

pub fn dispatch() -> bool {
    match env::args_os().nth(1).as_deref().and_then(|s| s.to_str()) {
        Some("--service") => {
            if let Err(e) = platform::run() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Some("--disable-login") => {
            if let Err(e) = set_enabled(false) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        _ => return false,
    }
    true
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::{fs, io::Write, path::PathBuf, process::Command};

    fn path() -> io::Result<PathBuf> {
        let base = directories::BaseDirs::new().ok_or_else(|| io::Error::other("Missing home"))?;
        Ok(base
            .home_dir()
            .join("Library/LaunchAgents/dev.shizoukia.audio-manager.engine.plist"))
    }

    fn launch_agent(exe: &str) -> String {
        let escaped = exe
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>dev.shizoukia.audio-manager.engine</string>
<key>ProgramArguments</key><array><string>{escaped}</string><string>--tray</string></array>
<key>RunAtLoad</key><true/>
<key>LimitLoadToSessionType</key><string>Aqua</string>
</dict></plist>
"#
        )
    }

    pub fn registered() -> io::Result<bool> {
        path()?.try_exists()
    }

    pub fn autostart(enable: bool) -> io::Result<()> {
        let path = path()?;
        if !enable {
            return match fs::remove_file(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                r => r,
            };
        }
        let exe = env::current_exe()?;
        let exe = exe
            .to_str()
            .ok_or_else(|| io::Error::other("Invalid executable path"))?;
        if exe.contains("/AppTranslocation/") {
            return Err(io::Error::other(
                "Move Zankyo to Applications before enabling login",
            ));
        }
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(launch_agent(exe).as_bytes())?;
        file.persist(path)?;
        Ok(())
    }

    pub fn run() -> io::Result<()> {
        let found = fs::read_dir("/Library/Audio/Plug-Ins/HAL")?
            .flatten()
            .any(|item| {
                let name = item.file_name().to_string_lossy().to_lowercase();
                (name == "zankyo.driver" || name.starts_with("blackhole"))
                    && name.ends_with(".driver")
                    && item.path().join("Contents/Info.plist").is_file()
            });
        let status = Command::new("/usr/bin/logger")
            .args([
                "-t",
                "Zankyo",
                if found {
                    "Zankyo or BlackHole bundle installed"
                } else {
                    "No Zankyo or BlackHole bundle detected"
                },
            ])
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("Cannot log driver state"))
        }
    }

    #[cfg(test)]
    mod tests {
        include!("../tests/unit/service.rs");
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{ffi::OsString, fs, sync::mpsc, time::Duration};
    use windows_service::{
        define_windows_service,
        service::{
            ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
            ServiceType,
        },
        service_control_handler::{self, ServiceControlHandlerResult},
        service_dispatcher,
    };
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE},
    };

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const LOGIN: &str = "AudioManagerEngine";
    const SERVICE: &str = "AudioManagerDriverMonitor";

    pub fn registered() -> io::Result<bool> {
        Ok(RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(RUN)?
            .get_value::<OsString, _>(LOGIN)
            .is_ok())
    }

    pub fn autostart(enable: bool) -> io::Result<()> {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        if enable {
            let mut command = OsString::from("\"");
            command.push(env::current_exe()?);
            command.push("\" --tray");
            user.create_subkey(RUN)?.0.set_value(LOGIN, &command)
        } else {
            match user
                .open_subkey_with_flags(RUN, KEY_SET_VALUE)
                .and_then(|k| k.delete_value(LOGIN))
            {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            }
        }
    }

    fn endpoints(flow: &str) -> io::Result<Vec<String>> {
        let devices = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\{flow}"
        ))?;
        let mut names = Vec::new();
        for id in devices.enum_keys() {
            let Ok(device) = devices.open_subkey(id?) else {
                continue;
            };
            if device.get_value::<u32, _>("DeviceState").ok() != Some(1) {
                continue;
            }
            if let Ok(name) = device.open_subkey("Properties").and_then(|props| {
                props.get_value::<String, _>("{a45c254e-df1c-4efd-8020-67d146a850e0},14")
            }) {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    define_windows_service!(entry, service_main);
    fn service_main(_: Vec<OsString>) {
        let (tx, rx) = mpsc::channel();
        let Ok(handle) = service_control_handler::register(SERVICE, move |control| match control {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                let _ = tx.send(());
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        }) else {
            return;
        };
        let mut status = ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Running,
            controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::ZERO,
            process_id: None,
        };
        if handle.set_service_status(status.clone()).is_err() {
            return;
        }
        let Ok(path) = env::current_exe().map(|exe| exe.with_file_name("endpoints.json")) else {
            status.current_state = ServiceState::Stopped;
            status.controls_accepted = ServiceControlAccept::empty();
            status.exit_code = ServiceExitCode::Win32(3);
            let _ = handle.set_service_status(status);
            return;
        };
        let mut last = String::new();
        loop {
            let snapshot = serde_json::json!({
                "capture":endpoints("Capture").map_err(|e|e.to_string()),
                "render":endpoints("Render").map_err(|e|e.to_string()),
            })
            .to_string();
            if snapshot != last {
                if fs::write(&path, &snapshot).is_err() {
                    status.exit_code = ServiceExitCode::Win32(5);
                    break;
                }
                last = snapshot;
            }
            if !matches!(
                rx.recv_timeout(Duration::from_secs(60)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                break;
            }
        }
        status.current_state = ServiceState::Stopped;
        status.controls_accepted = ServiceControlAccept::empty();
        let _ = handle.set_service_status(status);
    }

    pub fn run() -> io::Result<()> {
        service_dispatcher::start(SERVICE, entry).map_err(io::Error::other)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::{fs, io::Write, path::PathBuf};

    fn path() -> io::Result<PathBuf> {
        let dirs = directories::BaseDirs::new().ok_or(io::ErrorKind::NotFound)?;
        Ok(dirs
            .config_dir()
            .join("autostart/dev.shizoukia.zankyo.desktop"))
    }

    pub fn registered() -> io::Result<bool> {
        path()?.try_exists()
    }

    pub fn autostart(enabled: bool) -> io::Result<()> {
        let file = path()?;
        if !enabled {
            if file.try_exists()? {
                fs::remove_file(file)?;
            }
            return Ok(());
        }
        let exe = env::current_exe()?;
        let exe = exe
            .to_str()
            .filter(|s| !s.contains(['\r', '\n']))
            .ok_or(io::ErrorKind::InvalidInput)?;
        let escaped = exe
            .replace('\\', r"\\\\")
            .replace('"', r#"\\""#)
            .replace('$', r"\\$")
            .replace('`', r"\\`")
            .replace('%', "%%");
        let dir = file.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        writeln!(
            temp,
            "[Desktop Entry]\nType=Application\nName=Zankyo\nTryExec={exe}\nExec=\"{escaped}\"\nIcon=zankyo\nTerminal=false"
        )?;
        temp.persist(file)?;
        Ok(())
    }

    pub fn run() -> io::Result<()> {
        Err(io::Error::other("Run Zankyo in your desktop session"))
    }
}
