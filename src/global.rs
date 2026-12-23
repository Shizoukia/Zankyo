use crate::{Channel, audio, engine::Status, platform, save};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
struct SavedOutput {
    previous: String,
    global: String,
}

pub struct DefaultOutput {
    file: PathBuf,
    saved: Option<SavedOutput>,
    overridden: bool,
    read: fn() -> Option<String>,
    set: fn(&str) -> Result<(), String>,
}

impl DefaultOutput {
    pub fn open(dir: &Path) -> io::Result<Self> {
        #[cfg(windows)]
        let set = |id: &str| platform::set_default_output(id, false);
        #[cfg(not(windows))]
        let set = platform::set_default_output;
        Self::load(dir.join("restore-output.json"), audio::default_output, set)
    }

    #[cfg(windows)]
    pub fn multimedia(dir: &Path) -> io::Result<Self> {
        Self::load(
            dir.join("restore-media.json"),
            platform::media_output,
            |id| platform::set_default_output(id, true),
        )
    }

    fn load(
        file: PathBuf,
        read: fn() -> Option<String>,
        set: fn(&str) -> Result<(), String>,
    ) -> io::Result<Self> {
        let saved = match fs::read(&file) {
            Ok(data) => Some(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        Ok(Self {
            file,
            saved,
            overridden: false,
            read,
            set,
        })
    }

    pub fn resolve_monitor(&self, state: &mut Status) {
        if let Some(saved) = &self.saved
            && state.default_device == saved.global
        {
            state.default_device.clone_from(&saved.previous);
            state.global_default = true;
        }
    }

    pub fn sync(&mut self, state: &Status, before_switch: impl FnOnce(&str)) -> Result<(), String> {
        let Some(global) = state
            .channels
            .0
            .get(&Channel::Global)
            .filter(|pair| !pair.playback.is_empty() && !pair.recording.is_empty())
            .map(|pair| pair.playback.as_str())
        else {
            return self.release();
        };
        let Some(current) = (self.read)() else {
            return Ok(());
        };
        if let Some(saved) = &self.saved {
            if saved.global == global && current == global {
                return Ok(());
            }
            self.overridden = current != saved.global;
            return self.restore();
        }
        if self.overridden
            || current == global
            || !state.outputs.iter().any(|(id, _)| id == &current)
        {
            return Ok(());
        }
        let saved = SavedOutput {
            previous: current,
            global: global.into(),
        };
        save(&self.file, &saved).map_err(|e| e.to_string())?;
        before_switch(&saved.previous);
        self.saved = Some(saved);
        if let Err(e) = (self.set)(global) {
            self.restore()?;
            return Err(e);
        }
        Ok(())
    }

    pub fn release(&mut self) -> Result<(), String> {
        self.overridden = false;
        self.restore()
    }

    fn restore(&mut self) -> Result<(), String> {
        let Some(saved) = &self.saved else {
            return Ok(());
        };
        let current = (self.read)().ok_or("Default output unavailable")?;
        if current == saved.global {
            (self.set)(&saved.previous)?;
        }
        fs::remove_file(&self.file).map_err(|e| e.to_string())?;
        self.saved = None;
        Ok(())
    }
}

impl Drop for DefaultOutput {
    fn drop(&mut self) {
        if let Err(e) = self.restore() {
            log::error!("restore output: {e}");
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/global.rs"]
mod tests;
