use std::sync::{Arc, Mutex};
use chrono::Local;

#[derive(Clone, Debug, PartialEq)]
pub enum LogLevel {
    Info,
    Ok,
    Warn,
    Fail,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub level: LogLevel,
    pub message: String,
}

#[derive(Clone)]
pub struct Logger {
    entries: Arc<Mutex<Vec<LogEntry>>>,
    log_file: Option<std::path::PathBuf>,
}

impl Logger {
    pub fn new(log_file: Option<std::path::PathBuf>) -> Self {
        Self {
            entries: Arc::new(Mutex::new(Vec::new())),
            log_file,
        }
    }

    fn write(&self, level: LogLevel, msg: &str) {
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
        let prefix = match level {
            LogLevel::Ok => "OK: ",
            LogLevel::Warn => "WARN: ",
            LogLevel::Fail => "FAIL: ",
            LogLevel::Info => "",
        };
        let full = format!("[{}] {}{}", ts, prefix, msg);

        if let Ok(mut entries) = self.entries.lock() {
            entries.push(LogEntry {
                level,
                message: full.clone(),
            });
        }

        if let Some(path) = &self.log_file {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(f, "{}", full);
            }
        }
    }

    pub fn info(&self, msg: &str) {
        self.write(LogLevel::Info, msg);
    }
    pub fn ok(&self, msg: &str) {
        self.write(LogLevel::Ok, msg);
    }
    pub fn warn(&self, msg: &str) {
        self.write(LogLevel::Warn, msg);
    }
    pub fn fail(&self, msg: &str) {
        self.write(LogLevel::Fail, msg);
    }

    pub fn entries(&self) -> Vec<LogEntry> {
        self.entries.lock().map(|e| e.clone()).unwrap_or_default()
    }

    pub fn text(&self) -> String {
        self.entries()
            .iter()
            .map(|e| e.message.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}
