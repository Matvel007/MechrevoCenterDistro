use crate::{attribute, entries, name, number, text, Access, Feature};
use serde::Serialize;
use std::{fs::OpenOptions, io::Write, path::Path};

const START: &str = "charge_control_start_threshold";
const END: &str = "charge_control_end_threshold";
const MODES: &str = "charge_types";
const FAILED: &str = "chargeFailed";
pub const CHARGE_HELPER: &str = "/usr/lib/mechrevo/charge";

fn charge_access(path: &Path, valid: bool) -> Access {
    use std::os::unix::fs::MetadataExt;
    let access = attribute(path);
    if !valid || access != Access::ReadOnly || !path.metadata().is_ok_and(|m| m.mode() & 0o222 != 0)
    {
        return access;
    }
    if rustix::fs::access(path, rustix::fs::Access::WRITE_OK).is_ok() {
        return Access::Writable;
    }
    // Never elevate an executable from a user installation.
    if [CHARGE_HELPER].iter().all(|p| {
        std::fs::symlink_metadata(p).is_ok_and(|m| {
            m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0 && m.mode() & 0o001 != 0
        })
    }) && crate::find_program("pkexec").is_some_and(|p| {
        std::fs::symlink_metadata(p).is_ok_and(|m| {
            m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0 && m.mode() & 0o001 != 0
        })
    }) {
        Access::Authorize
    } else {
        Access::ReadOnly
    }
}
const SELECTABLE: &[&str] = &[
    "Standard",
    "Long_Life",
    "Adaptive",
    "Custom",
    "Fast",
    "Trickle",
];

#[derive(Debug, Serialize)]
pub struct Battery {
    pub id: String,
    pub status: Option<String>,
    pub percent: Option<u64>,
    pub cycles: Option<u64>,
    pub full: Option<f64>,
    pub design: Option<f64>,
    pub unit: &'static str,
    pub wear: Option<f64>,
    pub volts: Option<f64>,
    pub watts: Option<f64>,
    pub start: Option<u64>,
    pub end: Option<u64>,
    pub charge_type: Option<String>,
    pub charge_modes: Vec<String>,
    pub charge_mode: Option<String>,
    pub behaviour: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct Power {
    pub online: Option<bool>,
    pub batteries: Vec<Battery>,
}
// Linux power_supply ABI: "Fast [Standard] Long_Life". The singular
// charge_type can be instantaneous telemetry, not a list of settable modes.
fn choices(raw: &str) -> Option<(String, Vec<String>)> {
    let mut selected = None;
    let mut modes = Vec::new();
    for token in raw.split_whitespace() {
        let value = if let Some(active) = token.strip_prefix('[').and_then(|v| v.strip_suffix(']'))
        {
            if selected.replace(active.to_owned()).is_some() {
                return None;
            }
            active
        } else {
            token
        };
        if value.is_empty() || value.contains(['[', ']']) || modes.iter().any(|m| m == value) {
            return None;
        }
        modes.push(value.to_owned());
    }
    Some((selected?, modes))
}

fn battery(dir: &Path) -> Battery {
    let read = |field: &str| number(dir.join(field));
    // Keep charge (µAh) and energy (µWh) separate, even on mixed drivers.
    let energy = read("energy_full").is_some_and(|n| n > 0);
    let (prefix, unit, scale) = if energy {
        ("energy", "Wh", 1e6)
    } else {
        ("charge", "mAh", 1e3)
    };
    let amount = |suffix: &str| read(&format!("{prefix}_{suffix}")).map(|v| v as f64 / scale);
    let full = amount("full").filter(|n| *n > 0.);
    let design = amount("full_design").filter(|n| *n > 0.);
    let wear = design.and_then(|d| Some((100. * (1. - full? / d)).max(0.)));
    let percent = read("capacity")
        .filter(|p| *p <= 100)
        .or_else(|| Some((amount("now")? / full? * 100.).round().min(100.) as u64));
    let volts = read("voltage_now").map(|v| v as f64 / 1e6);
    let watts = read("power_now")
        .map(|p| p as f64 / 1e6)
        .or_else(|| Some(volts? * read("current_now")? as f64 / 1e6));
    let modes = text(dir.join(MODES)).and_then(|v| choices(&v));
    Battery {
        id: name(dir).into(),
        status: text(dir.join("status")),
        percent,
        // As in UPower, zero may be a firmware placeholder for an unsupported counter.
        cycles: read("cycle_count").filter(|n| *n > 0),
        full,
        design,
        unit,
        wear,
        volts,
        watts,
        start: read(START).filter(|n| *n <= 100),
        end: read(END).filter(|n| *n <= 100),
        charge_type: text(dir.join("charge_type")),
        charge_mode: modes.as_ref().map(|m| m.0.clone()),
        charge_modes: modes
            .map(|m| {
                m.1.into_iter()
                    .filter(|v| SELECTABLE.contains(&v.as_str()))
                    .collect()
            })
            .unwrap_or_default(),
        behaviour: text(dir.join("charge_behaviour")).and_then(|v| choices(&v).map(|p| p.0)),
    }
}
pub fn scan(root: &Path, features: &mut Vec<Feature>) -> Power {
    let mut batteries = vec![];
    let mut online = None;
    for dir in entries(&root.join("sys/class/power_supply")) {
        if text(dir.join("scope")).as_deref() == Some("Device") {
            continue;
        }
        match text(dir.join("type")).as_deref() {
            Some("Battery") => {
                if number(dir.join("present")) == Some(0) {
                    continue;
                }
                // USB and Bluetooth peripherals may omit the optional scope field.
                if text(dir.join("scope")).as_deref() != Some("System")
                    && dir.canonicalize().is_ok_and(|p| {
                        p.components().any(|part| {
                            part.as_os_str()
                                .to_str()
                                .is_some_and(|s| s.starts_with("usb") || s == "bluetooth")
                        })
                    })
                {
                    continue;
                }
                let pack = battery(&dir);
                let valid_pair = pack.start.zip(pack.end).is_none_or(|(a, b)| a < b)
                    && (pack.start.is_some() || !dir.join(START).exists())
                    && (pack.end.is_some() || !dir.join(END).exists());
                for (file, op, valid) in [
                    (START, "start", valid_pair && pack.start.is_some()),
                    (END, "end", valid_pair && pack.end.is_some()),
                    (
                        MODES,
                        "charging",
                        pack.charge_modes.len() > 1
                            && pack
                                .charge_mode
                                .as_ref()
                                .is_some_and(|v| pack.charge_modes.contains(v)),
                    ),
                ] {
                    features.push(Feature {
                        device: name(&dir).into(),
                        operation: op,
                        access: charge_access(&dir.join(file), valid),
                        percent: None,
                    });
                }
                batteries.push(pack);
            }
            Some(kind) if matches!(kind, "Mains" | "Wireless") || kind.starts_with("USB") => {
                if let Some(value) = number(dir.join("online")) {
                    online = Some(online.unwrap_or(false) || value != 0)
                }
            }
            _ => {}
        }
    }
    Power { online, batteries }
}

impl Battery {
    fn setting(&self, op: &str) -> Option<String> {
        match op {
            "start" => Some(self.start?.to_string()),
            "end" => Some(self.end?.to_string()),
            "charging" => self.charge_mode.clone(),
            _ => None,
        }
    }

