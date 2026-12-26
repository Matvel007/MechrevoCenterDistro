use crate::{entries, name, number, text};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize)]
pub struct Fan {
    pub label: String,
    pub rpm: Option<u64>,
}

fn fan_rpm(dir: &Path, key: &str) -> Option<u64> {
    // hwmon flags are optional. An unreadable flag is not a healthy reading.
    for (flag, expected) in [("enable", "1"), ("fault", "0")] {
        match std::fs::read_to_string(dir.join(format!("{key}_{flag}"))) {
            Ok(value) if value.trim() == expected => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return None,
        }
    }
    number(dir.join(format!("{key}_input")))
}

fn channels(dir: &Path, prefix: &str) -> Vec<String> {
    entries(dir)
        .iter()
        .filter_map(|path| {
            let key = name(path).strip_suffix("_input")?;
            key.strip_prefix(prefix)?.parse::<u32>().ok()?;
            Some(key.into())
        })
        .collect()
}
pub fn temperature(path: &Path) -> Option<f64> {
    let raw = text(path)?.parse::<i64>().ok()?;
    (-40000..=150000)
        .contains(&raw)
        .then_some(raw as f64 / 1000.)
}
pub fn scan(root: &Path) -> (Option<f64>, Vec<Fan>) {
    let mut temps = vec![];
    let mut fans = vec![];
    for dir in entries(&root.join("sys/class/hwmon")) {
        let Some(chip) = text(dir.join("name")) else {
            continue;
        };
        if matches!(
            chip.as_str(),
            "coretemp" | "k10temp" | "zenpower" | "cpu_thermal"
        ) {
            for key in channels(&dir, "temp") {
                let label = text(dir.join(format!("{key}_label"))).unwrap_or_default();
                let rank = if label.starts_with("Package") || label == "Tdie" {
                    3
                } else if label == "Tctl" {
                    2
                } else {
                    1
                };
                if let Some(t) = temperature(&dir.join(format!("{key}_input"))) {
                    temps.push((rank, t))
                }
            }
        }
        if text(dir.join("device/power/runtime_status"))
            .is_some_and(|v| v != "active" && v != "unsupported")
        {
            continue;
        }
        for key in channels(&dir, "fan") {
            let label = text(dir.join(format!("{key}_label"))).unwrap_or_else(|| key.clone());
            fans.push(Fan {
                label: format!("{chip} · {label}"),
                rpm: fan_rpm(&dir, &key),
            });
        }
    }
    if temps.is_empty() {
        for dir in entries(&root.join("sys/class/thermal")) {
            if name(&dir).starts_with("thermal_zone")
                && matches!(
                    text(dir.join("type")).as_deref(),
                    Some("x86_pkg_temp" | "cpu-thermal" | "cpu_thermal")
                )
            {
                if let Some(t) = temperature(&dir.join("temp")) {
                    temps.push((1, t))
                }
            }
        }
    }
    let cpu = temps
        .into_iter()
        .max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map(|(_, t)| t);
    (cpu, fans)
}
pub fn gpu_temperature(device: &Path) -> Option<f64> {
    for dir in entries(&device.join("hwmon")) {
        for key in channels(&dir, "temp") {
            let label = text(dir.join(format!("{key}_label")));
            if label.is_none() || matches!(label.as_deref(), Some("edge" | "GPU" | "gpu")) {
                if let Some(t) = temperature(&dir.join(format!("{key}_input"))) {
                    return Some(t);
                }
            }
        }
    }
    None
}
