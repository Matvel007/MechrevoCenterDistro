//! Built-in panel brightness. Prefer KDE PowerDevil when available, otherwise
//! use the standard Linux backlight class through logind or direct sysfs.
use gtk::{gio, glib, prelude::*};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SERVICE: &str = "org.kde.ScreenBrightness";
const ROOT: &str = "/org/kde/ScreenBrightness";
const DISPLAY: &str = "org.kde.ScreenBrightness.Display";
const BACKLIGHT_ROOT: &str = "/sys/class/backlight";
const FAILED: &str = "brightnessFailed";
const UNAVAILABLE: &str = "noPanel";
type Props = HashMap<String, glib::Variant>;

enum Backend {
    Kde {
        bus: gio::DBusConnection,
        path: String,
    },
    Sysfs {
        name: String,
        path: PathBuf,
    },
}

struct Panel {
    backend: Backend,
    name: String,
    level: i32,
    max: i32,
}

enum KdeRead {
    Missing,
    Unavailable,
    Ready(Panel),
}

fn properties(bus: &gio::DBusConnection, path: &str, interface: &str) -> Option<Props> {
    bus.call_sync(
        Some(SERVICE),
        path,
        "org.freedesktop.DBus.Properties",
        "GetAll",
        Some(&(interface,).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        500,
        None::<&gio::Cancellable>,
    )
    .ok()?
    .get::<(Props,)>()
    .map(|r| r.0)
}

fn name_has_owner(bus: &gio::DBusConnection, name: &str) -> Option<bool> {
    bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&(name,).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        500,
        None::<&gio::Cancellable>,
    )
    .ok()?
    .get::<(bool,)>()
    .map(|r| r.0)
}

fn read_number(path: &Path) -> Option<i32> {
    fs::read_to_string(path)
        .ok()?
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|value| *value >= 0)
}

fn backlight_priority(kind: &str) -> u8 {
    match kind {
        "raw" => 0,
        "platform" => 1,
        "firmware" => 2,
        "acpi_video" => 3,
        _ => 4,
    }
}

fn write_sysfs(path: &Path, target: i32) -> Result<(), &'static str> {
    let mut file = OpenOptions::new().write(true).open(path).map_err(|error| {
        if error.kind() == ErrorKind::PermissionDenied {
            "denied"
        } else {
            FAILED
        }
    })?;
    file.write_all(format!("{target}\n").as_bytes())
        .map_err(|_| FAILED)
}

