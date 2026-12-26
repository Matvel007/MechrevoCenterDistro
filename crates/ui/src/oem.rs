use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    time::Duration,
};

fn request(command: &str) -> Result<String, &'static str> {
    let mut stream =
        UnixStream::connect("/run/mechrevo/oem.sock").map_err(|_| "oemModeUnavailable")?;
    let timeout = Some(Duration::from_secs(1));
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
        Some(s) if s.starts_with("OK ") => Ok(s[3..].to_owned()),
        _ => Err("oemModeFailed"),
    }
}

fn known(mode: &str) -> bool {
    matches!(mode, "power-saver" | "balanced" | "performance")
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
