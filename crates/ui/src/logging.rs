use serde_json::{Map, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_BYTES: u64 = 512 * 1024;
const MAX_FILES: usize = 3;
static IDS: AtomicU64 = AtomicU64::new(1);
static LOGGER: OnceLock<Logger> = OnceLock::new();

pub struct Logger {
    session_id: String,
    file: Mutex<Option<LogFile>>,
    max_bytes: u64,
    max_files: usize,
}

struct LogFile {
    path: PathBuf,
    file: File,
}

impl Logger {
    fn new(path: Option<PathBuf>, max_bytes: u64, max_files: usize) -> Self {
        let file = path.and_then(|path| {
            path.clone().parent().and_then(|parent| {
                if fs::create_dir_all(parent).is_err() {
                    return None;
                }
                set_mode(parent, 0o700);
                open_log(&path).ok().map(|file| LogFile { path, file })
            })
        });
        Self {
            session_id: format!(
                "s-{}-{:x}",
                std::process::id(),
                IDS.fetch_add(1, Ordering::Relaxed)
            ),
            file: Mutex::new(file),
            max_bytes,
            max_files: max_files.max(1),
        }
    }

    fn event(&self, name: &str, fields: Value) {
        let mut record = Map::new();
        record.insert("ts".into(), Value::from(now_millis() as u64));
        record.insert("session_id".into(), Value::from(self.session_id.clone()));
        record.insert("event".into(), Value::from(name));
        record.insert("fields".into(), redact(fields));
        let Ok(mut line) = serde_json::to_vec(&Value::Object(record)) else {
            return;
        };
        line.push(b'\n');

        let Ok(mut guard) = self.file.lock() else {
            return;
        };
        if let Some(log) = guard.as_mut() {
            let too_large = log
                .file
                .metadata()
                .map(|m| m.len() + line.len() as u64 > self.max_bytes)
                .unwrap_or(false);
            if too_large {
                rotate(&log.path, self.max_files);
                match open_log(&log.path) {
                    Ok(file) => log.file = file,
                    Err(_) => *guard = None,
                }
            }
        }
        if let Some(log) = guard.as_mut() {
            if log.file.write_all(&line).is_err() {
                *guard = None;
            }
        } else {
            let _ = std::io::stderr().write_all(&line);
        }
    }
}

fn open_log(path: &Path) -> std::io::Result<File> {
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    set_mode(path, 0o600);
    Ok(file)
}

fn set_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
    }
}

fn rotate(path: &Path, max_files: usize) {
    for index in (1..max_files).rev() {
        let old = path.with_extension(format!("jsonl.{index}"));
        let new = path.with_extension(format!("jsonl.{}", index + 1));
        let _ = fs::rename(old, new);
    }
    let _ = fs::rename(path, path.with_extension("jsonl.1"));
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

fn sensitive_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "username",
        "user_name",
        "home",
        "serial",
        "dmi",
        "bdf",
        "pci",
        "battery_serial",
        "env",
        "token",
        "address",
        "curve",
        "secret",
        "password",
    ]
    .iter()
    .any(|part| key.contains(part))
}

fn redact(value: Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .into_iter()
                .filter(|(key, _)| !sensitive_key(key))
                .map(|(key, value)| (key, redact(value)))
                .collect(),
        ),
        Value::Array(values) => Value::Array(values.into_iter().map(redact).collect()),
        Value::String(value) if value.contains("/home/") || value.contains("/root/") => {
            Value::String("[redacted-path]".into())
        }
        other => other,
    }
}

pub fn init() -> &'static Logger {
    LOGGER.get_or_init(|| {
        let state = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                gtk::glib::user_config_dir()
                    .parent()
                    .map(|p| p.join(".local/state"))
            });
        let path = state.map(|root| root.join(super::NAME).join("logs/ui.jsonl"));
        Logger::new(path, MAX_BYTES, MAX_FILES)
    })
}

pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|_| {
        let panic_id = format!(
            "p-{}-{:x}",
            std::process::id(),
            IDS.fetch_add(1, Ordering::Relaxed)
        );
        init().event("panic", serde_json::json!({"panic_id": panic_id}));
    }));
}

pub fn request_id() -> String {
    format!(
        "r-{}-{:x}",
        std::process::id(),
        IDS.fetch_add(1, Ordering::Relaxed)
    )
}

pub fn event(name: &str, fields: Value) {
    init().event(name, fields);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redaction_removes_sensitive_fields_and_paths() {
        let value = redact(serde_json::json!({
            "username": "alice", "serial": "secret",
            "nested": {"curve": {"duty": 90}, "count": 2},
            "path": "/home/alice/private", "safe": "balanced"
        }));
        assert!(value.get("username").is_none());
        assert!(value.get("serial").is_none());
        assert!(value["nested"].get("curve").is_none());
        assert_eq!(value["path"], "[redacted-path]");
        assert_eq!(value["safe"], "balanced");
    }

    #[test]
    fn ids_are_unique_and_have_safe_formats() {
        let first = request_id();
        let second = request_id();
        assert_ne!(first, second);
        assert!(first.starts_with("r-"));
        assert!(init().session_id.starts_with("s-"));
    }

    #[cfg(unix)]
    #[test]
    fn log_file_is_private_and_rotates() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("mcd-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let path = root.join("logs/ui.jsonl");
        let logger = Logger::new(Some(path.clone()), 80, 2);
        logger.event("one", serde_json::json!({"value": "a"}));
        logger.event("two", serde_json::json!({"value": "b"}));
        logger.event("three", serde_json::json!({"value": "c"}));
        assert_eq!(
            fs::metadata(root.join("logs"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(root.join("logs/ui.jsonl.1").exists());
        let _ = fs::remove_dir_all(root);
    }
}