fn logind_set(name: &str, target: i32) -> Result<(), &'static str> {
    let bus =
        gio::bus_get_sync(gio::BusType::System, None::<&gio::Cancellable>).map_err(|_| "denied")?;
    let session = bus
        .call_sync(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "GetSession",
            Some(&("self",).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            800,
            None::<&gio::Cancellable>,
        )
        .map_err(|error| super::control::error(error, "denied"))?
        .get::<(glib::variant::ObjectPath,)>()
        .ok_or(FAILED)?
        .0;
    let session = String::from(session);
    bus.call_sync(
        Some("org.freedesktop.login1"),
        &session,
        "org.freedesktop.login1.Session",
        "SetBrightness",
        Some(&("backlight", name, target as u32).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        2000,
        None::<&gio::Cancellable>,
    )
    .map_err(|error| super::control::error(error, FAILED))?;
    Ok(())
}

impl Panel {
    fn read_kde() -> KdeRead {
        let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else {
            return KdeRead::Missing;
        };
        if name_has_owner(&bus, SERVICE) != Some(true) {
            return KdeRead::Missing;
        }
        let Some(root) = properties(&bus, ROOT, SERVICE) else {
            return KdeRead::Unavailable;
        };
        let Some(names) = root
            .get("DisplaysDBusNames")
            .and_then(|value| value.get::<Vec<String>>())
        else {
            return KdeRead::Unavailable;
        };
        let mut selected = None;
        for name in names {
            if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                return KdeRead::Unavailable;
            }
            let path = format!("{ROOT}/{name}");
            let Some(props) = properties(&bus, &path, DISPLAY) else {
                return KdeRead::Unavailable;
            };
            let Some(internal) = props.get("IsInternal").and_then(|v| v.get::<bool>()) else {
                return KdeRead::Unavailable;
            };
            if !internal {
                continue;
            }
            if selected.is_some() {
                return KdeRead::Unavailable;
            }
            selected = Some((name, props));
        }
        let Some((name, props)) = selected else {
            return KdeRead::Unavailable;
        };
        let Some(max) = props.get("MaxBrightness").and_then(|v| v.get::<i32>()) else {
            return KdeRead::Unavailable;
        };
        let Some(level) = props.get("Brightness").and_then(|v| v.get::<i32>()) else {
            return KdeRead::Unavailable;
        };
        if max <= 0 || !(0..=max).contains(&level) {
            return KdeRead::Unavailable;
        }
        let path = format!("{ROOT}/{name}");
        KdeRead::Ready(Self {
            backend: Backend::Kde { bus, path },
            name,
            level,
            max,
        })
    }

    fn read_sysfs_at(root: &Path) -> Option<Self> {
        let mut devices = Vec::new();
        for entry in fs::read_dir(root).ok()?.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            {
                continue;
            }
            let path = entry.path();
            let Some(max) = read_number(&path.join("max_brightness")) else {
                continue;
            };
            let Some(level) = read_number(&path.join("brightness")) else {
                continue;
            };
            if max <= 0 || level > max {
                continue;
            }
            let kind = fs::read_to_string(path.join("type"))
                .map(|value| value.trim().to_ascii_lowercase())
                .unwrap_or_default();
            devices.push((backlight_priority(&kind), name, path, level, max));
        }
        let kind = devices.iter().map(|device| device.0).min()?;
        let mut matching = devices.into_iter().filter(|device| device.0 == kind);
        let (_, name, path, level, max) = matching.next()?;
        if matching.next().is_some() {
            return None;
        }
        Some(Self {
            backend: Backend::Sysfs {
                name: name.clone(),
                path,
            },
            name,
            level,
            max,
        })
    }

    fn read_sysfs() -> Option<Self> {
        #[cfg(test)]
        if let Some(root) = std::env::var_os("MECHREVO_TEST_SYSFS") {
            return Self::read_sysfs_at(Path::new(&root));
        }
        Self::read_sysfs_at(Path::new(BACKLIGHT_ROOT))
    }

    fn read() -> Option<Self> {
        match Self::read_kde() {
            KdeRead::Ready(panel) => Some(panel),
            KdeRead::Missing => Self::read_sysfs(),
            KdeRead::Unavailable => None,
        }
    }

    fn token(&self) -> String {
        match &self.backend {
            Backend::Kde { .. } => format!("{}:{}:{}", self.name, self.max, self.level),
            Backend::Sysfs { .. } => {
                format!("sysfs:{}:{}:{}", self.name, self.max, self.level)
            }
        }
    }

    fn set(&self, target: i32) -> Result<(), &'static str> {
        if !(1..=self.max).contains(&target) {
            return Err(FAILED);
        }
        if self.level == target {
            return Ok(());
        }
        match &self.backend {
            Backend::Kde { bus, path } => {
                bus.call_sync(
                    Some(SERVICE),
                    path,
                    DISPLAY,
                    "SetBrightness",
                    Some(&(target, 0u32).to_variant()),
                    None,
                    gio::DBusCallFlags::NO_AUTO_START,
                    2000,
                    None::<&gio::Cancellable>,
                )
                .map_err(|e| super::control::error(e, FAILED))?;
                let after = match Self::read_kde() {
                    KdeRead::Ready(panel) => panel,
                    _ => return Err(FAILED),
                };
                if after.name == self.name && after.max == self.max && after.level == target {
                    Ok(())
                } else {
                    Err(FAILED)
                }
            }
            Backend::Sysfs { name, path } => {
                let brightness = path.join("brightness");
                match write_sysfs(&brightness, target) {
                    Ok(()) => {}
                    Err("denied") => logind_set(name, target)?,
                    Err(reason) => return Err(reason),
                }
                for _ in 0..4 {
                    if read_number(&brightness) == Some(target) {
                        return Ok(());
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                Err(FAILED)
            }
        }
    }
}

