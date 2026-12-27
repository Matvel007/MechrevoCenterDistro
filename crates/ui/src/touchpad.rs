//! KWin's software event switch, independent of any firmware lock.
use gtk::{gio, glib, prelude::*};
use serde_json::{json, Value};
use std::collections::HashMap;

const ROOT: &str = "/org/kde/KWin/InputDevice";
const DEVICE: &str = "org.kde.KWin.InputDevice";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const FAILED: &str = "padFailed";

fn call(
    bus: &gio::DBusConnection,
    path: &str,
    interface: &str,
    method: &str,
    args: Option<&glib::Variant>,
) -> Result<glib::Variant, &'static str> {
    bus.call_sync(
        Some("org.kde.KWin"),
        path,
        interface,
        method,
        args,
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        500,
        None::<&gio::Cancellable>,
    )
    .map_err(|e| super::control::error(e, FAILED))
}

struct Pad {
    path: String,
    token: String,
    enabled: bool,
    writable: bool,
}

fn has_owner(bus: &gio::DBusConnection, name: &str) -> bool {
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
    .ok()
    .and_then(|reply| reply.get::<(bool,)>())
    .is_some_and(|(owner,)| owner)
}

fn read(bus: &gio::DBusConnection) -> Option<Pad> {
    let (names,) = call(
        bus,
        ROOT,
        "org.kde.KWin.InputDeviceManager",
        "ListPointers",
        None,
    )
    .ok()?
    .get::<(Vec<String>,)>()?;
    let mut pad = None;
    for name in names {
        let Some(number) = name.strip_prefix("event") else {
            continue;
        };
        if number.parse::<u32>().is_err() {
            continue;
        }
        let path = format!("{ROOT}/{name}");
        let Ok(reply) = call(bus, &path, PROPS, "GetAll", Some(&(DEVICE,).to_variant())) else {
            continue;
        };
        let Some((props,)) = reply.get::<(HashMap<String, glib::Variant>,)>() else {
            continue;
        };
        if !props
            .get("touchpad")
            .and_then(|value| value.get::<bool>())
            .unwrap_or(false)
        {
            continue;
        }
        if pad.is_some()
            || props.get("sysName").and_then(|value| value.str()) != Some(name.as_str())
        {
            return None;
        }
        let vendor = props.get("vendor").and_then(|value| value.get::<u32>())?;
        let product = props.get("product").and_then(|value| value.get::<u32>())?;
        let enabled = props.get("enabled").and_then(|value| value.get::<bool>())?;
        let writable = props
            .get("supportsDisableEvents")
            .and_then(|value| value.get::<bool>())?;
        pad = Some(Pad {
            path,
            token: format!("{name}:{vendor}:{product}"),
            enabled,
            writable,
        });
    }
    pad
}

fn session() -> Option<gio::DBusConnection> {
    gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()
}

pub fn snapshot() -> Value {
    let Some(bus) = session() else {
        return json!({"reason": "padKdeOnly"});
    };
    if !has_owner(&bus, "org.kde.KWin") {
        return json!({"reason": "padKdeOnly"});
    }
    read(&bus).map_or(
        json!({"reason": "padUnavailable"}),
        |p| json!({"token":p.token,"enabled":p.enabled,"writable":p.writable}),
    )
}

pub fn apply(request: &str) -> Result<(), &'static str> {
    let (token, before): (&str, bool) = serde_json::from_str(request).map_err(|_| FAILED)?;
    let bus = session().ok_or(FAILED)?;
    let pad = read(&bus).ok_or(FAILED)?;
    if !pad.writable || pad.token != token || pad.enabled != before {
        return Err(FAILED);
    }
    call(
        &bus,
        &pad.path,
        PROPS,
        "Set",
        Some(&(DEVICE, "enabled", (!before).to_variant()).to_variant()),
    )?;
    let after = read(&bus).ok_or(FAILED)?;
    if after.token == token && after.enabled != before {
        Ok(())
    } else {
        Err(FAILED)
    }
}

#[cfg(test)]
#[test]
fn service_contract() {
    let Ok(addr) = std::env::var("MECHREVO_TEST_BUS") else {
        return;
    };
    assert_eq!(std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap(), addr);
    assert_eq!(snapshot(), json!({"reason": "padKdeOnly"}));
}

#[cfg(test)]
#[test]
fn laptop_roundtrip() {
    if std::env::var("MECHREVO_VERIFY_PAD").as_deref() != Ok("restore") {
        return;
    }
    let initial = snapshot();
    assert_eq!(initial["enabled"], true);
    let request = |enabled: bool| json!([initial["token"], enabled]).to_string();
    assert_eq!(apply(&request(false)), Err(FAILED));
    let result = apply(&request(true));
    let restored = apply(&request(false));
    assert_eq!(restored, Ok(()));
    assert_eq!(snapshot(), initial);
    assert_eq!(result, Ok(()));
}
