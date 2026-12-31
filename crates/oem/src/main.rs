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

const SOCKET: &str = "/run/mechrevo/oem.sock";

#[link(name = "systemd")]
extern "C" {
    fn sd_uid_get_seats(
        uid: u32,
        require_active: i32,
        seats: *mut *mut *mut std::ffi::c_char,
    ) -> i32;
}

fn local_client(stream: &UnixStream) -> bool {
    let Ok(peer) = rustix::net::sockopt::socket_peercred(stream) else {
        return false;
    };
    let uid = peer.uid.as_raw();
    // SO_PEERCRED is supplied by the kernel. A NULL output requests only
    // the count of active local seats; errors and remote-only users fail closed.
    uid == 0 || unsafe { sd_uid_get_seats(uid, 1, std::ptr::null_mut()) > 0 }
}

struct SocketGuard {
    path: &'static Path,
}

impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.path);
    }
}

struct FanLease {
    file: fs::File,
    boost_only: bool,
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

    fn apply(&self, ec: &Controller, table: &[u8], keys: Option<fs::File>) -> io::Result<()> {
        if table.len() != 0x60 {
            return Err(io::Error::other("invalid fan table size"));
        }
        let mut lease = self.lease.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut old) = lease.take() {
            old.file.write_all(b"R")?;
        }
        let mut file = match keys {
            Some(file) => file,
            None => fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(ec.fan_device_path())?,
        };
        file.write_all(table)?;
        file.write_all(b"A")?;
        // Verify before publishing the lease to the heartbeat thread.
        if ec.custom() != Some(true) {
            return Err(io::Error::other("custom mode not confirmed"));
        }
        *lease = Some(FanLease {
            file,
            boost_only: false,
        });
        Ok(())
    }

    fn boost(&self, ec: &Controller, keys: Option<&mut fs::File>, on: bool) -> io::Result<()> {
        let before = ec
            .boost()
            .ok_or_else(|| io::Error::other("boost unavailable"))?;
        if before == on {
            return if !on || ec.full_pwm() {
                Ok(())
            } else {
                Err(io::Error::other("PWM below maximum"))
            };
        }
        let mut lease = self.lease.lock().unwrap_or_else(|e| e.into_inner());
        let standalone = keys.is_none() && lease.is_none();
        if standalone {
            if !on {
                return Err(io::Error::other("boost owned externally"));
            }
            *lease = Some(FanLease {
                file: fs::OpenOptions::new()
                    .write(true)
                    .open(ec.fan_device_path())?,
                boost_only: true,
            });
        }
        let file = match keys {
            Some(file) => {
                file.write_all(b"K")?;
                file
            }
            None => &mut lease.as_mut().unwrap().file,
        };
        let result = (|| {
            file.write_all(if on { b"B" } else { b"b" })?;
            for _ in 0..15 {
                if ec.boost() == Some(on) && (!on || ec.full_pwm()) {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(io::Error::other("boost readback mismatch"))
        })();
        if result.is_err() && on {
            let _ = file.write_all(b"b");
        }
        if (!on || result.is_err()) && lease.as_ref().is_some_and(|s| s.boost_only) {
            *lease = None;
        }
        result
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

// A key-only lease redirects the button to WMI without enabling fan tables.
// Only an explicitly applied table can join the cycle.
#[derive(Default)]
struct ButtonCycle {
    table: Option<Vec<u8>>,
    sequence: u32,
    keys: Option<fs::File>,
    renewed: Option<std::time::Instant>,
}

const PROFILE: &str = "/var/lib/mechrevo/applied-v1.json";
const KEYBOARD_PROFILE: &str = "/var/lib/mechrevo/keyboard-v1";

fn save_applied(path: &Path, json: &str) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(json.as_bytes())?;
    file.sync_all()?;
    fs::rename(tmp, path)?;
    fs::File::open(path.parent().unwrap())?.sync_all()
}

fn keyboard_token_valid(token: &str) -> bool {
    if token.len() != 10 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    let byte = |at: usize| u8::from_str_radix(&token[at..at + 2], 16).ok();
    matches!(
        (
            byte(0),
            byte(2),
            byte(4),
            byte(6),
            byte(8),
        ),
        (Some(r), Some(g), Some(b), Some(level), Some(fade))
            if r <= 50 && g <= 50 && b <= 50 && level <= 4 && fade <= 1
    )
}

fn valid_boot_id(boot_id: &str) -> bool {
    boot_id.len() == 36
        && boot_id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
        && boot_id.bytes().filter(|b| *b == b'-').count() == 4
}

fn current_boot_id() -> Option<String> {
    let id = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    let id = id.trim().to_owned();
    valid_boot_id(&id).then_some(id)
}

fn save_keyboard(path: &Path, boot_id: &str, token: &str) -> io::Result<()> {
    if !valid_boot_id(boot_id) || !keyboard_token_valid(token) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid keyboard profile",
        ));
    }
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    writeln!(file, "{boot_id} {token}")?;
    file.sync_all()?;
    fs::rename(tmp, path)?;
    fs::File::open(path.parent().unwrap())?.sync_all()
}