pub fn snapshot() -> Value {
    Panel::read().map_or(Value::Null, |p| {
        json!({
            "token":p.token(), "percent":100.0 * f64::from(p.level) / f64::from(p.max)
        })
    })
}

fn target(max: i32, percent: &str) -> Option<i32> {
    let percent = percent
        .parse::<i64>()
        .ok()
        .filter(|v| (1..=100).contains(v))?;
    Some(((i64::from(max) * percent + 50) / 100).max(1) as i32)
}

pub fn apply(request: &str) -> Result<(), &'static str> {
    let (token, percent) = request.rsplit_once(':').ok_or(FAILED)?;
    let panel = Panel::read().ok_or(UNAVAILABLE)?;
    // Reject a drag that began before hotplug or a desktop brightness change.
    if panel.token() != token {
        return Err(FAILED);
    }
    panel.set(target(panel.max, percent).ok_or(FAILED)?)
}

#[cfg(test)]
fn apply_sysfs_at(root: &Path, request: &str) -> Result<(), &'static str> {
    let (token, percent) = request.rsplit_once(':').ok_or(FAILED)?;
    let panel = Panel::read_sysfs_at(root).ok_or(UNAVAILABLE)?;
    if panel.token() != token {
        return Err(FAILED);
    }
    panel.set(target(panel.max, percent).ok_or(FAILED)?)
}

#[cfg(test)]
fn backlight_fixture(root: &Path, name: &str, kind: &str, max: i32, level: i32) {
    let device = root.join(name);
    fs::create_dir_all(&device).unwrap();
    fs::write(device.join("type"), format!("{kind}\n")).unwrap();
    fs::write(device.join("max_brightness"), format!("{max}\n")).unwrap();
    fs::write(device.join("brightness"), format!("{level}\n")).unwrap();
}

#[cfg(test)]
#[test]
fn limits() {
    for bad in ["0", "-1", "101", "NaN", ""] {
        assert_eq!(target(100, bad), None);
    }
    assert_eq!(target(7, "1"), Some(1));
    assert_eq!(target(255, "50"), Some(128));
    assert_eq!(target(i32::MAX, "100"), Some(i32::MAX));
}

