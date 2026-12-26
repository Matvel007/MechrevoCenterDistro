//! Only the video-control interface of a single fixed, authorized USB camera.
use serde::Serialize;
use std::{fs, path::Path};

pub const HELPER: &str = "/usr/lib/mechrevo/camera";
pub const DRIVER: &str = "/sys/bus/usb/drivers/uvcvideo";
pub const RECORD: &str = "/run/mechrevo-camera.disabled";

#[derive(Serialize)]
pub struct Camera {
    pub token: String,
    pub enabled: bool,
    pub writable: bool,
    #[serde(skip)]
    pub interface: String,
}

fn field(path: &Path, key: &str) -> Option<String> {
    Some(fs::read_to_string(path.join(key)).ok()?.trim().to_owned())
}

fn inspect(dir: &Path, driver: &Path, record: &Path) -> Option<Camera> {
    let usb = dir.parent()?;
    if field(dir, "bInterfaceClass")? != "0e"
        || field(dir, "bInterfaceSubClass")? != "01"
        || field(usb, "removable")? != "fixed"
        || field(usb, "authorized")? != "1"
        || field(dir, "authorized")? != "1"
    {
        return None;
    }
    let interface = dir.file_name()?.to_str()?.to_owned();
    let token = format!(
        "{interface}:{}:{}:{}",
        field(usb, "devnum")?,
        field(usb, "idVendor")?,
        field(usb, "idProduct")?
    );
    let video = dir.join("video4linux");
    let enabled = match dir.join("driver").canonicalize() {
        Ok(bound)
            if bound == driver
                && fs::read_dir(video)
                    .ok()?
                    .flatten()
                    .any(|e| e.file_name().as_encoded_bytes().starts_with(b"video")) =>
        {
            true
        }
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound
                && !dir.join("video4linux").try_exists().ok()?
                && fs::read_to_string(record).ok()? == token =>
        {
            false
        }
        _ => return None,
    };
    Some(Camera {
        token,
        enabled,
        interface,
        writable: Path::new(HELPER).is_file() && crate::find_program("pkexec").is_some(),
    })
}

pub fn probe() -> Option<Camera> {
    let driver = Path::new(DRIVER);
    if !driver.join("bind").is_file() || !driver.join("unbind").is_file() {
        return None;
    }
    let mut found = None;
    for entry in fs::read_dir("/sys/bus/usb/devices").ok()? {
        let entry = entry.ok()?;
        if !entry.file_name().as_encoded_bytes().contains(&b':') {
            continue;
        }
        if let Some(camera) = inspect(
            &entry.path().canonicalize().ok()?,
            driver,
            Path::new(RECORD),
        ) {
            if found.is_some() {
                return None;
            }
            found = Some(camera);
        }
    }
    found
}

#[cfg(test)]
#[test]
fn never_enable_an_externally_disabled_camera() {
    let usb = std::env::temp_dir().join(format!("mechrevo-uvc-{}", std::process::id()));
    fs::create_dir(&usb).unwrap();
    let dir = usb.join("test:1.0");
    fs::create_dir(&dir).unwrap();
    let record = usb.join("record");
    for (name, value) in [
        ("removable", "fixed"),
        ("authorized", "1"),
        ("devnum", "3"),
        ("idVendor", "abcd"),
        ("idProduct", "abcd"),
    ] {
        fs::write(usb.join(name), value).unwrap();
    }
    for (name, value) in [
        ("bInterfaceClass", "0e"),
        ("bInterfaceSubClass", "01"),
        ("authorized", "1"),
    ] {
        fs::write(dir.join(name), value).unwrap();
    }
    let read = || inspect(&dir, Path::new(DRIVER), &record);
    assert!(read().is_none());
    fs::write(&record, "test:1.0:3:abcd:abcd").unwrap();
    assert!(!read().unwrap().enabled);
    for (name, value) in [
        ("authorized", "0"),
        ("devnum", "4"),
        ("removable", "removable"),
    ] {
        let path = usb.join(name);
        let old = fs::read(&path).unwrap();
        fs::write(&path, value).unwrap();
        assert!(read().is_none());
        fs::write(path, old).unwrap();
    }
    fs::remove_dir_all(usb).unwrap();
}
