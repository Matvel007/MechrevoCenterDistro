//! On-demand access to the DMI product serial number.
//!
//! The sysfs attribute is normally readable only by root. The UI asks a
//! single-purpose helper through pkexec instead of reading it during routine
//! monitoring or running the whole application as administrator.

use std::{fs, io::Read, path::Path};

pub const HELPER: &str = "/usr/lib/mechrevo/serial";
pub const PRODUCT_SERIAL: &str = "/sys/class/dmi/id/product_serial";
pub const MAX_SERIAL_BYTES: usize = 128;

#[derive(Debug, PartialEq, Eq)]
pub enum SerialError {
    Unreadable,
    NotSet,
}

/// Keep a plausible DMI serial and reject placeholders or unsafe control
/// characters before the value crosses the process boundary.
pub fn valid_serial(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty() || value.len() > MAX_SERIAL_BYTES || value.chars().any(char::is_control) {
        return None;
    }
    let lower = value.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "default string"
            | "system product name"
            | "system serial number"
            | "to be filled by o.e.m."
            | "none"
            | "unknown"
            | "not specified"
            | "not applicable"
            | "n/a"
    ) {
        return None;
    }
    Some(value.to_owned())
}

pub fn read_product_serial(path: &Path) -> Result<String, SerialError> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|_| SerialError::Unreadable)?
        .take(1024)
        .read_to_end(&mut bytes)
        .map_err(|_| SerialError::Unreadable)?;
    let raw = String::from_utf8(bytes).map_err(|_| SerialError::Unreadable)?;
    valid_serial(&raw).ok_or(SerialError::NotSet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_clean_serial_and_rejects_placeholders() {
        assert_eq!(valid_serial("  ABC-12345\n"), Some("ABC-12345".into()));
        for value in [
            "",
            " \n",
            "Default String",
            "System Serial Number",
            "To Be Filled By O.E.M.",
            "not specified",
            "N/A",
            "ABC\n123",
            &"X".repeat(MAX_SERIAL_BYTES + 1),
        ] {
            assert!(valid_serial(value).is_none(), "accepted {value:?}");
        }
    }

    #[test]
    fn distinguishes_missing_and_unreadable_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("product_serial");
        assert_eq!(read_product_serial(&path), Err(SerialError::Unreadable));
        fs::write(&path, "Default String\n").unwrap();
        assert_eq!(read_product_serial(&path), Err(SerialError::NotSet));
        fs::write(&path, "SERIAL-1\n").unwrap();
        assert_eq!(read_product_serial(&path), Ok("SERIAL-1".into()));
    }
}
