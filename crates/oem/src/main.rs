mod aml;
mod fan;
mod inou;

use inou::Controller;
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

struct FanLease {
    file: fs::File,
}

struct FanManager {
    lease: Mutex<Option<FanLease>>,
}

impl FanManager {
    fn new() -> Self {
        Self {
            lease: Mutex::new(None),
        }
    }

    fn apply(&self, path: &Path, table: &[u8]) -> io::Result<()> {
        if table.len() != 0x60 {
            return Err(io::Error::other("invalid fan table size"));
        }
        let mut lease = self.lease.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut old) = lease.take() {
            let _ = old.file.write_all(b"R");
        }
        let mut file = fs::OpenOptions::new().read(true).write(true).open(path)?;
        file.write_all(table)?;
        file.write_all(b"A")?;
        *lease = Some(FanLease { file });
        Ok(())
    }

    fn restore(&self) -> io::Result<()> {
        let mut lease = self.lease.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mut session) = lease.take() else {
            return Ok(());
        };
        let result = session.file.write_all(b"R");
        drop(session);
        result
    }

    // Returns false only when an active lease was lost and dropped.
    fn ping(&self) -> bool {
        let mut lease = self.lease.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = lease.as_mut() else {
            return true;
        };
        if session.file.write_all(b"P").is_ok() {
            return true;
        }
        *lease = None;
        false
    }
}

fn fan_auto_confirmed(status: &str) -> bool {
    let field = |name: &str| {
        status
            .split_whitespace()
            .any(|part| part == format!("{name}=false"))
    };
    field("split") && field("enabled")
}

fn answer(controller: Option<&Controller>, fans: &FanManager, request: &str) -> String {
    let Some(ec) = controller else {
        return "ERR unverified".into();
    };
    match request {
        "GPU_TEMP" => match ec.gpu_temperature() {
            Some(celsius) => format!("OK {celsius}"),
            None => "ERR unavailable".into(),
        },
        "COOLING" => match ec.cooling() {
            Ok(snapshot) => format!("OK {snapshot}"),
            Err(_) => "ERR unavailable".into(),
        },
        "FAN_CAPS" => match ec.fan_status() {
            Some(status) if ec.fan_writer_available() => {
                format!("OK {status} write=enabled reason=verifiedTransport")
            }
            Some(status) => format!("OK {status} write=disabled reason=fanWriteUnverified"),
            None => "ERR unavailable".into(),
        },
        "FAN_TABLE" => match ec.fan_table() {
            Some(table) => format!(
                "OK {}",
                table.iter().map(|b| format!("{b:02x}")).collect::<String>()
            ),
            None => "ERR unavailable".into(),
        },
        "FAN_AUTO" => {
            if fans.restore().is_err() {
                return "ERR fanRestoreFailed".into();
            }
            match ec.fan_status() {
                Some(status) if fan_auto_confirmed(&status) => "OK auto".into(),
                _ => "ERR fanRestoreFailed".into(),
            }
        }
        "GET" => match ec.read() {
            Ok(mode) => format!("OK {mode}"),
            Err(_) => "ERR unavailable".into(),
        },
        "CAPS" => match ec.read() {
            Ok(mode) => format!("OK {mode} {}", ec.choices().join(" ")),
            Err(_) => "ERR unavailable".into(),
        },
        _ if request.starts_with("FAN_APPLY ") => {
            let Some(json) = request.strip_prefix("FAN_APPLY ") else {
                return "ERR fanCurveInvalid".into();
            };
            if !ec.fan_writer_available() {
                return "ERR fanWriteUnverified".into();
            }
            match fan::encode(json) {
                Ok(table) => match fans.apply(&ec.fan_device_path(), &table) {
                    Ok(()) => "OK applied".into(),
                    Err(_) => "ERR fanWriteFailed".into(),
                },
                Err(reason) => format!("ERR {reason}"),
            }
        }
        _ => match request.strip_prefix("APPLY ") {
            Some(mode) if ec.apply(mode).is_ok() => format!("OK {mode}"),
            _ => "ERR failed".into(),
        },
    }
}

fn serve(
    mut stream: UnixStream,
    controller: Option<&Controller>,
    fans: &FanManager,
) -> io::Result<()> {
    let timeout = Some(Duration::from_millis(250));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    let mut line = String::new();
    BufReader::new((&stream).take(16 * 1024)).read_line(&mut line)?;
    if let Some(request) = line.strip_suffix('\n') {
        writeln!(stream, "{}", answer(controller, fans, request))?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let controller = Controller::detect(Path::new("/"));
    if std::env::args_os().nth(1).is_some() {
        if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--fan-status")) {
            return Err(io::Error::other("unknown command"));
        }
        let status = controller
            .as_ref()
            .and_then(Controller::fan_status)
            .ok_or_else(|| io::Error::other("fan status unavailable"))?;
        println!("{status}");
        return Ok(());
    }
    let socket = Path::new("/run/mechrevo/oem.sock");
    if socket.try_exists()? {
        fs::remove_file(socket)?;
    }
    let listener = UnixListener::bind(socket)?;
    fs::set_permissions(socket, fs::Permissions::from_mode(0o660))?;
    let fans = Arc::new(FanManager::new());
    let heartbeat = Arc::clone(&fans);
    std::thread::Builder::new()
        .name("fan-heartbeat".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(1000));
            if !heartbeat.ping() {
                eprintln!("fan lease lost: watchdog restored automatic cooling");
            }
        })?;
    // One bounded request at a time: GET cannot race an APPLY/readback pair.
    for connection in listener.incoming() {
        let _ = serve(connection?, controller.as_ref(), &fans);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::fan_auto_confirmed;

    #[test]
    fn auto_status_requires_both_flags_off() {
        assert!(fan_auto_confirmed(
            "mode=balanced universal=true split=false enabled=false"
        ));
        assert!(!fan_auto_confirmed(
            "mode=balanced universal=true split=true enabled=false"
        ));
        assert!(!fan_auto_confirmed(
            "mode=balanced universal=true split=false enabled=true"
        ));
    }
}
