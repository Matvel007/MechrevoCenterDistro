use gtk::{gio, glib, prelude::*};
use serde_json::{json, Value};
use std::process::Command;

pub fn change_camera(request: &str) -> Result<(), &'static str> {
    use mechrevo_linux::camera::{probe, HELPER};
    let failed = "cameraFailed";
    let (token, before): (&str, bool) = serde_json::from_str(request).map_err(|_| failed)?;
    if cfg!(test) || !probe().is_some_and(|c| c.writable && c.token == token && c.enabled == before)
    {
        return Err(failed);
    }
    let status = Command::new(super::control::find_program("pkexec").ok_or("denied")?)
        .args([
            "--disable-internal-agent",
            HELPER,
            token,
            &before.to_string(),
        ])
        .status()
        .map_err(|_| "denied")?;
    match status.code() {
        Some(0) if probe().is_some_and(|c| c.token == token && c.enabled != before) => Ok(()),
        Some(126 | 127) => Err("denied"),
        _ => Err(failed),
    }
}

fn pactl(args: &[&str]) -> Option<Vec<u8>> {
    let timeout = super::control::find_program("timeout")?;
    let pactl = super::control::find_program("pactl")?;
    let output = Command::new(timeout)
        .args(["-k", "1", "2"])
        .arg(pactl)
        .args(args)
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}

fn source(name: &str, list: &Value) -> Option<Value> {
    let mut matching = list.as_array()?.iter().filter(|s| s["name"] == name);
    let s = matching.next()?;
    let props = &s["properties"];
    if matching.next().is_some()
        || name.is_empty()
        || name.ends_with(".monitor")
        || props["device.class"] == "monitor"
        || !(props["media.class"] == "Audio/Source" || props["device.class"] == "sound")
    {
        return None;
    }
    Some(json!({
        "index":u32::try_from(s["index"].as_u64()?).ok()?,
        "name":name, "label":s["description"].as_str()?, "muted":s["mute"].as_bool()?,
        "serial":props["object.serial"]
    }))
}

pub fn microphone() -> Option<Value> {
    let name = String::from_utf8(pactl(&["get-default-source"])?).ok()?;
    let list = serde_json::from_slice(&pactl(&["-f", "json", "list", "sources"])?).ok()?;
    source(name.trim(), &list)
}

pub fn change_mic(request: &str) -> Result<(), &'static str> {
    let failed = "micFailed";
    let mut expected = microphone().ok_or(failed)?;
    if serde_json::from_str::<Value>(request).ok().as_ref() != Some(&expected) {
        return Err(failed);
    }
    let mute = !expected["muted"].as_bool().ok_or(failed)?;
    // Address the inspected input, never a potentially changed default.
    pactl(&[
        "set-source-mute",
        &expected["index"].to_string(),
        if mute { "1" } else { "0" },
    ])
    .ok_or(failed)?;
    expected["muted"] = json!(mute);
    (microphone() == Some(expected)).then_some(()).ok_or(failed)
}

const LOGIN: &str = "org.freedesktop.login1.Manager";
const FAILED: &str = "setupFailed";

fn login(method: &str, args: Option<glib::Variant>) -> Result<glib::Variant, &'static str> {
    let bus =
        gio::bus_get_sync(gio::BusType::System, None::<&gio::Cancellable>).map_err(|_| FAILED)?;
    let write = method == "SetRebootToFirmwareSetup";
    bus.call_sync(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1",
        if method == "Get" {
            "org.freedesktop.DBus.Properties"
        } else {
            LOGIN
        },
        method,
        args.as_ref(),
        None,
        if write {
            gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION
        } else {
            gio::DBusCallFlags::NO_AUTO_START
        },
        if write { 90000 } else { 800 },
        None::<&gio::Cancellable>,
    )
    .map_err(|e| super::control::error(e, FAILED))
}

pub fn setup() -> Option<bool> {
    let (cap,) = login("CanRebootToFirmwareSetup", None)
        .ok()?
        .get::<(String,)>()?;
    if !matches!(cap.as_str(), "yes" | "challenge") {
        return None;
    }
    let (flag,) = login("Get", Some((LOGIN, "RebootToFirmwareSetup").to_variant()))
        .ok()?
        .get::<(glib::Variant,)>()?;
    flag.get()
}

pub fn change_setup(request: &str) -> Result<(), &'static str> {
    let before = request.parse::<bool>().map_err(|_| FAILED)?;
    if setup() != Some(before)
        || (cfg!(test) && std::env::var("MECHREVO_VERIFY_SETUP").as_deref() != Ok("restore"))
    {
        return Err(FAILED);
    }
    login("SetRebootToFirmwareSetup", Some((!before,).to_variant()))?;
    (setup() == Some(!before)).then_some(()).ok_or(FAILED)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn setup_roundtrip() {
        if std::env::var("MECHREVO_VERIFY_SETUP").as_deref() != Ok("restore") {
            return;
        }
        assert_eq!(setup(), Some(false));
        assert!(change_setup("true").is_err());
        let changed = change_setup("false");
        let restored = change_setup("true");
        if setup() != Some(false) {
            login("SetRebootToFirmwareSetup", Some((false,).to_variant())).unwrap();
        }
        assert_eq!(setup(), Some(false));
        assert_eq!((changed, restored), (Ok(()), Ok(())));
    }
    #[test]
    fn reject_monitors_and_ambiguous_defaults() {
        let input = json!({"name":"usb","index":12,"description":"USB","mute":false,
            "properties":{"media.class":"Audio/Source"}});
        let mut monitor = input.clone();
        monitor["properties"]["device.class"] = json!("monitor");
        assert!(source("usb", &json!([monitor])).is_none());
        assert!(source("usb", &json!([input, input])).is_none());
        assert_eq!(source("usb", &json!([input])).unwrap()["muted"], false);
    }
    #[test]
    fn mic_roundtrip() {
        if std::env::var("MECHREVO_VERIFY_MIC").as_deref() != Ok("restore") {
            return;
        }
        let mut initial = microphone().unwrap();
        assert_eq!(initial["muted"], false);
        assert!(change_mic("{}").is_err());
        let changed = change_mic(&initial.to_string());
        initial["muted"] = json!(true);
        let restored = change_mic(&initial.to_string());
        assert_eq!((changed, restored), (Ok(()), Ok(())));
    }
}
