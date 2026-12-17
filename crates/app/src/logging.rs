use jiff::{Span, ZonedDateTime, civil::Date};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once, OnceLock};

const LOG_PREFIX: &str = "capin-";
const LOG_SUFFIX: &str = ".log";
const KEEP_DAYS: i64 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Off,
    Error,
    Warn,
    Info,
    Debug,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
        }
    }

    fn from_env() -> Self {
        match std::env::var("CAPIN_LOG")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "debug" | "trace" => Self::Debug,
            "warn" | "warning" => Self::Warn,
            "error" => Self::Error,
            "off" | "none" => Self::Off,
            _ => Self::Info,
        }
    }
}

fn redact(message: &str) -> String {
    let mut text = message.to_owned();
    for key in ["USERPROFILE", "HOME"] {
        let Ok(home) = std::env::var(key) else {
            continue;
        };
        let home = home.trim_end_matches(['/', '\\']);
        if home.len() <= 3 {
            continue;
        }
        text = text.replace(home, "~");
        let slashed = home.replace('\\', "/");
        if slashed != home {
            text = text.replace(&slashed, "~");
        }
    }
    text
}

struct Logger {
    file: Option<File>,
    date: Date,
    level: Level,
}

static LOGGER: OnceLock<Mutex<Logger>> = OnceLock::new();
static INIT: Once = Once::new();

pub fn init() {
    INIT.call_once(|| {
        let level = Level::from_env();
        let date = ZonedDateTime::now().date();
        let directory = log_directory();
        let _ = std::fs::create_dir_all(&directory);
        migrate_legacy_files(&directory, date);
        prune_old_files(&directory, date);
        let file = open_log_file(&directory, date);
        let _ = LOGGER.set(Mutex::new(Logger { file, date, level }));
        platform_capture::set_log_hook(capture_hook);

        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let payload = if let Some(message) = info.payload().downcast_ref::<&str>() {
                (*message).to_owned()
            } else if let Some(message) = info.payload().downcast_ref::<String>() {
                message.clone()
            } else {
                "unknown panic payload".to_owned()
            };
            let location = info
                .location()
                .map(|location| format!("{}:{}", location.file(), location.line()))
                .unwrap_or_else(|| "unknown location".to_owned());
            write(Level::Error, "panic", &format!("{payload} at {location}"));
            previous(info);
        }));
    });
}

pub fn write(level: Level, target: &str, message: &str) {
    let Some(logger) = LOGGER.get() else {
        return;
    };
    let Ok(mut logger) = logger.lock() else {
        return;
    };
    if level > logger.level {
        return;
    }

    let now = ZonedDateTime::now();
    let date = now.date();
    if date != logger.date {
        roll_over(&mut logger, date);
    }

    let message = redact(message);
    let line = format!(
        "{} {:<5} {}: {}\n",
        now.strftime("%Y-%m-%dT%H:%M:%S%.3f%:z"),
        level.label(),
        target,
        message
    );
    if cfg!(debug_assertions) {
        eprint!("{line}");
    }

    if let Some(file) = logger.file.as_mut()
        && file.write_all(line.as_bytes()).is_ok()
    {
        let _ = file.flush();
    }
}

fn capture_hook(message: &str) {
    write(Level::Debug, "capture", message);
}

pub fn log_directory() -> PathBuf {
    crate::paths::logs_dir()
}

pub fn recent_lines(limit: usize) -> Vec<String> {
    let path = log_directory().join(log_file_name(ZonedDateTime::now().date()));
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let mut remaining = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut newlines = 0usize;
    while remaining > 0 {
        let read = remaining.min(8192) as usize;
        remaining -= read as u64;
        let mut chunk = vec![0u8; read];
        if file.seek(SeekFrom::Start(remaining)).is_err() || file.read_exact(&mut chunk).is_err() {
            return Vec::new();
        }
        newlines += chunk.iter().filter(|byte| **byte == b'\n').count();
        chunks.push(chunk);
        if newlines > limit {
            break;
        }
    }
    let mut buffer = Vec::new();
    for chunk in chunks.iter().rev() {
        buffer.extend_from_slice(chunk);
    }
    let text = String::from_utf8_lossy(&buffer);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(limit);
    lines[start..]
        .iter()
        .map(|line| (*line).to_owned())
        .collect()
}

fn log_file_name(date: Date) -> String {
    format!("{LOG_PREFIX}{}{LOG_SUFFIX}", date.strftime("%Y-%m-%d"))
}

