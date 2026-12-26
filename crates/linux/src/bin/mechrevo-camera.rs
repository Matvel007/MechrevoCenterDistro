use mechrevo_linux::camera::{probe, DRIVER, RECORD};
use std::{fs, io, path::Path, process::ExitCode};

fn change(token: &str, before: bool) -> io::Result<()> {
    let lock = fs::File::open(DRIVER)?;
    lock.try_lock()?;
    let current = probe()
        .filter(|c| c.token == token && c.enabled == before)
        .ok_or_else(|| io::Error::other("stale camera"))?;
    let bind = |enable: bool| {
        fs::write(
            Path::new(DRIVER).join(if enable { "bind" } else { "unbind" }),
            &current.interface,
        )
    };
    let verified =
        |enabled: bool| probe().is_some_and(|c| c.token == token && c.enabled == enabled);
    // Keep ownership across application restarts, but never across boots.
    if before {
        fs::write(RECORD, token)?;
    }
    let result = bind(!before);
    if result.is_ok() && verified(!before) {
        if !before {
            let _ = fs::remove_file(RECORD);
        }
        return Ok(());
    }
    if verified(!before) {
        bind(before)?;
    }
    if before && verified(true) {
        let _ = fs::remove_file(RECORD);
    }
    Err(io::Error::other("camera state not confirmed"))
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [arg] if arg == "status" => match probe() {
            Some(c) => {
                println!("{} {}", c.token, c.enabled);
                ExitCode::SUCCESS
            }
            None => ExitCode::FAILURE,
        },
        [token, before] if before.parse().is_ok_and(|v| change(token, v).is_ok()) => {
            ExitCode::SUCCESS
        }
        _ => ExitCode::FAILURE,
    }
}
