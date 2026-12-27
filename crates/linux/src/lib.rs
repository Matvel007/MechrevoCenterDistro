//! Linux inventory, measurements and narrowly scoped power-supply controls.
pub mod camera;
mod graphics;
mod lighting;
pub mod mux;
mod power;
mod sensors;
pub mod serial;
pub mod turbo;

use serde::Serialize;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub fn find_program(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') {
        return None;
    }
    std::env::var_os("PATH")?
        .to_string_lossy()
        .split(':')
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|path| {
            fs::metadata(path).is_ok_and(|meta| {
                meta.is_file() && {
                    use std::os::unix::fs::PermissionsExt;
                    meta.permissions().mode() & 0o111 != 0
                }
            })
        })
}

pub use graphics::Gpu;
pub use lighting::Zone;
pub use power::{charging_value, set_charging, Battery, Power, CHARGE_HELPER};
pub use sensors::{Fan, FanControl};

// Access belongs to one operation. Only a verified writer may report Writable.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Access {
    ReadOnly,
    Writable,
    Authorize,
    Denied,
    Unknown,
}

#[derive(Debug, Serialize)]
pub struct Feature {
    pub device: String,
    pub operation: &'static str,
    pub access: Access,
    pub percent: Option<f64>,
}

fn attribute(path: &Path) -> Access {
    match fs::read_to_string(path) {
        Ok(v) if !v.trim().is_empty() => Access::ReadOnly,
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Access::Denied,
        _ => Access::Unknown,
    }
}

#[derive(Debug, Serialize)]
pub struct Snapshot {
    pub vendor: Option<String>,
    pub model: Option<String>,
    pub bios: Option<String>,
    pub os: Option<String>,
    pub kernel: Option<String>,
    pub cpu: Option<String>,
    pub cores: Option<usize>,
    pub threads: Option<usize>,
    pub cpu_load: Option<f64>,
    pub cpu_temp: Option<f64>,
    pub controller_gpu_temp: Option<f64>,
    pub total_bytes: Option<u64>,
    pub used_bytes: Option<u64>,
    pub disks: Vec<Disk>,
    pub gpus: Vec<Gpu>,
    pub fans: Vec<Fan>,
    pub fan_controls: Vec<FanControl>,
    pub pwm: Option<std::collections::BTreeMap<u32, f64>>,
    pub power: Power,
    pub features: Vec<Feature>,
    pub turbo: Option<turbo::Turbo>,
    pub lighting: Vec<Zone>,
}

#[derive(Debug, Serialize)]
pub struct Disk {
    pub name: String,
    pub model: Option<String>,
    pub bytes: Option<u64>,
}

fn disks(root: &Path) -> Vec<Disk> {
    entries(&root.join("sys/block"))
        .into_iter()
        .filter_map(|dir| {
            let name = name(&dir).to_owned();
            if ["loop", "ram", "zram", "fd", "sr"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
                || dir.join("partition").exists()
            {
                return None;
            }
            let sectors = text(dir.join("size"))?.trim().parse::<u64>().ok()?;
            Some(Disk {
                name,
                model: text(dir.join("device/model"))
                    .map(|v| v.trim().to_owned())
                    .filter(|v| !v.is_empty()),
                bytes: sectors.checked_mul(512),
            })
        })
        .collect()
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut list: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    list.sort();
    list
}

fn name(path: &Path) -> &str {
    path.file_name()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
}

fn text(path: impl AsRef<Path>) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let s = raw.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

fn number(path: impl AsRef<Path>) -> Option<u64> {
    text(path)?.parse().ok()
}

fn dmi(root: &Path, field: &str) -> Option<String> {
    text(root.join("sys/class/dmi/id").join(field)).filter(|s| {
        !matches!(
            s.to_ascii_lowercase().as_str(),
            "default string"
                | "system product name"
                | "to be filled by o.e.m."
                | "none"
                | "unknown"
                | "not specified"
        )
    })
}

fn field<'a>(input: &'a str, key: &str) -> Option<&'a str> {
    input
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find_map(|(k, v)| (k.trim() == key && !v.trim().is_empty()).then(|| v.trim()))
}

fn memory_kib(input: &str, key: &str) -> Option<u64> {
    field(input, key)?
        .strip_suffix(" kB")?
        .trim()
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}

