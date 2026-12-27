//! Single-purpose root helper for changing the CPU turbo boost state.
//! It accepts only the expected previous and requested boolean states, or
//! `--restore` at boot to apply the saved setting.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
    process::ExitCode,
};

const STATE_PATH: &str = "/var/lib/mechrevo/turbo-v1.json";
const MAX_STATE_BYTES: u64 = 256;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    version: u8,
    enabled: bool,
}

fn save_state(path: &Path, enabled: bool) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("turbo state path has no parent"))?;
    fs::create_dir_all(parent)?;
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    let temporary = path.with_extension("tmp");
    let payload = Saved {
        version: 1,
        enabled,
    };
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(serde_json::to_string(&payload)?.as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
    fs::rename(&temporary, path)?;
    if let Ok(directory) = fs::File::open(parent) {
        let _ = directory.sync_all();
    }
    Ok(())
}

fn clear_state(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn read_state(path: &Path) -> io::Result<Option<bool>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file()
        || metadata.len() > MAX_STATE_BYTES
        || metadata.permissions().mode() & 0o077 != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid turbo state file",
        ));
    }
    let text = fs::read_to_string(path)?;
    let value: Saved = serde_json::from_str(&text)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid turbo state JSON"))?;
    if value.version != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported turbo state",
        ));
    }
    Ok(Some(value.enabled))
}

fn persist_state(path: &Path, target: bool) -> io::Result<()> {
    if target {
        clear_state(path)
    } else {
        save_state(path, false)
    }
}

fn restore_at(path: &Path, root: &Path) -> Result<(), String> {
    let saved =
        read_state(path).map_err(|error| format!("cannot read saved turbo state: {error}"))?;
    let Some(saved) = saved else {
        return Ok(());
    };
    let state = mechrevo_linux::turbo::scan(root)
        .ok_or_else(|| "turbo boost control is unavailable".to_owned())?;
    if state.enabled == saved {
        return Ok(());
    }
    match mechrevo_linux::turbo::apply_at(root, state.enabled, saved) {
        Ok(()) => {
            eprintln!(
                "mechrevo-turbo: restored turbo boost {}",
                if saved { "enabled" } else { "disabled" }
            );
            Ok(())
        }
        Err(reason) => Err(format!("cannot restore turbo boost setting: {reason}")),
    }
}

fn restore() -> ExitCode {
    match restore_at(Path::new(STATE_PATH), Path::new("/")) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("mechrevo-turbo: {message}");
            ExitCode::FAILURE
        }
    }
}

fn parse(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [flag] = args.as_slice() {
        if flag == "--restore" {
            return restore();
        }
        return ExitCode::from(4);
    }
    let [before, target] = args.as_slice() else {
        return ExitCode::from(4);
    };
    let (Some(before), Some(target)) = (parse(before), parse(target)) else {
        return ExitCode::from(4);
    };
    match mechrevo_linux::turbo::set(before, target) {
        Ok(()) => {
            if let Err(error) = persist_state(Path::new(STATE_PATH), target) {
                eprintln!("mechrevo-turbo: cannot save turbo state: {error}");
                let _ = mechrevo_linux::turbo::set(target, before);
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err("turboMismatch") => ExitCode::from(2),
        Err("turboChanged") => ExitCode::from(3),
        Err(_) => ExitCode::from(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn saves_reads_and_clears_turbo_state() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("turbo-v1.json");
        save_state(&path, false).unwrap();
        assert_eq!(read_state(&path).unwrap(), Some(false));
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        clear_state(&path).unwrap();
        assert_eq!(read_state(&path).unwrap(), None);
        clear_state(&path).unwrap();
        persist_state(&path, false).unwrap();
        assert_eq!(read_state(&path).unwrap(), Some(false));
        persist_state(&path, true).unwrap();
        assert_eq!(read_state(&path).unwrap(), None);
    }

    #[test]
    fn rejects_invalid_or_unsafe_saved_state() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("turbo-v1.json");
        for body in [
            r#"{"version":2,"enabled":false}"#,
            r#"{"version":1,"enabled":"no"}"#,
            r#"{"version":1,"enabled":false,"extra":true}"#,
            "not json",
        ] {
            fs::write(&path, body).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            assert!(read_state(&path).is_err(), "accepted {body}");
        }
        fs::write(&path, r#"{"version":1,"enabled":false}"#).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_state(&path).is_err());
    }

    #[test]
    fn restores_saved_state_after_reboot() {
        let root = tempfile::tempdir().unwrap();
        let file = root
            .path()
            .join("sys/devices/system/cpu/intel_pstate/no_turbo");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "0\n").unwrap();
        let state = tempfile::tempdir().unwrap();
        let path = state.path().join("turbo-v1.json");
        save_state(&path, false).unwrap();
        restore_at(&path, root.path()).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap().trim(), "1");
        restore_at(&path, root.path()).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap().trim(), "1");
        clear_state(&path).unwrap();
        fs::write(&file, "0\n").unwrap();
        restore_at(&path, root.path()).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap().trim(), "0");
    }
}
