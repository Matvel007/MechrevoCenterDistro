use serde_json::{Map, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_BYTES: u64 = 512 * 1024;
const MAX_FILES: usize = 3;
const MAX_CONSOLE_LINES: usize = 10_000;
const MAX_UI_MESSAGE: usize = 8192;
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
    if max_files <= 1 {
        let _ = fs::remove_file(path);
        return;
    }
    for index in (2..max_files).rev() {
        let old = path.with_extension(format!("jsonl.{}", index - 1));
        let new = path.with_extension(format!("jsonl.{index}"));
        let _ = fs::rename(old, new);
    }
    let _ = fs::rename(path, path.with_extension("jsonl.1"));
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

fn iso_timestamp(millis: u64) -> String {
    let total_seconds = millis / 1000;
    let days = (total_seconds / 86_400) as i64;
    let seconds = total_seconds % 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60,
        millis % 1000
    )
}

fn single_line(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn console_component(event: &str) -> &'static str {
    if event.starts_with("turbo_") {
        "performance.turbo"
    } else if event.starts_with("charge_") || event.starts_with("charging_") {
        "power.charging"
    } else if event.starts_with("profile_") {
        "performance.profile"
    } else if event.starts_with("refresh_rate_") {
        "display.rate"
    } else if event.starts_with("serial_") {
        "system.serial"
    } else if event.starts_with("diagnostics_") {
        "console.diagnostics"
    } else if event.starts_with("monitor_") {
        "monitor"
    } else if event.starts_with("fan_") {
        "cooling.fan"
    } else if event == "power_signals_ready" || event == "power_signal_error" {
        "power"
    } else if event == "process_start"
        || event == "process_finish"
        || event == "panic"
        || event == "unknown_ui_message"
        || event == "ui_log_rejected"
    {
        "ui"
    } else {
        "app"
    }
}

fn console_level(event: &str, fields: &Value) -> &'static str {
    let lower = event.to_ascii_lowercase();
    let outcome = fields
        .get("outcome")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let failed = fields.get("success") == Some(&Value::Bool(false))
        || fields.get("ok") == Some(&Value::Bool(false))
        || [
            "fail",
            "error",
            "denied",
            "mismatch",
            "changed",
            "unavailable",
            "rejected",
            "cancel",
        ]
        .iter()
        .any(|part| outcome.contains(part));
    if lower == "panic"
        || lower.contains("error")
        || lower.contains("fail")
        || lower.contains("rejected")
        || failed
    {
        "ERROR"
    } else if lower.contains("skipped")
        || lower.contains("cancel")
        || ["busy", "restored", "cancelled", "unchanged"]
            .iter()
            .any(|part| outcome == *part)
    {
        "WARN"
    } else {
        "INFO"
    }
}

fn console_message(event: &str, fields: &Value) -> String {
    let mut message = single_line(event);
    if let Some(object) = fields.as_object() {
        for (key, value) in object {
            if key == "request_id" {
                continue;
            }
            let value = match value {
                Value::String(value) => value.clone(),
                Value::Null => "null".to_owned(),
                other => other.to_string(),
            };
            message.push_str(" · ");
            message.push_str(key);
            message.push('=');
            message.push_str(&single_line(&value));
        }
    }
    message
}

fn format_console_record(line: &str) -> Option<String> {
    let mut value: Value = serde_json::from_str(line).ok()?;
    value = redact(value);
    let timestamp = value.get("ts").and_then(Value::as_u64).unwrap_or(0);
    let event = value
        .get("event")
        .and_then(Value::as_str)
        .unwrap_or("event");
    let fields = value.get("fields").cloned().unwrap_or(Value::Null);
    if event == "ui_event" {
        let object = fields.as_object()?;
        let level = object.get("level").and_then(Value::as_str).unwrap_or("");
        let component = object
            .get("component")
            .and_then(Value::as_str)
            .unwrap_or("");
        let request = object
            .get("request_id")
            .and_then(Value::as_str)
            .unwrap_or("-");
        let message = object.get("message").and_then(Value::as_str).unwrap_or("");
        if !matches!(level, "INFO" | "WARN" | "ERROR" | "DEMO") || message.is_empty() {
            return None;
        }
        return Some(format!(
            "{}  {level}  {}  {}  {}",
            iso_timestamp(timestamp),
            single_line(component),
            single_line(request),
            single_line(message)
        ));
    }
    let level = console_level(event, &fields);
    let component = console_component(event);
    let request = fields
        .get("request_id")
        .and_then(Value::as_str)
        .or_else(|| value.get("session_id").and_then(Value::as_str))
        .unwrap_or("-");
    Some(format!(
        "{}  {level}  {component}  {}  {}",
        iso_timestamp(timestamp),
        single_line(request),
        console_message(event, &fields)
    ))
}

