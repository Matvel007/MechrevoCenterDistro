use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    time::Duration,
};

fn request(command: &str) -> Result<String, &'static str> {
    let mut stream =
        UnixStream::connect("/run/mechrevo/oem.sock").map_err(|_| "oemModeUnavailable")?;
    let timeout = Some(Duration::from_secs(15));
    stream
        .set_read_timeout(timeout)
        .map_err(|_| "oemModeFailed")?;
    stream
        .set_write_timeout(timeout)
        .map_err(|_| "oemModeFailed")?;
    writeln!(stream, "{command}").map_err(|_| "oemModeFailed")?;
    let mut reply = String::new();
    BufReader::new(stream.take(128))
        .read_line(&mut reply)
        .map_err(|_| "oemModeFailed")?;
    match reply.strip_suffix('\n') {
        Some("ERR unverified") => Err("oemUnverified"),
        Some("ERR unavailable") => Err("oemReadFailed"),
        Some("ERR fanWriteUnverified") => Err("fanWriteUnverified"),
        Some("ERR fanCurveInvalid") => Err("fanCurveInvalid"),
        Some("ERR fanCurveVersion") => Err("fanCurveVersion"),
        Some("ERR fanCurveNeeds16Levels") => Err("fanCurveNeeds16Levels"),
        Some("ERR fanCurveRange") => Err("fanCurveRange"),
        Some("ERR fanWriteFailed") => Err("fanWriteFailed"),
        Some("ERR fanRestoreFailed") => Err("fanRestoreFailed"),
        Some(s) if s.starts_with("OK ") => Ok(s[3..].to_owned()),
        _ => Err("oemModeFailed"),
    }
}

fn known(mode: &str) -> bool {
    matches!(mode, "power-saver" | "balanced" | "performance")
}

pub fn gpu_temperature() -> Option<u8> {
    request("GPU_TEMP")
        .ok()?
        .parse()
        .ok()
        .filter(|v| (1..=150).contains(v))
}

pub fn read() -> Result<(String, Vec<String>), &'static str> {
    let reply = request("CAPS")?;
    let mut fields = reply.split_whitespace();
    let active = fields.next().filter(|m| known(m)).ok_or("oemReadFailed")?;
    let mut writable = Vec::new();
    for mode in fields {
        if !known(mode) || writable.iter().any(|m| m == mode) {
            return Err("oemReadFailed");
        }
        writable.push(mode.to_owned());
    }
    Ok((active.to_owned(), writable))
}

pub fn apply(target: &str) -> Result<(), &'static str> {
    if known(target) && request(&format!("APPLY {target}"))? == target {
        Ok(())
    } else {
        Err("oemModeFailed")
    }
}

pub fn pwm(mode: &str) -> Option<std::collections::BTreeMap<u8, f64>> {
    let reply = request("COOLING").ok()?;
    let mut fields = reply.split_whitespace();
    if fields.next()? != mode {
        return None;
    }
    let mut channels = std::collections::BTreeMap::new();
    for pair in fields {
        let (id, raw) = pair.split_once(':')?;
        let id = id.parse::<u8>().ok()?;
        let raw = raw.parse::<u8>().ok()?;
        if id == 0 || raw > 200 || channels.insert(id, f64::from(raw) / 2.).is_some() {
            return None;
        }
    }
    Some(channels)
}

pub fn fan_status() -> Option<String> {
    request("FAN_CAPS").ok()
}

pub fn apply_curve(json: &str) -> Result<(), &'static str> {
    let reply = request(&format!("FAN_APPLY {json}"))?;
    match reply.as_str() {
        "applied" => Ok(()),
        "fanWriteUnverified" => Err("fanWriteUnverified"),
        "fanCurveInvalid" => Err("fanCurveInvalid"),
        "fanCurveVersion" => Err("fanCurveVersion"),
        "fanCurveNeeds16Levels" => Err("fanCurveNeeds16Levels"),
        "fanCurveRange" => Err("fanCurveRange"),
        _ => Err("fanWriteFailed"),
    }
}

pub fn restore_fan_auto() -> Result<(), &'static str> {
    let reply = request("FAN_AUTO")?;
    if reply == "auto" {
        Ok(())
    } else {
        Err("fanRestoreFailed")
    }
}
