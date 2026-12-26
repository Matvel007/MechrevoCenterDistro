mod aml;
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
    time::Duration,
};

fn answer(controller: Option<&Controller>, request: &str) -> String {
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
        "GET" => match ec.read() {
            Ok(mode) => format!("OK {mode}"),
            Err(_) => "ERR unavailable".into(),
        },
        "CAPS" => match ec.read() {
            Ok(mode) => format!("OK {mode} {}", ec.choices().join(" ")),
            Err(_) => "ERR unavailable".into(),
        },
        _ => match request.strip_prefix("APPLY ") {
            Some(mode) if ec.apply(mode).is_ok() => format!("OK {mode}"),
            _ => "ERR failed".into(),
        },
    }
}

fn serve(mut stream: UnixStream, controller: Option<&Controller>) -> io::Result<()> {
    let timeout = Some(Duration::from_millis(250));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    let mut line = String::new();
    BufReader::new((&stream).take(64)).read_line(&mut line)?;
    if let Some(request) = line.strip_suffix('\n') {
        writeln!(stream, "{}", answer(controller, request))?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let controller = Controller::detect(Path::new("/"));
    let socket = Path::new("/run/mechrevo/oem.sock");
    if socket.try_exists()? {
        fs::remove_file(socket)?;
    }
    let listener = UnixListener::bind(socket)?;
    fs::set_permissions(socket, fs::Permissions::from_mode(0o660))?;
    // One bounded request at a time: GET cannot race an APPLY/readback pair.
    for connection in listener.incoming() {
        let _ = serve(connection?, controller.as_ref());
    }
    Ok(())
}