fn validate_ui_field(value: Option<&Value>, max: usize) -> Option<String> {
    let value = value?.as_str()?;
    if value.is_empty() || value.len() > max || value.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(value.to_owned())
}

pub fn ui_event(json: &str) -> bool {
    let Ok(Value::Array(parts)) = serde_json::from_str::<Value>(json) else {
        return false;
    };
    let [level, component, request_id, message] = parts.as_slice() else {
        return false;
    };
    let Some(level) = level
        .as_str()
        .filter(|level| matches!(*level, "INFO" | "WARN" | "ERROR" | "DEMO"))
    else {
        return false;
    };
    let Some(component) = validate_ui_field(Some(component), 80) else {
        return false;
    };
    let Some(request_id) = validate_ui_field(Some(request_id), 80) else {
        return false;
    };
    let Some(message) = message
        .as_str()
        .filter(|message| !message.is_empty() && message.len() <= MAX_UI_MESSAGE)
    else {
        return false;
    };
    init().event(
        "ui_event",
        serde_json::json!({
            "level": level,
            "component": component,
            "request_id": request_id,
            "message": message,
        }),
    );
    true
}

fn sensitive_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "username",
        "user_name",
        "home",
        "path",
        "file",
        "directory",
        "serial",
        "dmi",
        "bdf",
        "pci",
        "battery_serial",
        "env",
        "token",
        "address",
        "dbus",
        "mac",
        "bssid",
        "ip",
        "ssid",
        "network",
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

pub fn console_lines() -> Vec<String> {
    init().console_lines()
}

impl Logger {
    fn console_lines(&self) -> Vec<String> {
        let Some(path) = self
            .file
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|log| log.path.clone()))
        else {
            return Vec::new();
        };
        let mut paths = Vec::new();
        for index in (1..self.max_files).rev() {
            paths.push(path.with_extension(format!("jsonl.{index}")));
        }
        paths.push(path);
        let mut lines = Vec::new();
        for path in paths {
            let Ok(contents) = fs::read_to_string(path) else {
                continue;
            };
            lines.extend(contents.lines().filter_map(format_console_record));
        }
        if lines.len() > MAX_CONSOLE_LINES {
            lines.drain(..lines.len() - MAX_CONSOLE_LINES);
        }
        lines
    }
}

fn bundle_lines(logger: &Logger) -> Vec<String> {
    let Ok(guard) = logger.file.lock() else {
        return Vec::new();
    };
    let Some(log) = guard.as_ref() else {
        return Vec::new();
    };
    fs::read_to_string(&log.path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            serde_json::from_str::<Value>(line)
                .ok()
                .and_then(|value| serde_json::to_string(&redact(value)).ok())
        })
        .collect()
}

fn write_private(path: &Path, contents: &[u8]) -> io::Result<()> {
    fs::write(path, contents)?;
    set_mode(path, 0o600);
    Ok(())
}

