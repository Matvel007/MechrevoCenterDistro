use mechrevo_linux::{Access, Monitor};
use std::{fs, path::Path};

fn files(root: &Path, dir: &str, values: &[(&str, &str)]) {
    let path = root.join(dir);
    fs::create_dir_all(&path).unwrap();
    for (field, value) in values {
        fs::write(path.join(field), value).unwrap()
    }
}

#[test]
fn unknown_device_and_hotplug() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut monitor = Monitor::new(root);
    let empty = monitor.snapshot();
    assert!(empty.model.is_none() && empty.cpu_load.is_none() && empty.power.online.is_none());
    assert!(empty.features.is_empty() && empty.gpus.is_empty());
    files(root, "sys/class/dmi/id", &[("product_name", "Unlisted")]);
    files(
        root,
        "sys/class/leds/vendor::kbd_backlight",
        &[("brightness", "0")],
    );
    files(
        root,
        "sys/class/hwmon/hwmon39",
        &[
            ("name", "k10temp"),
            ("temp6_label", "Tdie"),
            ("temp6_input", "53250"),
            ("fan5_input", "0"),
        ],
    );
    files(
        root,
        "sys/bus/pci/devices/0000:34:11.0",
        &[
            ("class", "0x030200"),
            ("vendor", "0x1234"),
            ("device", "0x4567"),
            ("power_state", "D3cold"),
            ("gpu_busy_percent", "42"),
        ],
    );
    files(
        root,
        "sys/bus/pci/devices/0000:34:11.0/power",
        &[("runtime_status", "suspended")],
    );
    files(
        root,
        "proc",
        &[
            ("stat", "cpu  10 0 20 70 0 0 0 0 5 0"),
            ("meminfo", "MemTotal:  16384 kB\nMemAvailable:  4096 kB"),
        ],
    );
    let first = monitor.snapshot();
    assert_eq!(first.model.as_deref(), Some("Unlisted"));
    assert_eq!(first.features[0].access, Access::ReadOnly);
    assert_eq!(first.cpu_temp, Some(53.25));
    assert_eq!(first.fans[0].rpm, Some(0));
    assert_eq!(first.used_bytes, Some(12288 * 1024));
    assert!(first.gpus[0].sleeping && first.gpus[0].load.is_none());
    files(root, "proc", &[("stat", "cpu  20 0 30 140 10 0 0 0 11 0")]);
    fs::remove_dir_all(root.join("sys/class/hwmon/hwmon39")).unwrap();
    let next = monitor.snapshot();
    assert_eq!(next.cpu_load, Some(20.));
    assert!(next.cpu_temp.is_none() && next.fans.is_empty());
    files(
        root,
        "sys/class/hwmon/hwmon52",
        &[
            ("name", "coretemp"),
            ("temp7_input", "70000"),
            ("temp8_label", "Package id 1"),
            ("temp8_input", "64000"),
        ],
    );
    assert_eq!(monitor.snapshot().cpu_temp, Some(64.));
}

#[test]
fn fan_fault_suspend_and_recovery() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let dir = "sys/class/hwmon/hwmon7";
    let mut monitor = Monitor::new(root);
    files(
        root,
        dir,
        &[
            ("name", "controller"),
            ("fan2_input", "0"),
            ("fan9_input", "2410"),
            ("fan9_fault", "1"),
        ],
    );
    let first = monitor.snapshot();
    assert_eq!(first.fans.len(), 2);
    assert!(first
        .fans
        .iter()
        .any(|f| f.label.ends_with("fan9") && f.rpm.is_none()));
    fs::remove_file(root.join(dir).join("fan2_input")).unwrap();
    files(root, dir, &[("fan9_fault", "0"), ("fan9_enable", "0")]);
    assert!(monitor.snapshot().fans[0].rpm.is_none());
    files(
        root,
        dir,
        &[("fan9_enable", "1"), ("fan9_input", "invalid")],
    );
    assert!(monitor.snapshot().fans[0].rpm.is_none());
    let power = format!("{dir}/device/power");
    files(root, &power, &[("runtime_status", "suspended")]);
    assert!(monitor.snapshot().fans.is_empty());
    files(root, dir, &[("fan9_input", "1930")]);
    files(root, &power, &[("runtime_status", "active")]);
    let recovered = monitor.snapshot();
    assert_eq!(recovered.fans.len(), 1);
    assert_eq!(recovered.fans[0].rpm, Some(1930));
}

#[test]
fn separate_system_batteries_and_units() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut monitor = Monitor::new(root);
    files(
        root,
        "sys/class/power_supply/mouse",
        &[
            ("scope", "Device"),
            ("type", "Battery"),
            ("capacity", "100"),
        ],
    );
    files(
        root,
        "sys/class/power_supply/packA",
        &[
            ("type", "Battery"),
            ("charge_now", "900000"),
            ("cycle_count", "0"),
            ("charge_full", "3600000"),
            ("charge_full_design", "4500000"),
            ("voltage_now", "14000000"),
            ("current_now", "1200000"),
        ],
    );
    files(
        root,
        "sys/class/power_supply/packB",
        &[
            ("type", "Battery"),
            ("capacity", "0"),
            ("energy_full", "54000000"),
            ("cycle_count", "123"),
            ("charge_full_design", "5000000"),
            ("charge_control_end_threshold", "80"),
        ],
    );
    files(
        root,
        "sys/class/power_supply/adapter",
        &[("type", "USB_PD"), ("online", "1")],
    );
    let s = monitor.snapshot();
    assert_eq!(s.power.online, Some(true));
    assert_eq!(s.power.batteries.len(), 2);
    let a = &s.power.batteries[0];
    assert_eq!(a.percent, Some(25));
    assert_eq!(a.cycles, None);
    assert_eq!(a.full, Some(3600.));
    assert!((a.wear.unwrap() - 20.).abs() < 1e-6);
    assert_eq!(a.watts, Some(16.8));
    let b = &s.power.batteries[1];
    assert_eq!(b.percent, Some(0));
    assert_eq!(b.cycles, Some(123));
    assert_eq!(b.full, Some(54.));
    assert_eq!(b.wear, None);
    assert_eq!(b.end, Some(80));
    let writable: Vec<_> = s
        .features
        .iter()
        .filter(|f| f.access == Access::Writable)
        .map(|f| (f.device.as_str(), f.operation))
        .collect();
    assert_eq!(writable, [("packB", "end")]);
    files(root, "sys/class/power_supply/adapter", &[("online", "0")]);
    files(root, "sys/class/power_supply/packB", &[("present", "0")]);
    let next = monitor.snapshot();
    assert_eq!(next.power.batteries.len(), 1);
    assert_eq!(next.power.online, Some(false));
}
