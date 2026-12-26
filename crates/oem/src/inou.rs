//! INOU v1 only. A matching ACPI HID identifies a transport, not its register map.
use crate::aml::{self, Layout};
use std::{fs, io, os::unix::fs::FileExt, path::Path};

// SYSPOWER encoding from INOU readback. The firmware's PMSC method
// distinguishes TBME/UFME. Unknown encodings must never be overwritten.
const MODES: [(&str, u8); 3] = [
    ("power-saver", 0xa0),
    ("balanced", 0),
    ("performance", 0x10),
];

fn resource(map: &str, device: &str, layout: &Layout, offset: u64) -> Option<u64> {
    let mut address = None;
    let mut previous_end = 0;
    for line in map.lines() {
        let (range, owner) = line.split_once(" : ")?;
        let (start, end) = range.trim().split_once('-')?;
        let start = u64::from_str_radix(start, 16).ok()?;
        let end = u64::from_str_radix(end, 16).ok()?;
        if owner == device {
            let byte = start.checked_add(offset)?;
            if address.is_some()
                || start != layout.base
                || start <= previous_end
                || byte > end
                || line.starts_with(' ')
            {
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

fn locate(root: &Path, layout: &Layout, offset: u64) -> Option<u64> {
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
    resource(
        &fs::read_to_string(root.join("proc/iomem")).ok()?,
        &name,
        layout,
        offset,
    )
}

pub struct Controller<'a> {
    root: &'a Path,
    layout: Layout,
}

impl<'a> Controller<'a> {
    pub fn detect(root: &'a Path) -> Option<Self> {
        let table = fs::read(root.join("sys/firmware/acpi/tables/DSDT")).ok()?;
        Some(Self {
            root,
            layout: aml::layout(&table)?,
        })
    }

    fn address(&self) -> io::Result<u64> {
        locate(self.root, &self.layout, self.layout.offset)
            .ok_or_else(|| io::Error::other("no exclusive INOU resource"))
    }

    pub fn read(&self) -> io::Result<&'static str> {
        let address = self.address()?;
        self.read_at(address)
    }

    // Platform sensor, not a PCI adapter reading. VGAT is in whole °C.
    pub fn gpu_temperature(&self) -> Option<u8> {
        let address = locate(self.root, &self.layout, self.layout.gpu_temp?)?;
        let mut value = [0];
        fs::File::open(self.root.join("dev/mem"))
            .ok()?
            .read_exact_at(&mut value, address)
            .ok()?;
        (1..=150).contains(&value[0]).then_some(value[0])
    }

    // Raw channel IDs are not CPU/GPU assignments. Values use the kernel
    // driver's PWM_MAX=200, never the units of the JSON curve editor.
    pub fn cooling(&self) -> io::Result<String> {
        let mode = self.read()?;
        let mut reply = mode.to_owned();
        let file = fs::File::open(self.root.join("dev/mem"))?;
        for &(id, offset) in &self.layout.pwm {
            let Some(address) = locate(self.root, &self.layout, offset) else {
                continue;
            };
            let mut value = [0];
            if file.read_exact_at(&mut value, address).is_ok() && value[0] <= 200 {
                reply.push_str(&format!(" {id}:{}", value[0]));
            }
        }
        if self.read()? != mode {
            return Err(io::Error::other("mode changed"));
        }
        Ok(reply)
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
        if self.layout.writable.is_empty()
            || fs::OpenOptions::new()
                .write(true)
                .open(self.root.join("dev/mem"))
                .is_err()
        {
            return &[];
        }
        &self.layout.writable
    }

    pub fn apply(&self, name: &str) -> io::Result<()> {
        let &(_, value) = MODES
            .iter()
            .find(|(mode, _)| *mode == name && self.layout.writable.contains(mode))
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
        let layout = Layout {
            gpu_temp: None,
            pwm: vec![],
            base: 0x9000,
            offset: 0x123,
            writable: vec![],
        };
        assert_eq!(
            resource("9000-9fff : INOU0000:42", id, &layout, layout.offset),
            Some(0x9123)
        );
        for map in [
            "0000-0000 : INOU0000:42",
            "9000-9001 : INOU0000:42",
            "9000-9fff : INOU0000:01",
            "a000-afff : INOU0000:42",
            "9000-9fff : INOU0000:42\na000-afff : INOU0000:42",
            "9000-9fff : INOU0000:42\n  9000-9fff : driver",
            "8000-afff : System RAM\n9000-9fff : INOU0000:42",
        ] {
            assert_eq!(resource(map, id, &layout, layout.offset), None);
        }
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
        let mut ec = Controller {
            root,
            layout: Layout {
                gpu_temp: Some(0x410),
                pwm: vec![(1, 0x457), (2, 0x458)],
                base: 0x3000,
                offset: 0x456,
                writable: vec!["performance"],
            },
        };
        let path = root.join("dev/mem");
        fs::write(&path, []).unwrap();
        assert!(ec.apply("performance").is_err());
        assert_eq!(fs::metadata(&path).unwrap().len(), 0);
        let file = fs::File::create(&path).unwrap();
        let address = 0x3456;
        file.write_all_at(&[0x01], address).unwrap();
        assert!(ec.apply("performance").is_err());
        file.write_all_at(&[0], address).unwrap();
        ec.layout.writable.clear();
        assert!(ec.choices().is_empty());
        assert!(ec.apply("power-saver").is_err());
        ec.layout.writable.push("performance");
        fs::create_dir(dir.join("driver")).unwrap();
        file.write_all_at(&[49], 0x3410).unwrap();
        assert_eq!(ec.gpu_temperature(), None);
        assert!(ec.apply("performance").is_err());
        fs::remove_dir(dir.join("driver")).unwrap();
        assert_eq!(ec.gpu_temperature(), Some(49));
        for invalid in [0, 254, 255] {
            file.write_all_at(&[invalid], 0x3410).unwrap();
            assert_eq!(ec.gpu_temperature(), None);
        }
        assert_eq!(ec.read().unwrap(), "balanced");
        file.write_all_at(&[56, 255], address + 1).unwrap();
        assert_eq!(ec.cooling().unwrap(), "balanced 1:56");
        ec.apply("performance").unwrap();
        assert_eq!(ec.read().unwrap(), "performance");
    }
}
