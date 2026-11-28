use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use padbridge_ffi::now_iso_timestamp;

pub const MAX_LOG_BYTES: u64 = 1_048_576;

#[allow(dead_code)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Error = 1,
    Warn = 2,
    Info = 3,
    Debug = 4,
}

impl LogLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            LogLevel::Error => "ERROR",
            LogLevel::Warn => "WARN",
            LogLevel::Info => "INFO",
            LogLevel::Debug => "DEBUG",
        }
    }
}

#[allow(dead_code)]
pub struct FileLogger {
    path: PathBuf,
    max_level: LogLevel,
    max_bytes: u64,
    lock: Mutex<()>,
}

impl FileLogger {
    pub fn new(path: PathBuf, max_level: LogLevel, max_bytes: u64) -> Self {
        Self {
            path,
            max_level,
            max_bytes: max_bytes.max(1024),
            lock: Mutex::new(()),
        }
    }

    #[allow(dead_code)]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn log(&self, level: LogLevel, message: &str) {
        if level > self.max_level {
            return;
        }
        let Ok(_guard) = self.lock.lock() else {
            return;
        };
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }

        if let Ok(meta) = fs::metadata(&self.path)
            && meta.len() >= self.max_bytes
        {
            let rotated = PathBuf::from(format!("{}.1", self.path.display()));
            let _ = fs::remove_file(&rotated);
            let _ = fs::rename(&self.path, &rotated);
        }

        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let ts = now_iso_timestamp();
            let _ = writeln!(file, "[{ts}] [{}] {message}", level.as_str());
        }
    }
}

static GLOBAL_LOGGER: OnceLock<FileLogger> = OnceLock::new();

pub fn default_log_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        return dir.join("logs").join("padbridge.log");
    }
    PathBuf::from("logs").join("padbridge.log")
}

pub fn init_default_logger() {
    let _ = GLOBAL_LOGGER
        .get_or_init(|| FileLogger::new(default_log_path(), LogLevel::Info, MAX_LOG_BYTES));
}

pub fn log_info(msg: &str) {
    if let Some(l) = GLOBAL_LOGGER.get() {
        l.log(LogLevel::Info, msg);
    }
}

#[allow(dead_code)]
pub fn log_warn(msg: &str) {
    if let Some(l) = GLOBAL_LOGGER.get() {
        l.log(LogLevel::Warn, msg);
    }
}

pub fn log_error(msg: &str) {
    if let Some(l) = GLOBAL_LOGGER.get() {
        l.log(LogLevel::Error, msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logger_filters_levels_and_rotates_on_size() {
        let dir = std::env::temp_dir().join(format!("padbridge_log_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let log_path = dir.join("padbridge.log");

        let logger = FileLogger::new(log_path.clone(), LogLevel::Info, 1024);
        logger.log(LogLevel::Debug, "should-not-appear");
        let payload = "x".repeat(300);
        for _ in 0..6 {
            logger.log(LogLevel::Info, &payload);
        }

        let rotated = PathBuf::from(format!("{}.1", log_path.display()));
        assert!(log_path.is_file());
        assert!(rotated.is_file());
        let active_text = fs::read_to_string(&log_path).unwrap();
        assert!(!active_text.contains("should-not-appear"));

        let _ = fs::remove_dir_all(&dir);
    }
}
