//! Single-purpose system helper for the on-demand serial number action.
//! It accepts no arguments and writes only the serial to stdout on success.
use mechrevo_linux::serial::{read_product_serial, SerialError, PRODUCT_SERIAL};
use std::{io::Write, path::Path, process::ExitCode};

fn main() -> ExitCode {
    if std::env::args_os().len() != 1 {
        return ExitCode::from(2);
    }
    match read_product_serial(Path::new(PRODUCT_SERIAL)) {
        Ok(serial) => match writeln!(std::io::stdout().lock(), "{serial}") {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        },
        Err(SerialError::Unreadable) => ExitCode::from(1),
        Err(SerialError::NotSet) => ExitCode::from(3),
    }
}
