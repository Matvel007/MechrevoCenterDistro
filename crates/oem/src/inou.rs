//! INOU v1 only. A matching ACPI HID identifies a transport, not its register map.
use gtk::glib;
use std::{fs, io, os::unix::fs::FileExt, path::Path};

// SYSPOWER protocol verified by readback on the firmware revisions in inou-v1.tsv.
// Never take offsets, physical addresses or raw bytes from socket requests or data files.
const MODE_OFFSET: u64 = 0x0751;
const MODES: [(&str, u8); 3] = [
    ("power-saver", 0xa0),
    ("balanced", 0),
    ("performance", 0x10),
];

fn fingerprint(root: &Path) -> Option<String> {
    let mut bytes = fs::read(root.join("sys/firmware/acpi/tables/DSDT")).ok()?;
    if !bytes.starts_with(b"DSDT") || bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b)) != 0 {
        return None;
    }
    for field in [
        "board_vendor",
        "board_name",
        "board_version",
        "bios_version",
        "ec_firmware_release",
    ] {
        let value = fs::read_to_string(root.join("sys/class/dmi/id").join(field)).ok()?;
        if value.trim().is_empty() || value.lines().count() != 1 || !value.ends_with('\n') {
            return None;
        }
        bytes.extend(value.as_bytes());
    }
    glib::compute_checksum_for_data(glib::ChecksumType::Sha256, &bytes).map(|s| s.to_string())
}

fn permissions(catalog: &str, fingerprint: &str) -> Option<Vec<&'static str>> {
    let mut entries = catalog
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(key, _)| *key == fingerprint);
    let (_, writes) = entries.next()?;
    if entries.next().is_some() {
        return None;
    }
    let mut allowed = Vec::new();
    for mode in writes.split_whitespace() {
        let &(name, _) = MODES.iter().find(|(name, _)| *name == mode)?;
        if allowed.contains(&name) {
            return None;
        }
        allowed.push(name);
    }
    Some(allowed)
}

fn resource(map: &str, device: &str) -> Option<u64> {
    let mut address = None;
    let mut previous_end = 0;
    for line in map.lines() {
        let (range, owner) = line.split_once(" : ")?;
        let (start, end) = range.trim().split_once('-')?;
        let start = u64::from_str_radix(start, 16).ok()?;
        let end = u64::from_str_radix(end, 16).ok()?;
        if owner == device {
            let byte = start.checked_add(MODE_OFFSET)?;
            if address.is_some() || start <= previous_end || byte > end || line.starts_with(' ') {
                return None;
            }
            address = Some(byte);
        } else if address.is_some_and(|byte| (start..=end).contains(&byte)) {
            return None;
        }
        previous_end = previous_end.max(end);
    }
    address
}

fn locate(root: &Path) -> Option<u64> {
    let mut device = None;
    for entry in fs::read_dir(root.join("sys/bus/platform/devices")).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().into_string().ok()?;
        if !name.starts_with("INOU0000:") {
            continue;
        }
        let dir = entry.path();
        let field = |key| fs::read_to_string(dir.join("firmware_node").join(key)).ok();
        if device.is_some()
            || field("hid")?.trim() != "INOU0000"
            || field("status")?.trim().parse::<u32>().ok()? & 0xb != 0xb
            || dir.join("driver").try_exists().ok()?
        {
            return None;
        }
        device = Some(name);
    }
    let name = device?;
    for entry in fs::read_dir(root.join("sys/bus/wmi/devices")).ok()? {
        let entry = entry.ok()?;
        if entry.file_name().to_str()?.starts_with("ABBC0F6F-")
            && entry.path().join("driver").try_exists().ok()?
        {
            return None;
        }
    }
    resource(&fs::read_to_string(root.join("proc/iomem")).ok()?, &name)
}

pub struct Controller<'a> {
    root: &'a Path,
    writable: Vec<&'static str>,
}

impl<'a> Controller<'a> {
    pub fn detect(root: &'a Path) -> Option<Self> {
        let catalog = fs::read_to_string(root.join("usr/share/mechrevo/inou-v1.tsv")).ok()?;
        let writable = permissions(&catalog, &fingerprint(root)?)?;
        Some(Self { root, writable })
    }

    fn address(&self) -> io::Result<u64> {
        locate(self.root).ok_or_else(|| io::Error::other("no exclusive INOU resource"))
    }

