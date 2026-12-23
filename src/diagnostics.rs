use chrono::{DateTime, Utc};
use log::{Level, LevelFilter, Log, Metadata, Record};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::SystemTime,
};

const MAX_SIZE: u64 = 1024 * 1024;
static LOGGER: OnceLock<Journal> = OnceLock::new();

struct Journal {
    dir: PathBuf,
    role: &'static str,
}

impl Journal {
    fn guard(&self) -> io::Result<File> {
        let lock = File::options()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(self.dir.join("journal.lock"))?;
        lock.lock()?;
        Ok(lock)
    }
    fn append(&self, record: &Record) -> io::Result<()> {
        let time = DateTime::<Utc>::from(SystemTime::now());
        let msg = record.args().to_string().replace(['\r', '\n'], " ");
        let line = format!(
            "{} {:5} {}:{} {} | {}\n",
            time.format("%Y-%m-%d %H:%M:%S%.3fZ"),
            record.level(),
            self.role,
            std::process::id(),
            record
                .target()
                .strip_prefix("zankyo::")
                .unwrap_or(record.target()),
            &msg[..msg.floor_char_boundary(4096.min(msg.len()))]
        );
        let _guard = self.guard()?;
        let path = self.dir.join("audio.log");
        if fs::metadata(&path).is_ok_and(|m| m.len() + line.len() as u64 > MAX_SIZE) {
            fs::rename(&path, self.dir.join("audio.1.log"))?;
        }
        File::options()
            .append(true)
            .create(true)
            .open(path)?
            .write_all(line.as_bytes())
    }
}
impl Log for Journal {
    fn enabled(&self, m: &Metadata) -> bool {
        m.level() <= Level::Warn || m.target().starts_with("zankyo")
    }
    fn log(&self, record: &Record) {
        if self.enabled(record.metadata())
            && let Err(e) = self.append(record)
        {
            eprintln!("log: {e}");
        }
    }
    fn flush(&self) {}
}

pub fn init(dir: &Path, role: &'static str) {
    let journal = LOGGER.get_or_init(|| Journal {
        dir: dir.into(),
        role,
    });
    if log::set_logger(journal).is_ok() {
        log::set_max_level(LevelFilter::Debug);
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            log::error!("panic: {info}");
            previous(info);
        }));
    }
    log::info!(
        "Zankyo {} {}-{} started",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
}

pub fn recent(dir: &Path) -> io::Result<Vec<String>> {
    use std::io::{Read, Seek, SeekFrom};
    let journal = Journal {
        dir: dir.into(),
        role: "ui",
    };
    let _guard = journal.guard()?;
    let mut rows = Vec::new();
    for name in ["audio.log", "audio.1.log"] {
        let mut f = match File::open(dir.join(name)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            other => other?,
        };
        let offset = f.metadata()?.len().saturating_sub(128 * 1024);
        f.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes)?;
        let text = String::from_utf8_lossy(&bytes);
        let mut lines = text.lines();
        if offset > 0 {
            lines.next();
        }
        rows.extend(lines.rev().take(250 - rows.len()).map(str::to_owned));
        if rows.len() == 250 {
            break;
        }
    }
    Ok(rows)
}

pub fn clear(dir: &Path) -> io::Result<()> {
    let journal = Journal {
        dir: dir.into(),
        role: "ui",
    };
    let _guard = journal.guard()?;
    for name in ["audio.log", "audio.1.log"] {
        if let Err(e) = fs::remove_file(dir.join(name))
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(e);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/diagnostics.rs"]
mod tests;