#[cfg(test)]
#[test]
fn sysfs_backlight_prefers_native_and_verifies_readback() {
    let root = std::env::temp_dir().join(format!("mcd-panel-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    backlight_fixture(&root, "acpi_video0", "firmware", 100, 30);
    backlight_fixture(&root, "nvidia_0", "raw", 200, 100);
    let panel = Panel::read_sysfs_at(&root).unwrap();
    assert_eq!(panel.name, "nvidia_0");
    assert_eq!((panel.max, panel.level), (200, 100));
    let token = panel.token();
    assert_eq!(token, "sysfs:nvidia_0:200:100");
    apply_sysfs_at(&root, &format!("{token}:25")).unwrap();
    assert_eq!(read_number(&root.join("nvidia_0/brightness")), Some(50));
    let updated = Panel::read_sysfs_at(&root).unwrap();
    assert_eq!(updated.level, 50);
    assert_eq!(apply_sysfs_at(&root, &format!("{token}:50")), Err(FAILED));
    backlight_fixture(&root, "second_raw", "raw", 100, 50);
    assert!(Panel::read_sysfs_at(&root).is_none());
    assert_eq!(
        apply_sysfs_at(&root.join("missing"), &format!("{token}:25")),
        Err(UNAVAILABLE)
    );
    let _ = fs::remove_dir_all(&root);
}

#[cfg(test)]
#[test]
fn sysfs_service_contract() {
    let (Ok(root), Ok(addr)) = (
        std::env::var("MECHREVO_TEST_SYSFS"),
        std::env::var("MECHREVO_TEST_BUS"),
    ) else {
        return;
    };
    assert_eq!(std::env::var("DBUS_SYSTEM_BUS_ADDRESS").unwrap(), addr);
    let root = Path::new(&root);
    let panel = Panel::read_sysfs_at(root).unwrap();
    assert_eq!(panel.name, "nvidia_0");
    assert_eq!(panel.token(), "sysfs:nvidia_0:200:100");
    assert_eq!(
        apply_sysfs_at(root, &format!("{}:0", panel.token())),
        Err(FAILED)
    );
    assert_eq!(
        apply_sysfs_at(root, &format!("{}:75", panel.token())),
        Err("denied")
    );
    apply_sysfs_at(root, &format!("{}:25", panel.token())).unwrap();
    assert_eq!(Panel::read_sysfs_at(root).unwrap().level, 50);
    assert_eq!(
        apply_sysfs_at(root, &format!("{}:50", panel.token())),
        Err(FAILED)
    );
}

#[cfg(test)]
#[test]
fn service_contract() {
    let Ok(addr) = std::env::var("MECHREVO_TEST_BUS") else {
        return;
    };
    assert_eq!(std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap(), addr);
    assert_eq!(snapshot()["token"], "screen:200:100");
    assert_eq!(Panel::read().unwrap().name, "screen");
    assert_eq!(apply("screen:200:99:55"), Err(FAILED));
    assert_eq!(apply("screen:200:100:0"), Err(FAILED));
    assert_eq!(apply("screen:200:100:60"), Err("denied"));
    assert_eq!(apply("screen:200:100:70"), Err(FAILED));
}

#[cfg(test)]
#[test]
fn kde_ambiguous_contract() {
    let Ok(addr) = std::env::var("MECHREVO_TEST_BUS") else {
        return;
    };
    assert_eq!(std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap(), addr);
    assert!(Panel::read().is_none());
    assert_eq!(snapshot(), Value::Null);
    assert_eq!(apply("screen:200:100:25"), Err(UNAVAILABLE));
}

#[cfg(test)]
#[test]
fn fallback_contract() {
    let Ok(root) = std::env::var("MECHREVO_TEST_SYSFS") else {
        return;
    };
    assert_eq!(
        std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap(),
        std::env::var("MECHREVO_TEST_BUS").unwrap()
    );
    let panel = Panel::read().expect("standard Linux backlight fallback");
    assert_eq!(panel.name, "nvidia_0");
    let token = panel.token();
    assert_eq!(token, "sysfs:nvidia_0:200:100");
    assert_eq!(apply(&format!("{token}:75")), Err("denied"));
    assert_eq!(apply(&format!("{token}:25")), Ok(()));
    assert_eq!(Panel::read().unwrap().token(), "sysfs:nvidia_0:200:50");
    assert_eq!(
        read_number(&Path::new(&root).join("nvidia_0/brightness")),
        Some(50)
    );
}

#[cfg(test)]
#[test]
fn laptop_roundtrip() {
    if std::env::var("MECHREVO_VERIFY_PANEL").as_deref() != Ok("restore") {
        return;
    }
    let before = Panel::read().unwrap();
    assert!(before.level > 0);
    let percent = if before.level > before.max / 2 {
        95
    } else {
        50
    };
    let expected = target(before.max, &percent.to_string()).unwrap();
    assert_ne!(before.level, expected);
    let changed = apply(&format!("{}:{percent}", before.token()));
    std::thread::sleep(std::time::Duration::from_millis(450));
    let current = Panel::read().unwrap();
    let levels: Vec<_> = std::fs::read_dir("/sys/class/backlight")
        .unwrap()
        .flatten()
        .filter_map(|d| std::fs::read_to_string(d.path().join("actual_brightness")).ok())
        .collect();
    if current.name == before.name && current.max == before.max && current.level == expected {
        current.set(before.level).unwrap();
    }
    assert_eq!(Panel::read().unwrap().token(), before.token());
    changed.unwrap();
    assert_eq!(current.level, expected);
    println!(
        "{} → {expected} → {}, sysfs {levels:?}",
        before.level, before.level
    );
}
