//! Tiny file logger (no extra dependencies).
//!
//! Writes to `<data_dir>/logs/slate.log`, rotates at 1 MB keeping one previous file
//! (`slate.log.1`). Info level in release builds, debug in debug builds; third-party crates
//! are limited to warnings. Messages must never contain task titles or notes: callers log
//! ids, counts and error codes only.
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use log::{Level, LevelFilter, Log, Metadata, Record};

const MAX_BYTES: u64 = 1024 * 1024;
const FILE_NAME: &str = "slate.log";
const OLD_FILE_NAME: &str = "slate.log.1";

struct Sink {
    file: Option<File>,
    written: u64,
}

pub struct FileLogger {
    dir: PathBuf,
    sink: Mutex<Sink>,
    own_level: LevelFilter,
}

impl FileLogger {
    fn open_file(dir: &Path) -> Option<(File, u64)> {
        let path = dir.join(FILE_NAME);
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok()?;
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        Some((file, len))
    }

    fn rotate(&self, sink: &mut Sink) {
        sink.file = None;
        let old = self.dir.join(OLD_FILE_NAME);
        // Windows cannot rename over an existing file.
        let _ = fs::remove_file(&old);
        let _ = fs::rename(self.dir.join(FILE_NAME), &old);
        match Self::open_file(&self.dir) {
            Some((f, len)) => {
                sink.file = Some(f);
                sink.written = len;
            }
            None => sink.written = 0,
        }
    }

    fn is_own_target(target: &str) -> bool {
        target.starts_with("slate") // slate, slate_lib, slate_core
    }
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        if Self::is_own_target(metadata.target()) {
            metadata.level() <= self.own_level
        } else {
            metadata.level() <= Level::Warn
        }
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} {:<5} [{}] {}\n",
            chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ"),
            record.level(),
            record.target(),
            record.args()
        );
        if cfg!(debug_assertions) {
            eprint!("{line}");
        }
        let mut sink = match self.sink.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if sink.written + line.len() as u64 > MAX_BYTES {
            self.rotate(&mut sink);
        }
        if let Some(f) = sink.file.as_mut() {
            if f.write_all(line.as_bytes()).is_ok() {
                sink.written += line.len() as u64;
            }
        }
    }

    fn flush(&self) {
        if let Ok(mut sink) = self.sink.lock() {
            if let Some(f) = sink.file.as_mut() {
                let _ = f.flush();
            }
        }
    }
}

/// Install the logger and a panic hook that records panics. Safe to call once; a second
/// call (or a failure to create the directory) leaves logging to stderr in debug builds only.
pub fn init(log_dir: &Path) {
    let own_level = if cfg!(debug_assertions) {
        LevelFilter::Debug
    } else {
        LevelFilter::Info
    };
    if let Err(e) = fs::create_dir_all(log_dir) {
        eprintln!("slate: cannot create log directory: {e}");
    }
    let (file, written) = match FileLogger::open_file(log_dir) {
        Some((f, w)) => (Some(f), w),
        None => (None, 0),
    };
    let logger = FileLogger {
        dir: log_dir.to_path_buf(),
        sink: Mutex::new(Sink { file, written }),
        own_level,
    };
    // Leaked once for the lifetime of the process (log requires a 'static logger).
    if log::set_logger(Box::leak(Box::new(logger))).is_ok() {
        log::set_max_level(own_level);
    }
    install_panic_hook();
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown".into());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".into()
        };
        let thread = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();
        log::error!("panic in thread '{thread}' at {location}: {payload}");
        log::logger().flush();
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_when_limit_exceeded() {
        let dir = std::env::temp_dir().join(format!("slate-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (file, written) = FileLogger::open_file(&dir).unwrap();
        let logger = FileLogger {
            dir: dir.clone(),
            sink: Mutex::new(Sink {
                file: Some(file),
                written,
            }),
            own_level: LevelFilter::Info,
        };
        let msg = "x".repeat(1000);
        for _ in 0..1100 {
            logger.log(
                &Record::builder()
                    .args(format_args!("{msg}"))
                    .level(Level::Info)
                    .target("slate_lib")
                    .build(),
            );
        }
        assert!(dir.join(OLD_FILE_NAME).exists());
        assert!(fs::metadata(dir.join(FILE_NAME)).unwrap().len() <= MAX_BYTES);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn filters_foreign_targets_below_warn() {
        let logger = FileLogger {
            dir: PathBuf::new(),
            sink: Mutex::new(Sink {
                file: None,
                written: 0,
            }),
            own_level: LevelFilter::Info,
        };
        assert!(!logger.enabled(
            &Metadata::builder()
                .level(Level::Info)
                .target("tao::platform")
                .build()
        ));
        assert!(logger.enabled(
            &Metadata::builder()
                .level(Level::Warn)
                .target("tao::platform")
                .build()
        ));
        assert!(logger.enabled(
            &Metadata::builder()
                .level(Level::Info)
                .target("slate_lib::scheduler")
                .build()
        ));
        assert!(!logger.enabled(
            &Metadata::builder()
                .level(Level::Debug)
                .target("slate_core")
                .build()
        ));
    }
}
