//! Single-purpose system helper. Recheck the battery and allowed values after
//! authorization. Never accept a filesystem path or a command from the caller.
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [id, op, before, value] = args.as_slice() else {
        return ExitCode::FAILURE;
    };
    match mechrevo_linux::set_charging(id, op, before, value) {
        Ok(()) => ExitCode::SUCCESS,
        Err("chargeMismatch") => ExitCode::from(2),
        Err(_) => ExitCode::FAILURE,
    }
}