/// Write a redacted diagnostic bundle into a directory selected by the user.
///
/// The caller supplies the parent directory from a native folder chooser. A
/// private child directory is created so no world-readable temporary files are
/// needed and the bundle can be attached as a directory by a support workflow.
pub fn write_bundle(parent: &Path, capabilities: Option<Value>) -> io::Result<PathBuf> {
    let logger = init();
    fs::create_dir_all(parent)?;
    let name = format!(
        "mechrevo-diagnostics-{}-{}",
        logger.session_id,
        now_millis()
    );
    let bundle = parent.join(name);
    fs::create_dir(&bundle)?;
    set_mode(&bundle, 0o700);

    let lines = bundle_lines(logger);
    let errors: Vec<Value> = lines
        .iter()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|value| {
            let event = value
                .get("event")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let text = value.to_string().to_ascii_lowercase();
            event == "panic"
                || event.contains("error")
                || text.contains("error")
                || text.contains("failed")
                || text.contains("panic")
        })
        .collect();
    let manifest = serde_json::json!({
        "schema": "mechrevo-diagnostics",
        "version": 1,
        "application": super::VERSION,
        "format": "directory",
        "files": ["manifest.json", "environment.json", "session.jsonl",
                  "errors.json", "capabilities.json", "README.txt"],
    });
    let environment = serde_json::json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "kernel": fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok().map(|value| value.trim().to_owned()),
    });
    let capabilities = redact(capabilities.unwrap_or(Value::Null));
    let readme = concat!(
        "MechrevoCenterDistro diagnostic bundle\n",
        "Schema version: 1\n\n",
        "Privacy: this bundle is redacted before it is written. It excludes ",
        "user names, home paths, serials, PCI addresses, network identifiers, ",
        "tokens, curve data, D-Bus addresses, and secrets. Review the files ",
        "before sharing them.\n"
    );

    write_private(
        &bundle.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?.as_slice(),
    )?;
    write_private(
        &bundle.join("environment.json"),
        serde_json::to_vec_pretty(&redact(environment))?.as_slice(),
    )?;
    write_private(
        &bundle.join("session.jsonl"),
        format!("{}\n", lines.join("\n")).as_bytes(),
    )?;
    write_private(
        &bundle.join("errors.json"),
        serde_json::to_vec_pretty(&errors)?.as_slice(),
    )?;
    write_private(
        &bundle.join("capabilities.json"),
        serde_json::to_vec_pretty(&capabilities)?.as_slice(),
    )?;
    write_private(&bundle.join("README.txt"), readme.as_bytes())?;
    Ok(bundle)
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
        assert!(value.get("path").is_none());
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

    #[test]
    fn bundle_has_schema_and_redacts_sensitive_values() {
        let root = std::env::temp_dir().join(format!("mcd-bundle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        event(
            "bundle_test_failed",
            serde_json::json!({
                "username": "alice",
                "secret": "do-not-share",
                "path": "/home/alice/private",
                "safe": "kept"
            }),
        );
        let bundle = write_bundle(
            &root,
            Some(serde_json::json!({
                "model": "test",
                "mac": "00:11:22:33:44:55",
                "curve": {"duty": 90},
                "safe": true
            })),
        )
        .unwrap();
        let manifest: Value =
            serde_json::from_slice(&fs::read(bundle.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["schema"], "mechrevo-diagnostics");
        assert_eq!(manifest["version"], 1);
        let session = fs::read_to_string(bundle.join("session.jsonl")).unwrap();
        let capabilities = fs::read_to_string(bundle.join("capabilities.json")).unwrap();
        let all = session + &capabilities;
        assert!(!all.contains("alice"));
        assert!(!all.contains("do-not-share"));
        assert!(!all.contains("00:11:22"));
        assert!(!all.contains("\"curve\":"));
        assert!(all.contains("kept") || all.contains("true"));
        assert!(bundle.join("README.txt").exists());
        let _ = fs::remove_dir_all(root);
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
        assert!(!root.join("logs/ui.jsonl.2").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn console_history_formats_redacted_events_and_ui_logs() {
        let root = std::env::temp_dir().join(format!(
            "mcd-console-{}-{}",
            std::process::id(),
            now_millis()
        ));
        let path = root.join("logs/ui.jsonl");
        let logger = Logger::new(Some(path), 10_000, 3);
        logger.event(
            "turbo_started",
            serde_json::json!({"request_id": "r-1", "before": true, "requested": false}),
        );
        logger.event(
            "turbo_finished",
            serde_json::json!({"request_id": "r-1", "outcome": "success", "readback": false}),
        );
        logger.event(
            "serial_read_finished",
            serde_json::json!({
                "request_id": "r-2", "ok": false, "outcome": "denied",
                "path": "/home/alice/private"
            }),
        );
        let ui = format_console_record(
            &serde_json::to_string(&serde_json::json!({
                "ts": 1_700_000_000_123u64,
                "session_id": "s-1",
                "event": "ui_event",
                "fields": {
                    "level": "INFO", "component": "performance.turbo",
                    "request_id": "ui-7", "message": "turbo done"
                }
            }))
            .unwrap(),
        )
        .unwrap();
        assert!(
            ui.starts_with("2023-11-14T22:13:20.123Z  INFO  performance.turbo  ui-7  turbo done")
        );
        let lines = logger.console_lines();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("  INFO  performance.turbo  r-1  turbo_started"));
        assert!(lines[0].contains("before=true"));
        assert!(lines[1].contains("  INFO  performance.turbo  r-1  turbo_finished"));
        assert!(lines[2].contains("  ERROR  system.serial  r-2  serial_read_finished"));
        assert!(!lines[2].contains("alice"));
        let _ = fs::remove_dir_all(&root);
    }
}