fn load_keyboard(path: &Path) -> Option<(String, String)> {
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(128)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() > 96 {
        return None;
    }
    let mut fields = text.split_whitespace();
    let boot_id = fields.next()?.to_owned();
    let token = fields.next()?.to_owned();
    if fields.next().is_some() || !valid_boot_id(&boot_id) || !keyboard_token_valid(&token) {
        return None;
    }
    Some((boot_id, token))
}

fn restore_keyboard(ec: &Controller, path: &Path, boot_id: &str) {
    let Some((saved_boot, token)) = load_keyboard(path) else {
        return;
    };
    if saved_boot == boot_id {
        return;
    }
    let Some(current) = ec.keyboard(None) else {
        return;
    };
    let Some((current_token, access)) = current.split_once(' ') else {
        return;
    };
    if access != "1" || !keyboard_token_valid(current_token) {
        eprintln!("keyboard lighting restore skipped: write unavailable");
        return;
    }
    if current_token != token {
        let pair = format!("{current_token}{token}");
        let Some(reply) = ec.keyboard(Some(&pair)) else {
            eprintln!("keyboard lighting restore failed");
            return;
        };
        if reply.split_whitespace().next() != Some(token.as_str()) {
            eprintln!("keyboard lighting restore readback mismatch");
            return;
        }
    }
    if let Err(err) = save_keyboard(path, boot_id, &token) {
        eprintln!("cannot update keyboard lighting profile: {err}");
    } else {
        eprintln!("restored keyboard lighting after boot");
    }
}

fn load_applied(path: &Path) -> Option<[u8; 96]> {
    let mut json = String::new();
    fs::File::open(path)
        .ok()?
        .take(16385)
        .read_to_string(&mut json)
        .ok()?;
    if json.len() > 16384 {
        return None;
    }
    fan::encode(&json).ok()
}

fn next_mode(mode: &str) -> Option<&'static str> {
    match mode {
        "balanced" => Some("performance"),
        "performance" => Some("power-saver"),
        "power-saver" => Some("custom"),
        "custom" => Some("balanced"),
        _ => None,
    }
}

impl ButtonCycle {
    fn startup(ec: &Controller) -> Option<Self> {
        let table = load_applied(Path::new(PROFILE))?;
        let status = ec.fan_status()?;
        if !fan_auto_confirmed(&status)
            || !status.contains("universal=true")
            || !status.contains("v3=true")
            || ec.choices().len() != 3
            || ec.custom() != Some(false)
        {
            return None;
        }
        let mut cycle = Self::default();
        cycle.remember(ec, &table);
        cycle.table.as_ref()?;
        // Never start manual cooling just because the service restarted.
        cycle.arm(ec).ok()?;
        eprintln!("restored custom button profile; cooling remains automatic");
        Some(cycle)
    }