    pub fn read(&self) -> io::Result<&'static str> {
        let address = self.address()?;
        self.read_at(address)
    }

    fn read_at(&self, address: u64) -> io::Result<&'static str> {
        let file = fs::File::open(self.root.join("dev/mem"))?;
        let mut byte = [0];
        file.read_exact_at(&mut byte, address)?;
        MODES
            .iter()
            .find(|(_, value)| *value == byte[0])
            .map(|m| m.0)
            .ok_or_else(|| io::Error::other("unknown mode byte"))
    }

    pub fn choices(&self) -> &[&'static str] {
        if self.writable.is_empty()
            || fs::OpenOptions::new()
                .write(true)
                .open(self.root.join("dev/mem"))
                .is_err()
        {
            return &[];
        }
        &self.writable
    }

    pub fn apply(&self, name: &str) -> io::Result<()> {
        let &(_, value) = MODES
            .iter()
            .find(|(mode, _)| *mode == name && self.writable.contains(mode))
            .ok_or_else(|| io::Error::other("unsupported operation"))?;
        let address = self.address()?;
        let current = self.read_at(address)?;
        if current == name {
            return Ok(());
        }
        let file = fs::OpenOptions::new()
            .write(true)
            .open(self.root.join("dev/mem"))?;
        if self.address()? != address {
            return Err(io::Error::other("resource changed"));
        }
        file.write_all_at(&[value], address)?;
        if self.read()? != name {
            return Err(io::Error::other("mode readback mismatch"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_must_be_named_unique_bounded_and_unclaimed() {
        let id = "INOU0000:42";
        assert_eq!(
            resource("9000-9fff : INOU0000:42", id),
            Some(0x9000 + MODE_OFFSET)
        );
        for map in [
            "0000-0000 : INOU0000:42",
            "9000-9001 : INOU0000:42",
            "9000-9fff : INOU0000:01",
            "9000-9fff : INOU0000:42\na000-afff : INOU0000:42",
            "9000-9fff : INOU0000:42\n  9000-9fff : driver",
            "8000-afff : System RAM\n9000-9fff : INOU0000:42",
        ] {
            assert_eq!(resource(map, id), None);
        }
    }

    #[test]
    fn unverified_firmware_cannot_authorize_access() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let tables = root.join("sys/firmware/acpi/tables");
        let dmi = root.join("sys/class/dmi/id");
        let catalog = root.join("usr/share/mechrevo");
        for dir in [&tables, &dmi, &catalog] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(tables.join("DSDT"), b"DSDT\xd1").unwrap();
        for field in [
            "board_vendor",
            "board_name",
            "board_version",
            "bios_version",
            "ec_firmware_release",
        ] {
            fs::write(dmi.join(field), "test\n").unwrap();
        }
        assert!(Controller::detect(root).is_none());
        let key = fingerprint(root).unwrap();
        fs::write(catalog.join("inou-v1.tsv"), format!("{key}\t\n")).unwrap();
        assert!(Controller::detect(root).unwrap().writable.is_empty());
        fs::write(dmi.join("bios_version"), "changed\n").unwrap();
        assert!(Controller::detect(root).is_none());
    }

    #[test]
    fn write_requires_known_byte_permission_and_unbound_device() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let dir = root.join("sys/bus/platform/devices/INOU0000:17");
        let firmware = dir.join("firmware_node");
        fs::create_dir_all(&firmware).unwrap();
        fs::write(firmware.join("status"), "11").unwrap();
        fs::write(firmware.join("hid"), "INOU0000").unwrap();
        for path in ["sys/bus/wmi/devices", "dev", "proc"] {
            fs::create_dir_all(root.join(path)).unwrap();
        }
        fs::write(root.join("proc/iomem"), "3000-3fff : INOU0000:17").unwrap();
        let ec = Controller {
            root,
            writable: vec!["performance"],
        };
        let path = root.join("dev/mem");
        fs::write(&path, []).unwrap();
        assert!(ec.apply("performance").is_err());
        assert_eq!(fs::metadata(&path).unwrap().len(), 0);
        let file = fs::File::create(&path).unwrap();
        let address = 0x3000 + MODE_OFFSET;
        file.write_all_at(&[0x01], address).unwrap();
        assert!(ec.apply("performance").is_err());
        file.write_all_at(&[0], address).unwrap();
        assert!(ec.apply("power-saver").is_err());
        fs::create_dir(dir.join("driver")).unwrap();
        assert!(ec.apply("performance").is_err());
        fs::remove_dir(dir.join("driver")).unwrap();
        assert_eq!(ec.read().unwrap(), "balanced");
        ec.apply("performance").unwrap();
        assert_eq!(ec.read().unwrap(), "performance");
    }
}
