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
        name.strip_prefix("event")?.parse::<u32>().ok()?;
        let path = format!("{ROOT}/{name}");
        let (props,) = call(bus, &path, PROPS, "GetAll", Some(&(DEVICE,).to_variant()))
            .ok()?
            .get::<(HashMap<String, glib::Variant>,)>()?;
        if !props.get("touchpad")?.get::<bool>()? {
            continue;
        }
        if pad.is_some() || props.get("sysName")?.str()? != name {
            return None;
        }
        let vendor = props.get("vendor")?.get::<u32>()?;
        let product = props.get("product")?.get::<u32>()?;
        pad = Some(Pad {
            path,
            token: format!("{name}:{vendor}:{product}"),
            enabled: props.get("enabled")?.get()?,
            writable: props.get("supportsDisableEvents")?.get()?,
        });
    }
    pad
}

fn session() -> Option<gio::DBusConnection> {
    gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()
}

pub fn snapshot() -> Value {
    session().and_then(|bus| read(&bus)).map_or(
        Value::Null,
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
