use crate::{entries, name, number, sensors, text};
use nvml_wrapper::{enum_wrappers::device::TemperatureSensor, Nvml};
use serde::Serialize;
use std::{collections::HashMap, fs, path::Path};

#[derive(Debug, Serialize)]
pub struct Gpu {
    pub id: String,
    pub name: String,
    pub drives_panel: bool,
    pub sleeping: bool,
    pub load: Option<u64>,
    pub temp: Option<f64>,
    pub vram: Option<u64>,
}

#[derive(Default)]
pub struct Inventory {
    names: HashMap<(String, String), String>,
}

fn pci_name(root: &Path, vendor: &str, device: &str) -> String {
    let fallback = format!("{vendor}:{device}");
    let Some(db) = [
        "usr/share/hwdata/pci.ids",
        "usr/share/misc/pci.ids",
        "usr/share/pci.ids",
    ]
    .iter()
    .find_map(|path| fs::read_to_string(root.join(path)).ok()) else {
        return fallback;
    };
    let mut maker = None;
    for line in db.lines().filter(|s| !s.starts_with('#') && !s.is_empty()) {
        if !line.starts_with('\t') {
            if maker.is_some() {
                break;
            }
            maker = line
                .strip_prefix(vendor)
                .and_then(|v| v.strip_prefix(' '))
                .map(str::trim);
        } else if let Some(company) = maker {
            if let Some(model) = line.strip_prefix('\t').and_then(|v| v.strip_prefix(device)) {
                return format!("{} {}", company, model.trim());
            }
        }
    }
    maker.map_or(fallback, |m| format!("{m} [{device}]"))
}

// Read the DRM encoder state, not connector status (which can wake a GPU).
pub(crate) fn drives_panel(device: &Path) -> bool {
    entries(&device.join("drm")).iter().any(|card| {
        let Some(index) = name(card).strip_prefix("card") else {
            return false;
        };
        index.parse::<u32>().is_ok()
            && entries(card).iter().any(|connector| {
                name(connector)
                    .strip_prefix(name(card))
                    .is_some_and(|s| s.starts_with("-eDP-") || s.starts_with("-LVDS-"))
                    && text(connector.join("enabled")).as_deref() == Some("enabled")
            })
    })
}

impl Inventory {
    pub fn scan(&mut self, root: &Path) -> Vec<Gpu> {
        let mut cards = vec![];
        // PCI identity is cached by Linux. Never probe a suspended adapter with
        // a driver call, enumerate it via NVML or keep a handle between polls.
        for dir in entries(&root.join("sys/bus/pci/devices")) {
            if !text(dir.join("class")).is_some_and(|s| s.starts_with("0x03")) {
                continue;
            }
            let id = name(&dir).to_string();
            let hex =
                |field: &str| text(dir.join(field)).map(|v| v.trim_start_matches("0x").to_string());
            let (Some(vendor), Some(device)) = (hex("vendor"), hex("device")) else {
                continue;
            };
            let model = self
                .names
                .entry((vendor.clone(), device.clone()))
                .or_insert_with(|| pci_name(root, &vendor, &device));
            let status = text(dir.join("power/runtime_status"));
            let mut gpu = Gpu {
                id,
                name: model.clone(),
                drives_panel: drives_panel(&dir),
                sleeping: matches!(status.as_deref(), Some("suspended" | "suspending")),
                load: None,
                temp: None,
                vram: None,
            };
            if matches!(status.as_deref(), Some("active" | "unsupported"))
                && !text(dir.join("power_state")).is_some_and(|s| s.starts_with("D3"))
            {
                gpu.load = number(dir.join("gpu_busy_percent")).filter(|v| *v <= 100);
                gpu.temp = sensors::gpu_temperature(&dir);
                gpu.vram = number(dir.join("mem_info_vram_total")).filter(|v| *v > 0);
                if root == Path::new("/")
                    && fs::read_link(dir.join("driver")).is_ok_and(|p| name(&p) == "nvidia")
                    && status.as_deref() == Some("active")
                {
                    read_nvml(&mut gpu);
                    *model = gpu.name.clone();
                }
            }
            cards.push(gpu);
        }
        cards
    }
}

fn read_nvml(gpu: &mut Gpu) {
    // nvmlInit may attach ALL adapters, even when requesting one PCI address.
    // NO_ATTACH cannot resolve PCI handles on some drivers. Fail closed if
    // any NVIDIA adapter is asleep or its power state is unavailable.
    let devices = entries(Path::new("/sys/bus/pci/drivers/nvidia"));
    let adapters: Vec<_> = devices.iter().filter(|p| name(p).contains(':')).collect();
    if !adapters.iter().any(|p| name(p) == gpu.id)
        || !adapters.iter().all(|p| {
            text(p.join("power/runtime_status")).as_deref() == Some("active")
                && text(p.join("power_state")).as_deref() == Some("D0")
        })
    {
        return;
    }
    let Ok(api) = Nvml::init() else { return };
    let Ok(card) = api.device_by_pci_bus_id(gpu.id.as_str()) else {
        return;
    };
    if let Ok(model) = card.name() {
        gpu.name = model
    }
    if let Ok(t) = card.temperature(TemperatureSensor::Gpu) {
        gpu.temp = Some(t.into())
    }
    if let Ok(load) = card.utilization_rates() {
        gpu.load = Some(load.gpu.into())
    }
    if let Ok(mem) = card.memory_info() {
        gpu.vram = Some(mem.total)
    }
}
