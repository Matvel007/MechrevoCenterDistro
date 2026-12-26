use crate::{entries, name, number, text};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Serialize)]
pub struct Fan {
    pub label: String,
    pub rpm: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inou_channel: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct FanControl {
    pub label: String,
    pub mode: &'static str,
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
pub struct Readings {
    pub cpu: Option<f64>,
    pub controller_gpu_temp: Option<f64>,
    pub fans: Vec<Fan>,
    pub fan_controls: Vec<FanControl>,
    pub pwm: Option<BTreeMap<u32, f64>>,
}

pub fn scan(root: &Path) -> Readings {
    let mut temps = vec![];
    let mut fans = vec![];
    let mut fan_controls = vec![];
    let mut pwm = None;
    let mut controller_gpu_temp = None;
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
        // uniwill-acpi exports the same channels as INOU, already scaled to 0..255.
        // Never merge channel numbers across controllers or fall back to MMIO
        // when the kernel owns the device (including while suspended).
        let native = chip == "uniwill";
        let duplicate = native && pwm.replace(BTreeMap::new()).is_some();
        if duplicate {
            controller_gpu_temp = None;
        }
        if text(dir.join("device/power/runtime_status"))
            .is_some_and(|v| v != "active" && v != "unsupported")
        {
            continue;
        }
        if native && !duplicate {
            let mut labels = channels(&dir, "temp")
                .into_iter()
                .filter(|key| text(dir.join(format!("{key}_label"))).as_deref() == Some("GPU"));
            if let Some(key) = labels.next().filter(|_| labels.next().is_none()) {
                controller_gpu_temp =
                    temperature(&dir.join(format!("{key}_input"))).filter(|v| *v > 0.);
            }
        }
        let mut values = BTreeMap::new();
        for path in entries(&dir) {
            let Some(pwm_key) = name(&path).strip_prefix("pwm") else {
                continue;
            };
            let channel = pwm_key.strip_suffix("_enable").unwrap_or(pwm_key);
            let Some(id) = channel.parse::<u32>().ok().filter(|&n| n > 0) else {
                continue;
            };
            if channel != pwm_key {
                // Linux ABI testing/sysfs-class-hwmon: pwmY_enable, not pwmY_mode.
                // A manual setting does not identify which program owns the fan.
                let mode = match number(&path).and_then(|v| u8::try_from(v).ok()) {
                    Some(0) => "fanUnregulated",
                    Some(1) => "fanManual",
                    Some(2..) => "auto",
                    None => "unknown",
                };
                fan_controls.push(FanControl {
                    label: format!("{chip} · {} · pwm{id}", name(&dir)),
                    mode,
                });
            } else if native && !duplicate {
                if let Some(raw) = number(path).filter(|&v| v <= 255) {
                    values.insert(id, raw as f64 * 100. / 255.);
                }
            }
        }
        if native && !duplicate {
            pwm = Some(values);
        }
        for key in channels(&dir, "fan") {
            let label = text(dir.join(format!("{key}_label"))).unwrap_or_else(|| key.clone());
            fans.push(Fan {
                label: format!("{chip} · {label}"),
                rpm: fan_rpm(&dir, &key),
                inou_channel: if chip == "mechrevo_inou" {
                    key.strip_prefix("fan").and_then(|id| id.parse().ok())
                } else {
                    None
                },
            });
        }
    }
    // ACPI _FST provides RPM; thermal cooling_device*/cur_state does not.
    for dir in entries(&root.join("sys/bus/acpi/devices")) {
        let path = dir.join("fan_speed_rpm");
        if path.is_file() {
            fans.push(Fan {
                label: format!("ACPI · {}", name(&dir)),
                rpm: number(path).filter(|&v| v < u32::MAX as u64),
                inou_channel: None,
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
    Readings {
        cpu,
        controller_gpu_temp,
        fans,
        pwm,
        fan_controls,
    }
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
