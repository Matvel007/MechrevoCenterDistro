//! INOU v1 only. A matching ACPI HID identifies a transport, not its register map.
use crate::aml::{self, Layout};
use std::{
    fs, io,
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
};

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

fn device_dir(root: &Path) -> Option<PathBuf> {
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
        {
            return None;
        }
        device = Some(dir);
    }
    for entry in fs::read_dir(root.join("sys/bus/wmi/devices")).ok()? {
        let entry = entry.ok()?;
        if entry.file_name().to_str()?.starts_with("ABBC0F6F-")
            && entry.path().join("driver").try_exists().ok()?
        {
            return None;
        }
    }
    device
}

fn locate(root: &Path, layout: &Layout, offset: u64) -> Option<u64> {
    let dir = device_dir(root)?;
    if !matches!(dir.join("driver").symlink_metadata(), Err(e) if e.kind() == io::ErrorKind::NotFound)
    {
        return None;
    }
    resource(
        &fs::read_to_string(root.join("proc/iomem")).ok()?,
        dir.file_name()?.to_str()?,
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

    // An ACPI HID is not proof of the register map. Loading the module is
    // allowed only for a matching AML reader and an unclaimed resource.
    fn load_policy(&self) -> Option<bool> {
        if self.layout.offset != 0x751 {
            return None;
        }
        locate(self.root, &self.layout, 0x7c6)?;
        Some(
            self.layout.custom_mode
                && self.layout.fan_flags
                && self.layout.fan_versions
                && self.layout.writable.len() == MODES.len()
                && locate(self.root, &self.layout, 0xf5f).is_some(),
        )
    }

    pub fn prepare_driver(&self) -> io::Result<()> {
        if self.driver_dir().is_none() {
            let guarded = self.load_policy().ok_or_else(|| {
                io::Error::other("unverified INOU layout, device conflict or missing resource")
            })?;
            let mut command = std::process::Command::new("modprobe");
            command
                .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
                .args(["--use-blacklist", "mechrevo_inou"]);
            if guarded {
                command.arg("auto_write=1");
            }
            if !command.status()?.success() {
                return Err(io::Error::other(
                    "INOU module load failed; check DKMS and kernel headers",
                ));
            }
        }
        if self.driver_dir().is_none() || self.byte(self.layout.offset).is_none() {
            return Err(io::Error::other("INOU driver did not bind or read back"));
        }
        if !self.fan_writer_available() {
            eprintln!("INOU is read-only: hardware write support not confirmed");
        }
        Ok(())
    }

    fn address(&self) -> io::Result<u64> {
        locate(self.root, &self.layout, self.layout.offset)
            .ok_or_else(|| io::Error::other("no exclusive INOU resource"))
    }

    pub fn read(&self) -> io::Result<&'static str> {
        let mut byte = self
            .byte(self.layout.offset)
            .ok_or_else(|| io::Error::other("mode unavailable"))?;
        if byte & 0x40 != 0 && self.boost() == Some(true) {
            byte &= !0x40;
        }
        Self::decode_mode(byte)
    }

    // INOU 0x751 bit 6 is independent of TBME/UFME. Only use the named
    // driver interface with a verified layout and both PWM channels.
    pub fn boost(&self) -> Option<bool> {
        if !self.layout.fan_versions
            || self.layout.offset != 0x751
            || self.layout.writable.is_empty()
            || !self.fan_writer_available()
        {
            return None;
        }
        let value = self.byte(0x751)?;
        Self::decode_mode(value & !0x40).ok()?;
        let state = fs::read_to_string(device_dir(self.root)?.join("fan_boost")).ok()?;
        match (state.trim(), value & 0x40) {
            ("1", 0x40) => Some(true),
            ("0", 0) => Some(false),
            _ => None,
        }
    }

    pub fn full_pwm(&self) -> bool {
        self.byte(0x75b) == Some(200) && self.byte(0x75c) == Some(200)
    }

    fn byte(&self, offset: u64) -> Option<u8> {
        let dir = device_dir(self.root)?;
        let driver = dir.join("driver");
        match driver.symlink_metadata() {
            Ok(_) => {
                let expected = self.root.join("sys/bus/platform/drivers/mechrevo-inou");
                if driver.canonicalize().ok()? != expected || self.layout.offset != 0x751 {
                    return None;
                }
                // Require the exclusive reservation to cover the same region as AML.
                let map = fs::read_to_string(self.root.join("proc/iomem")).ok()?;
                let mut regions = map
                    .lines()
                    .filter_map(|line| line.trim().strip_suffix(" : mechrevo-inou"));
                let (start, end) = regions.next()?.split_once('-')?;
                if regions.next().is_some()
                    || u64::from_str_radix(start, 16).ok()? != self.layout.base
                    || self.layout.base.checked_add(offset)? > u64::from_str_radix(end, 16).ok()?
                {
                    return None;
                }
                let attr = match offset {
                    0x727 if self.layout.custom_mode => "custom_byte",
                    0x751 => "mode_byte",
                    0x75b => "pwm1_raw",
                    0x75c => "pwm2_raw",
                    0x44f => "gpu_temp",
                    0x782 => "fan_version",
                    0x78e => "fan_ctrl",
                    0x7c5 => "fan_split",
                    0x7c6 => "fan_enable",
                    _ => return None,
                };
                fs::read_to_string(dir.join(attr)).ok()?.trim().parse().ok()
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let address = locate(self.root, &self.layout, offset)?;
                let mut value = [0];
                fs::File::open(self.root.join("dev/mem"))
                    .ok()?
                    .read_exact_at(&mut value, address)
                    .ok()?;
                Some(value[0])
            }
            Err(_) => None,
        }
    }

    // These are protocol flags, not proof of channel assignments or write support.
    pub fn fan_status(&self) -> Option<String> {
        if !self.layout.fan_flags {
            return None;
        }
        let sample = || {
            let mut bytes = std::collections::BTreeMap::new();
            let mut bit = |(offset, shift): (u64, u64)| {
                let byte = (*bytes.entry(offset).or_insert_with(|| self.byte(offset)))?;
                (byte < 0xfe).then_some(byte & (1 << shift) != 0)
            };
            let [universal, split, enabled] = aml::FAN_FLAGS.map(&mut bit);
            let versions = self.layout.fan_versions.then(|| aml::FAN_VERSIONS.map(bit));
            Some(([universal?, split?, enabled?], versions))
        };
        let mode = self.read().ok()?;
        let flags = sample()?;
        if flags != sample()? || self.read().ok()? != mode {
            return None;
        }
        let ([universal, split, enabled], versions) = flags;
        let hints = match versions {
            Some([Some(v2), Some(v3), Some(v35)]) => format!(" v2_new={v2} v3={v3} v3_5={v35}"),
            _ => String::new(),
        };
        Some(format!(
            "mode={mode} universal={universal} split={split} enabled={enabled}{hints}"
        ))
    }

    // Platform sensor, not a PCI adapter reading. VGAT is in whole °C.
    pub fn gpu_temperature(&self) -> Option<u8> {
        self.byte(self.layout.gpu_temp?)
            .filter(|v| (1..=150).contains(v))
    }

    // Raw channel IDs are not CPU/GPU assignments. Values use the kernel
    // driver's PWM_MAX=200, never the units of the JSON curve editor.
    pub fn cooling(&self) -> io::Result<String> {
        let mode = self.read()?;
        let mut reply = mode.to_owned();
        for &(id, offset) in &self.layout.pwm {
            if let Some(value) = self.byte(offset).filter(|v| *v <= 200) {
                reply.push_str(&format!(" {id}:{value}"));
            }
        }
        if self.read()? != mode {
            return Err(io::Error::other("mode changed"));
        }
        Ok(reply)
    }

    pub fn fan_table(&self) -> Option<Vec<u8>> {
        let dir = device_dir(self.root)?;
        let driver = dir.join("driver");
        if driver.symlink_metadata().is_ok() {
            return None;
        }
        let mut table = Vec::with_capacity(0x60);
        for offset in 0x0f00..0x0f60 {
            table.push(self.byte(offset)?);
        }
        Some(table)
    }

    pub fn fan_device_path(&self) -> PathBuf {
        self.root.join("dev/mechrevo-fan")
    }

    fn driver_dir(&self) -> Option<PathBuf> {
        let dir = device_dir(self.root)?;
        if dir.join("driver").canonicalize().ok()?
            != self.root.join("sys/bus/platform/drivers/mechrevo-inou")
        {
            return None;
        }
        Some(dir)
    }

    pub fn key_lock(&self, function: bool, before: Option<&str>) -> Option<String> {
        let dir = self.driver_dir()?;
        if function {
            let bytes = fs::read(
                self.root
                    .join(mechrevo_linux::mux::VARIABLE.trim_start_matches('/')),
            )
            .ok()?;
            if bytes.len() != 184
                || bytes[..4] != [7, 0, 0, 0]
                || bytes[4 + 67] != 24
                || bytes[4 + 103] > 1
                || !self.layout.custom_mode
                || fs::read_to_string(dir.join("mux_status"))
                    .ok()?
                    .split_whitespace()
                    .nth(1)?
                    .parse::<u8>()
                    .ok()?
                    != bytes[4 + 6]
            {
                return None;
            }
        }
        let file = dir.join(if function { "fn_lock" } else { "win_lock" });
        if let Some(value) = before {
            if !matches!(value, "0" | "1") {
                return None;
            }
            fs::write(&file, value).ok()?;
        }
        let result = fs::read_to_string(file).ok()?;
        let (locked, writable) = result.trim().split_once(' ')?;
        if !matches!(locked, "0" | "1") || !matches!(writable, "0" | "1") || before == Some(locked)
        {
            return None;
        }
        Some(result.trim().into())
    }

    pub fn keyboard(&self, change: Option<&str>) -> Option<String> {
        let file = self.driver_dir()?.join("keyboard");
        if let Some(pair) = change {
            if pair.len() != 20 || !pair.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            fs::write(&file, pair).ok()?;
        }
        let result = fs::read_to_string(file).ok()?;
        let (token, access) = result.trim().split_once(' ')?;
        if token.len() != 10
            || !token.bytes().all(|b| b.is_ascii_hexdigit())
            || !matches!(access, "0" | "1")
            || change.is_some_and(|pair| pair[10..] != *token)
        {
            return None;
        }
        Some(result.trim().to_owned())
    }

    pub fn fan_writer_available(&self) -> bool {
        if !self.layout.custom_mode {
            return false;
        }
        let Some(dir) = device_dir(self.root) else {
            return false;
        };
        if !dir
            .join("driver")
            .canonicalize()
            .is_ok_and(|driver| driver == self.root.join("sys/bus/platform/drivers/mechrevo-inou"))
        {
            return false;
        }
        let allow_write = fs::read_to_string(
            self.root
                .join("sys/module/mechrevo_inou/parameters/allow_write"),
        )
        .ok()
        .is_some_and(|value| matches!(value.trim(), "1" | "Y" | "y"));
        allow_write && self.fan_device_path().exists()
    }

    fn read_at(&self, address: u64) -> io::Result<&'static str> {
        let file = fs::File::open(self.root.join("dev/mem"))?;
        let mut byte = [0];
        file.read_exact_at(&mut byte, address)?;
        Self::decode_mode(byte[0])
    }

    fn decode_mode(byte: u8) -> io::Result<&'static str> {
        MODES
            .iter()
            .find(|(_, value)| *value == byte)
            .map(|m| m.0)
            .ok_or_else(|| io::Error::other("unknown mode byte"))
    }

    pub fn custom(&self) -> Option<bool> {
        if !self.layout.custom_mode || !self.fan_writer_available() {
            return None;
        }
        self.byte(0x727)
            .filter(|v| *v < 0xfe)
            .map(|v| v & 0x40 != 0)
    }

    pub fn mode_keys(&self) -> Option<u32> {
        if !self.layout.custom_mode || self.layout.writable.len() != MODES.len() {
            return None;
        }
        let wmi = self.root.join("sys/bus/wmi/drivers/mechrevo-mode-key");
        if !fs::read_dir(wmi)
            .ok()?
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().starts_with("ABBC0F72-"))
        {
            return None;
        }
        fs::read_to_string(device_dir(self.root)?.join("mode_keys"))
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    fn mode_writer(&self) -> Option<fs::File> {
        if !self.layout.fan_flags || self.custom().is_none() || self.read().is_err() {
            return None;
        }
        fs::OpenOptions::new()
            .write(true)
            .open(device_dir(self.root)?.join("oem_mode"))
            .ok()
    }

    pub fn choices(&self) -> &[&'static str] {
        if self.mode_writer().is_some() {
            return &self.layout.writable;
        }
        if self.layout.writable.is_empty()
            || self.address().is_err()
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
        if let Some(mut writer) = self.mode_writer() {
            use std::io::Write;
            writer.write_all(name.as_bytes())?;
            if self.read()? != name || self.custom() != Some(false) {
                return Err(io::Error::other("OEM mode not confirmed"));
            }
            return Ok(());
        }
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
            custom_mode: false,
            fan_flags: false,
            fan_versions: false,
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
    fn driver_reads_only_named_attributes_and_never_falls_back_on_failure() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let dir = root.join("sys/bus/platform/devices/INOU0000:03");
        let driver = root.join("sys/bus/platform/drivers/mechrevo-inou");
        fs::create_dir_all(&driver).unwrap();
        fs::create_dir_all(dir.join("firmware_node")).unwrap();
        fs::write(dir.join("firmware_node/hid"), "INOU0000").unwrap();
        fs::write(dir.join("firmware_node/status"), "15").unwrap();
        std::os::unix::fs::symlink(&driver, dir.join("driver")).unwrap();
        for path in ["sys/bus/wmi/devices", "dev", "proc"] {
            fs::create_dir_all(root.join(path)).unwrap();
        }
        fs::write(root.join("dev/mem"), vec![0; 0x4000]).unwrap();
        let map = root.join("proc/iomem");
        fs::write(&map, "3000-3fff : INOU0000:03\n  3000-3fff : mechrevo-inou").unwrap();
        let ec = Controller {
            root,
            layout: Layout {
                custom_mode: true,
                base: 0x3000,
                offset: 0x751,
                pwm: vec![(1, 0x75b), (2, 0x75c)],
                gpu_temp: Some(0x44f),
                fan_flags: true,
                fan_versions: true,
                writable: vec!["performance"],
            },
        };
        for (attr, value) in [
            ("mode_byte", "16"),
            ("pwm1_raw", "56"),
            ("pwm2_raw", "57"),
            ("gpu_temp", "49"),
            ("fan_ctrl", "64"),
            ("fan_split", "0"),
            ("fan_enable", "0"),
        ] {
            fs::write(dir.join(attr), value).unwrap();
        }
        assert_eq!(ec.cooling().unwrap(), "performance 1:56 2:57");
        assert_eq!(ec.gpu_temperature(), Some(49));
        assert_eq!(
            ec.fan_status().unwrap(),
            "mode=performance universal=true split=false enabled=false"
        );
        assert!(ec.choices().is_empty());
        fs::write(dir.join("fan_version"), "9").unwrap();
        fs::write(dir.join("fan_ctrl"), "66").unwrap();
        assert!(ec
            .fan_status()
            .unwrap()
            .ends_with(" v2_new=true v3=true v3_5=true"));
        fs::write(dir.join("fan_version"), "255").unwrap();
        assert!(!ec.fan_status().unwrap().contains("v2_new"));
        assert!(ec.apply("performance").is_err());
        fs::write(dir.join("pwm1_raw"), "256").unwrap();
        assert_eq!(ec.cooling().unwrap(), "performance 2:57");
        fs::remove_file(dir.join("fan_ctrl")).unwrap();
        assert!(ec.fan_status().is_none());
        fs::write(&map, "3000-3fff : INOU0000:03").unwrap();
        assert!(ec.read().is_err());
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
                custom_mode: false,
                fan_flags: false,
                fan_versions: false,
                gpu_temp: Some(0x410),
                pwm: vec![(1, 0x457), (2, 0x458)],
                base: 0x3000,
                offset: 0x456,
                writable: vec!["performance"],
            },
        };
        let path = root.join("dev/mem");
        assert_eq!(ec.load_policy(), None);
        ec.layout.offset = 0x751;
        assert_eq!(ec.load_policy(), Some(false));
        ec.layout.custom_mode = true;
        ec.layout.fan_flags = true;
        ec.layout.fan_versions = true;
        ec.layout.writable = vec!["performance", "balanced", "power-saver"];
        assert_eq!(ec.load_policy(), Some(true));
        fs::write(root.join("proc/iomem"), "3000-3eff : INOU0000:17").unwrap();
        assert_eq!(ec.load_policy(), Some(false));
        fs::write(root.join("proc/iomem"), "3000-3fff : INOU0000:17").unwrap();
        fs::create_dir(dir.join("driver")).unwrap();
        assert_eq!(ec.load_policy(), None);
        fs::remove_dir(dir.join("driver")).unwrap();
        ec.layout.offset = 0x456;
        ec.layout.custom_mode = false;
        ec.layout.fan_flags = false;
        ec.layout.fan_versions = false;
        ec.layout.writable = vec!["performance"];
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
        file.write_all_at(&[0x40], 0x378e).unwrap();
        file.write_all_at(&[0x20, 0x03], 0x37c5).unwrap();
        assert!(ec.fan_status().is_none());
        ec.layout.fan_flags = true;
        assert_eq!(
            ec.fan_status().unwrap(),
            "mode=performance universal=true split=false enabled=false"
        );
        file.write_all_at(&[0xa0, 0x07], 0x37c5).unwrap();
        assert_eq!(
            ec.fan_status().unwrap(),
            "mode=performance universal=true split=true enabled=true"
        );
        file.write_all_at(&[0xff], 0x378e).unwrap();
        assert!(ec.fan_status().is_none());
    }
}