    fn remember(&mut self, ec: &Controller, table: &[u8]) {
        *self = Self::default();
        if let Some(sequence) = ec.mode_keys() {
            self.sequence = sequence;
            self.table = Some(table.to_vec());
        }
    }

    fn tick(&mut self, ec: &Controller, fans: &FanManager) -> io::Result<()> {
        let Some(table) = self.table.as_ref() else {
            return Ok(());
        };
        // P can observe B0 and finish restoring the table while we wait for
        // the lease lock. Sample the event AFTER that wait, never before it.
        let manual = self.keys.is_none();
        let lease_present = manual
            && fans
                .lease
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some();
        let counter = ec
            .mode_keys()
            .ok_or_else(|| io::Error::other("mode key disconnected"))?;
        let pressed = counter != self.sequence;
        if pressed {
            if counter.wrapping_sub(self.sequence) > 4 {
                return Err(io::Error::other("mode key counter reset or overflow"));
            }
            self.sequence = self.sequence.wrapping_add(1);
        }
        if manual {
            if !pressed {
                if !lease_present {
                    // The firmware may also exit custom independently. Never
                    // reapply a table here; recover only the button listener.
                    eprintln!("manual cooling ended; restoring key-only lease");
                    return self.arm(ec);
                }
                return Ok(());
            }
            fans.restore()?;
            let target = next_mode("custom").unwrap();
            ec.apply(target)?;
            eprintln!("mode key {}: custom -> {target}", self.sequence);
        } else if pressed {
            let old = ec.read()?;
            let target = next_mode(old).ok_or_else(|| io::Error::other("unknown mode"))?;
            if target == "custom" {
                if let Err(err) = fans.apply(ec, table, self.keys.take()) {
                    eprintln!(
                        "mode key {}: custom failed: {err}; rearming button",
                        self.sequence
                    );
                    self.sequence = counter;
                    return self.arm(ec);
                }
                eprintln!("mode key {}: {old} -> custom", self.sequence);
                return Ok(());
            }
            self.keys = None;
            ec.apply(target)?;
            eprintln!("mode key {}: {old} -> {target}", self.sequence);
        }
        self.arm(ec)
    }

    fn arm(&mut self, ec: &Controller) -> io::Result<()> {
        if self.table.is_none() {
            return Ok(());
        }
        if self.keys.is_none() {
            if ec.mode_keys().is_none() || ec.custom() != Some(false) {
                return Err(io::Error::other("button or stock mode unavailable"));
            }
            self.keys = Some(
                fs::OpenOptions::new()
                    .write(true)
                    .open(ec.fan_device_path())?,
            );
        } else if self
            .renewed
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return Ok(());
        }
        self.keys.as_mut().unwrap().write_all(b"K")?;
        self.renewed = Some(std::time::Instant::now());
        Ok(())
    }
}

