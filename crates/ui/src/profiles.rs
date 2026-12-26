use gtk::{gio, glib, prelude::*};
use std::collections::HashMap;

const STANDARD: [&str; 3] = ["power-saver", "balanced", "performance"];
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
struct Endpoint(&'static str, &'static str);
const SERVICES: [Endpoint; 2] = [
    Endpoint(
        "org.freedesktop.UPower.PowerProfiles",
        "/org/freedesktop/UPower/PowerProfiles",
    ),
    Endpoint("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"),
];
type Properties = HashMap<String, glib::Variant>;

pub struct Profiles {
    bus: gio::DBusConnection,
    endpoint: &'static Endpoint,
    pub active: String,
    pub choices: Vec<&'static str>,
}

impl Profiles {
    pub fn read() -> Option<Self> {
        let bus = gio::bus_get_sync(gio::BusType::System, None::<&gio::Cancellable>).ok()?;
        SERVICES
            .iter()
            .find_map(|service| Self::query(&bus, service))
    }

    fn query(bus: &gio::DBusConnection, endpoint: &'static Endpoint) -> Option<Self> {
        let reply = bus
            .call_sync(
                Some(endpoint.0),
                endpoint.1,
                PROPERTIES,
                "GetAll",
                Some(&(endpoint.0,).to_variant()),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                600,
                None::<&gio::Cancellable>,
            )
            .ok()?;
        let (values,) = reply.get::<(Properties,)>()?;
        let active = values.get("ActiveProfile")?.get::<String>()?;
        let profiles = values
            .get("Profiles")
            .and_then(|v| v.get::<Vec<Properties>>())
            .unwrap_or_default();
        let choices = STANDARD
            .into_iter()
            .filter(|name| {
                profiles
                    .iter()
                    .any(|p| p.get("Profile").and_then(|v| v.str()) == Some(*name))
            })
            .collect();
        Some(Self {
            bus: bus.clone(),
            endpoint,
            active,
            choices,
        })
    }

    pub fn apply(target: &str) -> Result<(), &'static str> {
        let request_id = super::logging::request_id();
        let state = match Self::read() {
            Some(state) => state,
            None => {
                super::logging::event(
                    "profile_finished",
                    serde_json::json!({
                        "request_id": request_id, "requested": target,
                        "outcome": "failed", "reason": "profiles_unavailable"
                    }),
                );
                return Err("noProfiles");
            }
        };
        let before = state.active.clone();
        super::logging::event(
            "profile_started",
            serde_json::json!({
                "request_id": request_id, "before": before, "requested": target,
                "available": state.choices
            }),
        );
        if !state.choices.contains(&target) {
            super::logging::event(
                "profile_finished",
                serde_json::json!({
                    "request_id": request_id, "before": before, "requested": target,
                    "outcome": "failed", "reason": "unsupported_profile"
                }),
            );
            return Err("noProfiles");
        }
        if before == target {
            super::logging::event(
                "profile_finished",
                serde_json::json!({
                    "request_id": request_id, "before": before, "after": before,
                    "outcome": "unchanged"
                }),
            );
            return Ok(());
        }
        let Endpoint(service, path) = *state.endpoint;
        // The system service authorizes this single operation. Never elevate the GUI.
        let result = state
            .bus
            .call_sync(
                Some(service),
                path,
                PROPERTIES,
                "Set",
                Some(&(service, "ActiveProfile", target.to_variant()).to_variant()),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                5000,
                None::<&gio::Cancellable>,
            )
            .map_err(|e| super::control::error(e, "profileFailed"))
            .and_then(|_| {
                Self::query(&state.bus, state.endpoint)
                    .filter(|s| s.active == target)
                    .map(|_| ())
                    .ok_or("profileFailed")
            });
        super::logging::event(
            "profile_finished",
            serde_json::json!({
                "request_id": request_id, "before": before, "requested": target,
                "after": Self::read().map(|s| s.active),
                "outcome": if result.is_ok() { "success" } else { "failed" }
            }),
        );
        result
    }
}

#[cfg(test)]
#[test]
fn service_contract() {
    // Only the isolated fixture can enable writes. Never use the host system bus.
    let Ok(addr) = std::env::var("MECHREVO_TEST_BUS") else {
        return;
    };
    assert_eq!(std::env::var("DBUS_SYSTEM_BUS_ADDRESS").unwrap(), addr);
    assert_eq!(Profiles::read().unwrap().active, "balanced");
    assert_eq!(Profiles::apply("invalid"), Err("noProfiles"));
    assert_eq!(Profiles::apply("power-saver"), Ok(()));
    assert_eq!(Profiles::read().unwrap().active, "power-saver");
    assert_eq!(Profiles::apply("performance"), Err("profileFailed"));
}

#[cfg(test)]
#[test]
fn laptop_roundtrip() {
    if std::env::var("MECHREVO_VERIFY_PROFILE").as_deref() != Ok("restore") {
        return;
    }
    let original = Profiles::read().unwrap();
    assert!(original.choices.contains(&original.active.as_str()));
    let target = if original.active == "balanced" {
        "power-saver"
    } else {
        "balanced"
    };
    let changed = Profiles::apply(target);
    let external = std::process::Command::new("powerprofilesctl")
        .arg("get")
        .output();
    let current = Profiles::read().unwrap().active;
    if current == target {
        Profiles::apply(&original.active).unwrap();
    }
    assert_eq!(Profiles::read().unwrap().active, original.active);
    changed.unwrap();
    assert_eq!(
        String::from_utf8(external.unwrap().stdout).unwrap().trim(),
        target
    );
    assert_eq!(current, target);
    println!("{} → {target} → {}", original.active, original.active);
}
