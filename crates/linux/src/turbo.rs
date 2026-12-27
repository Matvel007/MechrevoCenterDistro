//! CPU turbo boost control through standard Linux cpufreq/pstate sysfs.

use crate::{attribute, text, Access};
use serde::Serialize;
use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

pub const TURBO_HELPER: &str = "/usr/lib/mechrevo/turbo";
const NO_TURBO: &str = "sys/devices/system/cpu/intel_pstate/no_turbo";
const BOOST: &str = "sys/devices/system/cpu/cpufreq/boost";

#[derive(Debug, Serialize)]
pub struct Turbo {
    /// True when the CPU is allowed to use turbo frequencies.
    pub enabled: bool,
    pub access: Access,
}

#[derive(Clone, Copy)]
enum Source {
    IntelPstate,
    Cpufreq,
}

impl Source {
    fn parse(self, raw: &str) -> Option<bool> {
        match (self, raw.trim()) {
            (Self::IntelPstate, "0") => Some(true),
            (Self::IntelPstate, "1") => Some(false),
            (Self::Cpufreq, "1") => Some(true),
            (Self::Cpufreq, "0") => Some(false),
            _ => None,
        }
    }

    fn raw(self, enabled: bool) -> &'static str {
        match (self, enabled) {
            (Self::IntelPstate, true) | (Self::Cpufreq, false) => "0",
            (Self::IntelPstate, false) | (Self::Cpufreq, true) => "1",
        }
    }
}

fn interface(root: &Path) -> Option<(PathBuf, Source, bool)> {
    let no_turbo = root.join(NO_TURBO);
    if let Some(raw) = text(&no_turbo) {
        if let Some(enabled) = Source::IntelPstate.parse(&raw) {
            return Some((no_turbo, Source::IntelPstate, enabled));
        }
    }
    let boost = root.join(BOOST);
    let raw = text(&boost)?;
    Some((boost, Source::Cpufreq, Source::Cpufreq.parse(&raw)?))
}

fn root_helper_ready() -> bool {
    use std::os::unix::fs::MetadataExt;
    let secure = |path: &str| {
        std::fs::symlink_metadata(path).is_ok_and(|m| {
            m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0 && m.mode() & 0o001 != 0
        })
    };
    secure(TURBO_HELPER)
        && crate::find_program("pkexec").is_some_and(|p| secure(p.to_str().unwrap_or_default()))
}

fn setting_access(path: &Path) -> Access {
    use std::os::unix::fs::MetadataExt;
    let access = attribute(path);
    if access != Access::ReadOnly || !path.metadata().is_ok_and(|m| m.mode() & 0o222 != 0) {
        return access;
    }
    if rustix::fs::access(path, rustix::fs::Access::WRITE_OK).is_ok() {
        return Access::Writable;
    }
    if root_helper_ready() {
        Access::Authorize
    } else {
        Access::ReadOnly
    }
}

pub fn scan(root: &Path) -> Option<Turbo> {
    let (path, _, enabled) = interface(root)?;
    Some(Turbo {
        enabled,
        access: setting_access(&path),
    })
}

fn write_state(path: &Path, value: &str) -> Result<(), &'static str> {
    let mut file = OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|_| "turboFailed")?;
    file.write_all(format!("{value}\n").as_bytes())
        .map_err(|_| "turboFailed")?;
    Ok(())
}

pub fn apply_at(root: &Path, before: bool, target: bool) -> Result<(), &'static str> {
    let (path, source, current) = interface(root).ok_or("turboUnavailable")?;
    if current != before {
        return Err("turboChanged");
    }
    if current == target {
        return Ok(());
    }
    match setting_access(&path) {
        Access::Writable => {}
        Access::Authorize => return Err("authorize"),
        _ => return Err("turboUnavailable"),
    }
    write_state(&path, source.raw(target))?;
    let after = interface(root).map(|(_, _, enabled)| enabled);
    if after == Some(target) {
        return Ok(());
    }
    let _ = write_state(&path, source.raw(before));
    Err("turboMismatch")
}

pub fn set(before: bool, target: bool) -> Result<(), &'static str> {
    apply_at(Path::new("/"), before, target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn setup(path: &str, value: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, value).unwrap();
        dir
    }

    #[test]
    fn reads_both_standard_interfaces_with_correct_polarity() {
        let intel = setup(NO_TURBO, "0\n");
        let state = scan(intel.path()).unwrap();
        assert!(state.enabled && state.access == Access::Writable);
        apply_at(intel.path(), true, false).unwrap();
        assert_eq!(
            fs::read_to_string(intel.path().join(NO_TURBO))
                .unwrap()
                .trim(),
            "1"
        );
        assert!(!scan(intel.path()).unwrap().enabled);
        assert_eq!(apply_at(intel.path(), true, false), Err("turboChanged"));
        apply_at(intel.path(), false, true).unwrap();
        assert!(scan(intel.path()).unwrap().enabled);

        let cpufreq = setup(BOOST, "1\n");
        assert!(scan(cpufreq.path()).unwrap().enabled);
        apply_at(cpufreq.path(), true, false).unwrap();
        assert_eq!(
            fs::read_to_string(cpufreq.path().join(BOOST))
                .unwrap()
                .trim(),
            "0"
        );
        assert!(!scan(cpufreq.path()).unwrap().enabled);
        apply_at(cpufreq.path(), false, true).unwrap();
        assert_eq!(
            fs::read_to_string(cpufreq.path().join(BOOST))
                .unwrap()
                .trim(),
            "1"
        );
    }

    #[test]
    fn rejects_invalid_or_missing_values_and_checks_before_state() {
        let dir = tempfile::tempdir().unwrap();
        assert!(scan(dir.path()).is_none());
        assert_eq!(apply_at(dir.path(), true, false), Err("turboUnavailable"));
        let invalid = setup(NO_TURBO, "2\n");
        assert!(scan(invalid.path()).is_none());
        let changed = setup(NO_TURBO, "1\n");
        assert_eq!(apply_at(changed.path(), true, false), Err("turboChanged"));
    }
}