fn answer(
    controller: Option<&Controller>,
    fans: &FanManager,
    cycle: &mut ButtonCycle,
    request: &str,
) -> String {
    let Some(ec) = controller else {
        return "ERR unverified".into();
    };
    match request {
        "WIN_LOCK" | "WIN_LOCK 0" | "WIN_LOCK 1" | "FN_LOCK" | "FN_LOCK 0" | "FN_LOCK 1" => ec
            .key_lock(
                request.starts_with("FN_"),
                request.split_once(' ').map(|(_, v)| v),
            )
            .map_or_else(|| "ERR unavailable".into(), |s| format!("OK {s}")),
        "KEYBOARD" => ec
            .keyboard(None)
            .map_or_else(|| "ERR unavailable".into(), |s| format!("OK {s}")),
        s if s.starts_with("KEYBOARD ") => match ec.keyboard(s.strip_prefix("KEYBOARD ")) {
            Some(reply) => {
                if let (Some(token), Some(boot_id)) =
                    (reply.split_whitespace().next(), current_boot_id())
                {
                    if let Err(err) = save_keyboard(Path::new(KEYBOARD_PROFILE), &boot_id, token) {
                        eprintln!("cannot save keyboard lighting profile: {err}");
                    }
                }
                format!("OK {reply}")
            }
            None => "ERR unavailable".into(),
        },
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
                let custom = if ec.custom() == Some(true) {
                    " custom=true"
                } else {
                    ""
                };
                let boost = match ec.boost() {
                    Some(true) => " boost=on",
                    Some(false)
                        if status.contains("universal=true") && status.contains("v3=true") =>
                    {
                        " boost=off"
                    }
                    _ => "",
                };
                format!("OK {status}{custom}{boost} write=enabled reason=verifiedTransport")
            }
            Some(status) => format!("OK {status} write=disabled reason=fanWriteUnverified"),
            None => "ERR unavailable".into(),
        },
        "FAN_BOOST ON" | "FAN_BOOST OFF" => {
            let on = request.ends_with(" ON");
            if on
                && !ec
                    .fan_status()
                    .is_some_and(|s| s.contains("universal=true") && s.contains("v3=true"))
            {
                return "ERR fanWriteUnverified".into();
            }
            match fans.boost(ec, cycle.keys.as_mut(), on) {
                Ok(()) if on => "OK on".into(),
                Ok(()) => "OK off".into(),
                Err(err) => {
                    eprintln!("fan boost: {err}");
                    "ERR boostFailed".into()
                }
            }
        }
        "FAN_TABLE" => match ec.fan_table() {
            Some(table) => format!(
                "OK {}",
                table.iter().map(|b| format!("{b:02x}")).collect::<String>()
            ),
            None => "ERR unavailable".into(),
        },
        "FAN_AUTO" => {
            if cycle.keys.is_some()
                && ec.boost() == Some(true)
                && fans.boost(ec, cycle.keys.as_mut(), false).is_err()
            {
                return "ERR fanRestoreFailed".into();
            }
            if fans.restore().is_err() {
                return "ERR fanRestoreFailed".into();
            }
            match ec.fan_status() {
                Some(status) if fan_auto_confirmed(&status) && ec.custom() != Some(true) => {
                    if cycle.arm(ec).is_err() {
                        *cycle = ButtonCycle::default();
                    }
                    "OK auto".into()
                }
                _ => "ERR fanRestoreFailed".into(),
            }
        }
        "GET" => match ec.read() {
            Ok(_) if ec.custom() == Some(true) => "OK custom".into(),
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
                Ok(table) => match fans.apply(ec, &table, cycle.keys.take()) {
                    Ok(()) => {
                        cycle.remember(ec, &table);
                        if let Err(err) = save_applied(Path::new(PROFILE), json) {
                            eprintln!("cannot save applied profile: {err}");
                            return "OK applied-session-only".into();
                        }
                        "OK applied".into()
                    }
                    Err(_) => "ERR fanWriteFailed".into(),
                },
                Err(reason) => format!("ERR {reason}"),
            }
        }
        _ => match request.strip_prefix("APPLY ") {
            Some(mode) if ec.choices().contains(&mode) => {
                cycle.keys = None;
                if fans.restore().is_err() || ec.apply(mode).is_err() {
                    *cycle = ButtonCycle::default();
                    return "ERR failed".into();
                }
                if cycle.arm(ec).is_err() {
                    *cycle = ButtonCycle::default();
                }
                format!("OK {mode}")
            }
            _ => "ERR failed".into(),
        },
    }
}