#[derive(Clone, Copy)]
struct Ticks {
    total: u64,
    idle: u64,
}
impl Ticks {
    fn parse(stat: &str) -> Option<Self> {
        // guest and guest_nice are already included in user and nice.
        let fields = stat
            .lines()
            .next()?
            .strip_prefix("cpu ")?
            .split_whitespace()
            .take(8)
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        Some(Self {
            total: fields.iter().sum(),
            idle: fields.get(3)? + fields.get(4).copied().unwrap_or_default(),
        })
    }
    fn load(self, previous: Self) -> Option<f64> {
        let elapsed = self.total.checked_sub(previous.total)?;
        let idle = self.idle.checked_sub(previous.idle)?;
        let busy = elapsed.checked_sub(idle)?;
        (elapsed > 0).then(|| 100.0 * busy as f64 / elapsed as f64)
    }
}

pub struct Monitor {
    root: PathBuf,
    previous: Option<(SystemTime, Ticks)>,
    graphics: graphics::Inventory,
}
impl Default for Monitor {
    fn default() -> Self {
        Self::new(Path::new("/"))
    }
}
impl Monitor {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            previous: None,
            graphics: Default::default(),
        }
    }
    pub fn snapshot(&mut self) -> Snapshot {
        let root = &self.root;
        // Wall-clock time includes suspend on Linux. Discard the first delta
        // after a long gap or a clock adjustment.
        let now = SystemTime::now();
        let ticks = text(root.join("proc/stat")).and_then(|s| Ticks::parse(&s));
        let cpu_load = self
            .previous
            .filter(|(time, _)| {
                now.duration_since(*time)
                    .is_ok_and(|d| d < Duration::from_secs(12))
            })
            .and_then(|(_, prior)| ticks?.load(prior));
        self.previous = ticks.map(|v| (now, v));
        let info = text(root.join("proc/cpuinfo")).unwrap_or_default();
        let cpu = field(&info, "model name")
            .or_else(|| field(&info, "Hardware"))
            .map(str::to_owned);
        let threads = info
            .split("\n\n")
            .filter(|s| field(s, "processor").is_some())
            .count();
        let cores = info
            .split("\n\n")
            .filter_map(|s| Some((field(s, "physical id")?, field(s, "core id")?)))
            .collect::<HashSet<_>>()
            .len();
        let memory = text(root.join("proc/meminfo")).unwrap_or_default();
        let total_bytes = memory_kib(&memory, "MemTotal").filter(|n| *n > 0);
        let used_bytes =
            total_bytes.and_then(|total| total.checked_sub(memory_kib(&memory, "MemAvailable")?));
        let os = text(root.join("etc/os-release"))
            .or_else(|| text(root.join("usr/lib/os-release")))
            .and_then(|s| {
                s.lines().find_map(|line| {
                    line.strip_prefix("PRETTY_NAME=")
                        .map(|v| v.trim_matches(['"', '\'']).to_string())
                })
            });
        let mut features = vec![];
        let lighting = lighting::scan(root, &mut features);
        for (dir, key, op) in [
            ("backlight", "brightness", "brightness"),
            ("platform-profile", "profile", "platform"),
        ] {
            for entry in entries(&root.join("sys/class").join(dir)) {
                features.push(Feature {
                    device: name(&entry).into(),
                    operation: op,
                    access: attribute(&entry.join(key)),
                    percent: if key == "brightness" {
                        number(entry.join("max_brightness"))
                            .filter(|max| *max > 0)
                            .and_then(|max| {
                                let value = number(entry.join(key))?;
                                (value <= max).then(|| 100.0 * value as f64 / max as f64)
                            })
                    } else {
                        None
                    },
                });
            }
        }
        let sensors::Readings {
            cpu: cpu_temp,
            controller_gpu_temp,
            fans,
            fan_controls,
            pwm,
        } = sensors::scan(root);
        Snapshot {
            lighting,
            vendor: dmi(root, "sys_vendor"),
            model: dmi(root, "product_name").or_else(|| dmi(root, "board_name")),
            bios: dmi(root, "bios_version"),
            os,
            kernel: text(root.join("proc/sys/kernel/osrelease")),
            cpu,
            cores: (cores > 0).then_some(cores),
            threads: (threads > 0).then_some(threads),
            cpu_load,
            cpu_temp,
            controller_gpu_temp,
            total_bytes,
            used_bytes,
            disks: disks(root),
            fans,
            fan_controls,
            pwm,
            gpus: self.graphics.scan(root),
            power: power::scan(root, &mut features),
            features,
            turbo: turbo::scan(root),
        }
    }
}
