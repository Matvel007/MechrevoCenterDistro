//! KDE PowerDevil owns panel selection, scaling and authorization.
use gtk::{gio, glib, prelude::*};
use serde_json::{json, Value};
use std::collections::HashMap;

const SERVICE: &str = "org.kde.ScreenBrightness";
const ROOT: &str = "/org/kde/ScreenBrightness";
const DISPLAY: &str = "org.kde.ScreenBrightness.Display";
const FAILED: &str = "brightnessFailed";
const UNAVAILABLE: &str = "noPanel";
type Props = HashMap<String, glib::Variant>;

struct Panel {
    bus: gio::DBusConnection,
    name: String,
    level: i32,
    max: i32,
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

impl Panel {
    fn read() -> Option<Self> {
        let bus = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()?;
        let names = properties(&bus, ROOT, SERVICE)?
            .get("DisplaysDBusNames")?
            .get::<Vec<String>>()?;
        let [name] = names.as_slice() else {
            return None;
        };
        if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
            return None;
        }
        let props = properties(&bus, &format!("{ROOT}/{name}"), DISPLAY)?;
        if !props.get("IsInternal")?.get::<bool>()? {
            return None;
        }
        let max = props.get("MaxBrightness")?.get::<i32>()?;
        let level = props.get("Brightness")?.get::<i32>()?;
        if max <= 0 || !(0..=max).contains(&level) {
            return None;
        }
        Some(Self {
            bus,
            name: name.clone(),
            level,
            max,
        })
    }

    fn token(&self) -> String {
        format!("{}:{}:{}", self.name, self.max, self.level)
    }

    fn set(&self, target: i32) -> Result<(), &'static str> {
        if !(1..=self.max).contains(&target) {
            return Err(FAILED);
        }
        if self.level == target {
            return Ok(());
        }
        self.bus
            .call_sync(
                Some(SERVICE),
                &format!("{ROOT}/{}", self.name),
                DISPLAY,
                "SetBrightness",
                Some(&(target, 0u32).to_variant()),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                2000,
                None::<&gio::Cancellable>,
            )
            .map_err(|e| super::control::error(e, FAILED))?;
        let after = Self::read().ok_or(FAILED)?;
        if after.name == self.name && after.max == self.max && after.level == target {
            Ok(())
        } else {
            Err(FAILED)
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
fn service_contract() {
    let Ok(addr) = std::env::var("MECHREVO_TEST_BUS") else {
        return;
    };
    assert_eq!(std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap(), addr);
    assert_eq!(apply("screen:200:99:55"), Err(FAILED));
    assert_eq!(apply("screen:200:100:0"), Err(FAILED));
    assert_eq!(apply("screen:200:100:60"), Err("denied"));
    assert_eq!(apply("screen:200:100:70"), Err(FAILED));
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
