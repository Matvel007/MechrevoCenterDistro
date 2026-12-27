//! Single-purpose root helper for changing the CPU turbo boost state.
//! It accepts only the expected previous and requested boolean states.
use std::process::ExitCode;

fn parse(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [before, target] = args.as_slice() else {
        return ExitCode::from(4);
    };
    let (Some(before), Some(target)) = (parse(before), parse(target)) else {
        return ExitCode::from(4);
    };
    match mechrevo_linux::turbo::set(before, target) {
        Ok(()) => ExitCode::SUCCESS,
        Err("turboMismatch") => ExitCode::from(2),
        Err("turboChanged") => ExitCode::from(3),
        Err(_) => ExitCode::from(1),
    }
}
