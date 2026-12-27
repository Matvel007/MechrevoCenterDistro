//! Single-purpose system helper. Recheck the battery and allowed values after
//! authorization. Never accept a filesystem path or a command from the caller.
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
    process::ExitCode,
};

const STATE_PATH: &str = "/var/lib/mechrevo/charge-v1.json";
const MAX_STATE_BYTES: u64 = 256;

fn save_state(path: &Path, id: &str, value: u64) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("charge state path has no parent"))?;
    fs::create_dir_all(parent)?;
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    let temporary = path.with_extension("tmp");
    let payload = serde_json::json!({
        "version": 1,
        "id": id,
        "operation": "end",
        "value": value,
    });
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

fn read_state(path: &Path) -> io::Result<Option<(String, u64)>> {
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
            "invalid charge state file",
        ));
    }
    let text = fs::read_to_string(path)?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid charge state JSON"))?;
    let id = value
        .get("id")
        .and_then(|v| v.as_str())
        .filter(|v| {
            !v.is_empty()
                && v.len() <= 64
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid battery id"))?;
    let valid_operation = value.get("operation").and_then(|v| v.as_str()) == Some("end");
    let valid_version = value.get("version").and_then(|v| v.as_u64()) == Some(1);
    let number = value
        .get("value")
        .and_then(|v| v.as_u64())
        .filter(|v| (1..=99).contains(v))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid charge limit"))?;
    if !valid_operation || !valid_version {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported charge state",
        ));
    }
    Ok(Some((id.to_owned(), number)))
}

fn persist_end(path: &Path, id: &str, value: &str) -> io::Result<()> {
    let number = value
        .parse::<u64>()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid charge limit"))?;
    if number == 100 {
        clear_state(path)
    } else if (1..=99).contains(&number) {
        save_state(path, id, number)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid charge limit",
        ))
    }
}

fn restore_limit(path: &Path) -> Result<(), String> {
    let saved = read_state(path).map_err(|error| format!("cannot read saved limit: {error}"))?;
    let Some((id, value)) = saved else {
        return Ok(());
    };
    let target = value.to_string();
    let before = mechrevo_linux::charging_value(&id, "end")
        .ok_or_else(|| format!("battery {id} charge limit is unavailable"))?;
    if before == target {
        return Ok(());
    }
    match mechrevo_linux::set_charging(&id, "end", &before, &target) {
        Ok(()) => {
            eprintln!("mechrevo-charge: restored {id} charge limit {before} -> {target}");
            Ok(())
        }
        Err(reason) => Err(format!("cannot restore {id} charge limit: {reason}")),
    }
}

fn restore() -> ExitCode {
    match restore_limit(Path::new(STATE_PATH)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("mechrevo-charge: {message}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [flag] = args.as_slice() {
        if flag == "--restore" {
            return restore();
        }
        return ExitCode::FAILURE;
    }
    let [id, op, before, value] = args.as_slice() else {
        return ExitCode::FAILURE;
    };
    match mechrevo_linux::set_charging(id, op, before, value) {
        Ok(()) => {
            if op == "end" {
                if let Err(error) = persist_end(Path::new(STATE_PATH), id, value) {
                    eprintln!("mechrevo-charge: cannot save charge limit: {error}");
                    let _ = mechrevo_linux::set_charging(id, op, value, before);
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
        Err("chargeMismatch") => ExitCode::from(2),
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_reads_and_clears_limit() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("charge-v1.json");
        save_state(&path, "BAT0", 80).unwrap();
        assert_eq!(read_state(&path).unwrap(), Some(("BAT0".to_owned(), 80)));
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        clear_state(&path).unwrap();
        assert_eq!(read_state(&path).unwrap(), None);
        clear_state(&path).unwrap();
    }

    #[test]
    fn rejects_invalid_or_unsafe_saved_state() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("charge-v1.json");
        for body in [
            r#"{"version":1,"id":"BAT0","operation":"end","value":100}"#,
            r#"{"version":1,"id":"BAT0","operation":"end","value":0}"#,
            r#"{"version":1,"id":"../BAT0","operation":"end","value":80}"#,
            r#"{"version":2,"id":"BAT0","operation":"end","value":80}"#,
            r#"{"version":1,"id":"BAT0","operation":"start","value":80}"#,
            "not json",
        ] {
            fs::write(&path, body).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            assert!(read_state(&path).is_err(), "accepted {body}");
        }
        fs::write(
            &path,
            r#"{"version":1,"id":"BAT0","operation":"end","value":80}"#,
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_state(&path).is_err());
    }

    #[test]
    fn limit_100_removes_saved_state() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("charge-v1.json");
        persist_end(&path, "BAT0", "80").unwrap();
        assert!(read_state(&path).unwrap().is_some());
        persist_end(&path, "BAT0", "100").unwrap();
        assert_eq!(read_state(&path).unwrap(), None);
        assert!(persist_end(&path, "BAT0", "0").is_err());
        assert!(persist_end(&path, "BAT0", "bad").is_err());
    }
}