fn log_file_date(name: &str) -> Option<Date> {
    Date::strptime(
        "%Y-%m-%d",
        name.strip_prefix(LOG_PREFIX)?.strip_suffix(LOG_SUFFIX)?,
    )
    .ok()
}

fn open_log_file(directory: &Path, date: Date) -> Option<File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join(log_file_name(date)))
        .ok()
}

fn roll_over(logger: &mut Logger, date: Date) {
    let directory = log_directory();
    prune_old_files(&directory, date);
    logger.file = open_log_file(&directory, date);
    logger.date = date;
}

fn prune_old_files(directory: &Path, today: Date) {
    let oldest_kept = today.saturating_sub(Span::new().days(KEEP_DAYS - 1));
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(date) = name.to_str().and_then(log_file_date) else {
            continue;
        };
        if date < oldest_kept {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn migrate_legacy_files(directory: &Path, today: Date) {
    let legacy = directory.join("capin.log");
    if legacy.exists() {
        let current = directory.join(log_file_name(today));
        if current.exists() {
            let _ = std::fs::remove_file(&legacy);
        } else {
            let _ = std::fs::rename(&legacy, &current);
        }
    }
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(index) = name
            .to_str()
            .and_then(|name| name.strip_prefix("capin."))
            .and_then(|name| name.strip_suffix(LOG_SUFFIX))
        else {
            continue;
        };
        if !index.is_empty() && index.bytes().all(|byte| byte.is_ascii_digit()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

macro_rules! log_error {
    ($target:expr, $($arg:tt)*) => {
        $crate::logging::write($crate::logging::Level::Error, $target, &format!($($arg)*))
    };
}

macro_rules! log_warn {
    ($target:expr, $($arg:tt)*) => {
        $crate::logging::write($crate::logging::Level::Warn, $target, &format!($($arg)*))
    };
}

macro_rules! log_info {
    ($target:expr, $($arg:tt)*) => {
        $crate::logging::write($crate::logging::Level::Info, $target, &format!($($arg)*))
    };
}

macro_rules! log_debug {
    ($target:expr, $($arg:tt)*) => {
        $crate::logging::write($crate::logging::Level::Debug, $target, &format!($($arg)*))
    };
}

pub(crate) use {log_debug, log_error, log_info, log_warn};

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_directory(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("capin-logging-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn daily_file_names_round_trip() {
        let date = Date::new(2026, 11, 9).unwrap();
        let name = log_file_name(date);
        assert_eq!(name, "capin-2026-11-09.log");
        assert_eq!(log_file_date(&name), Some(date));
        assert_eq!(log_file_date("capin.log"), None);
        assert_eq!(log_file_date("capin-2026-13-09.log"), None);
    }

    #[test]
    fn prune_keeps_seven_calendar_days() {
        let directory = temp_directory("prune");
        let today = Date::new(2026, 11, 9).unwrap();
        for offset in 0..=KEEP_DAYS {
            let date = today.saturating_sub(Span::new().days(offset));
            std::fs::write(directory.join(log_file_name(date)), b"x").unwrap();
        }
        std::fs::write(directory.join("notes.txt"), b"x").unwrap();

        prune_old_files(&directory, today);

        for offset in 0..KEEP_DAYS {
            let date = today.saturating_sub(Span::new().days(offset));
            assert!(directory.join(log_file_name(date)).exists());
        }
        let pruned = today.saturating_sub(Span::new().days(KEEP_DAYS));
        assert!(!directory.join(log_file_name(pruned)).exists());
        assert!(directory.join("notes.txt").exists());
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn legacy_rotation_is_folded_into_today() {
        let directory = temp_directory("legacy");
        let today = Date::new(2026, 11, 9).unwrap();
        std::fs::write(directory.join("capin.log"), b"legacy").unwrap();
        for index in 1..=3 {
            std::fs::write(directory.join(format!("capin.{index}.log")), b"old").unwrap();
        }

        migrate_legacy_files(&directory, today);

        let current = directory.join(log_file_name(today));
        assert_eq!(std::fs::read(current).unwrap(), b"legacy");
        assert!(!directory.join("capin.log").exists());
        for index in 1..=3 {
            assert!(!directory.join(format!("capin.{index}.log")).exists());
        }
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn redaction_replaces_the_home_prefix() {
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_default();
        let home = home.trim_end_matches(['/', '\\']);
        if home.len() > 3 {
            let message = format!("saved to {home}/pins/pin-1.png");
            let redacted = redact(&message);
            assert!(!redacted.contains(home));
            assert!(redacted.contains("~/pins/pin-1.png"));
        } else {
            assert_eq!(redact("plain"), "plain");
        }
    }
}