    fn field(&self, op: &str, value: &str) -> Option<&'static str> {
        if op == "charging" {
            return self
                .charge_modes
                .iter()
                .any(|v| v == value)
                .then_some(MODES);
        }
        let n = value.parse::<u64>().ok()?;
        if n > 100 || value != n.to_string() {
            return None;
        }
        match op {
            "start" if n < self.end.unwrap_or(100) => Some(START),
            "end" if n > self.start.unwrap_or(0) => Some(END),
            _ => None,
        }
    }
}

pub fn set_charging(id: &str, op: &str, before: &str, value: &str) -> Result<(), &'static str> {
    apply(Path::new("/"), id, op, before, value)
}

pub fn charging_value(id: &str, op: &str) -> Option<String> {
    scan(Path::new("/"), &mut vec![])
        .batteries
        .into_iter()
        .find(|b| b.id == id)?
        .setting(op)
}

fn apply(root: &Path, id: &str, op: &str, before: &str, value: &str) -> Result<(), &'static str> {
    let mut features = Vec::new();
    let pack = scan(root, &mut features)
        .batteries
        .into_iter()
        .find(|b| b.id == id)
        .ok_or(FAILED)?;
    if pack.setting(op).as_deref() != Some(before) {
        return Err(FAILED);
    }
    let field = pack.field(op, value).ok_or(FAILED)?;
    match features
        .iter()
        .find(|f| f.device == id && f.operation == op)
        .map(|f| &f.access)
    {
        Some(Access::Writable) => (),
        Some(Access::Authorize) => return Err("authorize"),
        _ => return Err("denied"),
    }
    let dir = root.join("sys/class/power_supply").join(pack.id);
    let mut file = OpenOptions::new()
        .write(true)
        .open(dir.join(field))
        .map_err(|_| FAILED)?;
    file.write_all(format!("{value}\n").as_bytes())
        .map_err(|_| FAILED)?;
    drop(file);
    let actual = scan(root, &mut vec![])
        .batteries
        .into_iter()
        .find(|b| b.id == id)
        .and_then(|b| b.setting(op))
        .ok_or(FAILED)?;
    if actual == value {
        Ok(())
    } else {
        Err("chargeMismatch")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn charge_modes_and_limits_are_independent() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let dir = root.join("sys/class/power_supply/pack");
        fs::create_dir_all(&dir).unwrap();
        let put = |field: &str, value: &str| fs::write(dir.join(field), value).unwrap();
        put("type", "Battery");
        put("charge_type", "Fast");
        put("charge_behaviour", "[auto] inhibit-charge force-discharge");
        let read = || scan(root, &mut vec![]).batteries.remove(0);
        assert_eq!(read().charge_type.as_deref(), Some("Fast"));
        assert_eq!(read().behaviour.as_deref(), Some("auto"));
        assert_eq!(read().charge_mode, None);
        put(MODES, "[Standard] Long_Life");
        let pack = read();
        assert_eq!(pack.charge_mode.as_deref(), Some("Standard"));
        assert_eq!(pack.field("charging", "Long_Life"), Some(MODES));
        assert_eq!(pack.field("charging", "Adaptive"), None);
        assert_eq!(pack.end, None);
        put(MODES, "Standard [Long_Life]");
        assert_eq!(read().charge_mode.as_deref(), Some("Long_Life"));
        put(MODES, "[Standard] [Long_Life]");
        assert!(read().charge_modes.is_empty());
        put(START, "40");
        put(END, "80");
        for (op, before, new) in [
            ("start", "40", "80"),
            ("end", "80", "39"),
            ("end", "80", "101"),
            ("end", "75", "90"),
            ("type", "Battery", "1"),
        ] {
            assert!(apply(root, "pack", op, before, new).is_err());
        }
        assert_eq!(read().end, Some(80));
        assert_eq!(read().start, Some(40));
        apply(root, "pack", "end", "80", "90").unwrap();
        assert_eq!(read().end, Some(90));
        apply(root, "pack", "end", "90", "80").unwrap();
        put("present", "0");
        assert!(apply(root, "pack", "end", "80", "90").is_err());
        assert_eq!(number(dir.join(END)), Some(80));
    }
}