fn serve(
    mut stream: UnixStream,
    controller: Option<&Controller>,
    fans: &FanManager,
    cycle: &mut ButtonCycle,
) -> io::Result<()> {
    let timeout = Some(Duration::from_millis(250));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    let mut line = String::new();
    BufReader::new((&stream).take(16 * 1024)).read_line(&mut line)?;
    if let Some(request) = line.strip_suffix('\n') {
        writeln!(stream, "{}", answer(controller, fans, cycle, request))?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let controller = Controller::detect(Path::new("/"));
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--prepare-driver")) {
        return controller
            .ok_or_else(|| io::Error::other("unsupported INOU firmware"))?
            .prepare_driver();
    }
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
    let socket = Path::new(SOCKET);
    if socket.try_exists()? {
        // Never remove a live daemon's endpoint. A stale socket is safe to
        // reclaim only after connect(2) proves that no listener owns it.
        match UnixStream::connect(socket) {
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "OEM daemon is already running",
                ))
            }
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::ConnectionRefused
                        | io::ErrorKind::NotFound
                        | io::ErrorKind::BrokenPipe
                ) =>
            {
                fs::remove_file(socket)?;
            }
            Err(err) => return Err(err),
        }
    }
    let listener = UnixListener::bind(socket)?;
    // Clients need connect permission, but only active local users may send requests.
    fs::set_permissions(socket, fs::Permissions::from_mode(0o666))?;
    let _socket_guard = SocketGuard { path: socket };
    let fans = Arc::new(FanManager::new());
    let heartbeat = Arc::clone(&fans);
    std::thread::Builder::new()
        .name("fan-heartbeat".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(1000));
            if !heartbeat.ping() {
                eprintln!("manual cooling lease ended during heartbeat");
            }
        })?;
    if let (Some(ec), Some(boot_id)) = (controller.as_ref(), current_boot_id()) {
        restore_keyboard(ec, Path::new(KEYBOARD_PROFILE), &boot_id);
    }
    // One bounded request at a time: GET cannot race an APPLY/readback pair.
    let mut cycle = controller
        .as_ref()
        .and_then(ButtonCycle::startup)
        .unwrap_or_default();
    loop {
        if let Err(err) = controller
            .as_ref()
            .map_or(Ok(()), |ec| cycle.tick(ec, &fans))
        {
            eprintln!("mode button interrupted: {err}");
            cycle = ButtonCycle::default();
            if let Some(ec) = controller.as_ref() {
                cycle = ButtonCycle::startup(ec).unwrap_or_default();
            }
        }
        listener.set_nonblocking(cycle.table.is_some())?;
        match listener.accept() {
            Ok((connection, _)) => {
                if !local_client(&connection) {
                    continue;
                }
                let _ = serve(connection, controller.as_ref(), &fans, &mut cycle);
            }
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(err) => return Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        fan_auto_confirmed, keyboard_token_valid, load_keyboard, save_keyboard, valid_boot_id,
    };

    #[test]
    fn button_visits_each_mode_once() {
        let mut mode = "balanced";
        let mut seen = std::collections::HashSet::new();
        for _ in 0..4 {
            assert!(seen.insert(mode));
            mode = super::next_mode(mode).unwrap();
        }
        assert!(seen.contains("custom"));
        assert_eq!(mode, "balanced");
        assert_eq!(super::next_mode("unknown"), None);
    }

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

    #[test]
    fn keyboard_profile_is_validated_and_atomic() {
        const BOOT: &str = "12345678-1234-1234-1234-123456789abc";
        const NEXT: &str = "abcdefab-abcd-abcd-abcd-abcdefabcdef";
        assert!(valid_boot_id(BOOT));
        assert!(keyboard_token_valid("0032320301"));
        assert!(keyboard_token_valid("0000000301"));
        for invalid in [
            "003232030",
            "00323203011",
            "zz32320301",
            "3333330301",
            "0032320501",
            "0032320302",
        ] {
            assert!(!keyboard_token_valid(invalid), "{invalid}");
        }
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("keyboard-v1");
        assert!(load_keyboard(&path).is_none());
        assert!(save_keyboard(&path, BOOT, "3333330301").is_err());
        assert!(save_keyboard(&path, "bad", "0032320301").is_err());
        save_keyboard(&path, BOOT, "0032320301").unwrap();
        assert_eq!(
            load_keyboard(&path),
            Some((BOOT.into(), "0032320301".into()))
        );
        save_keyboard(&path, NEXT, "0032320301").unwrap();
        assert_eq!(
            load_keyboard(&path),
            Some((NEXT.into(), "0032320301".into()))
        );
        std::fs::write(&path, format!("{BOOT} 0032320301 extra\n")).unwrap();
        assert!(load_keyboard(&path).is_none());
    }
}
