//! On-demand DMI serial read through the polkit helper.
//!
//! The value is returned only to the WebView after an explicit click and is
//! never written to application logs, settings or diagnostic bundles.

use gtk::{gio, glib};
use mechrevo_linux::serial::{valid_serial, HELPER};
use std::sync::atomic::{AtomicBool, Ordering};
use webkit2gtk::{WebView, WebViewExt};

static READING: AtomicBool = AtomicBool::new(false);

fn read_serial() -> Result<String, &'static str> {
    let pkexec = super::control::find_program("pkexec").ok_or("denied")?;
    let output = std::process::Command::new(pkexec)
        .args(["--disable-internal-agent", HELPER])
        .output()
        .map_err(|_| "denied")?;
    match output.status.code() {
        Some(0) => {
            let stdout = String::from_utf8(output.stdout).map_err(|_| "serialFailed")?;
            valid_serial(&stdout).ok_or("serialFailed")
        }
        Some(126 | 127) => Err("denied"),
        Some(1) => Err("serialUnavailable"),
        Some(3) => Err("serialNotSet"),
        _ => Err("serialFailed"),
    }
}

pub(super) fn read(web: &glib::WeakRef<WebView>) {
    if READING.swap(true, Ordering::SeqCst) {
        return;
    }
    let request_id = super::logging::request_id();
    super::logging::event(
        "serial_read_started",
        serde_json::json!({"request_id": request_id}),
    );
    let web = web.clone();
    glib::MainContext::default().spawn_local(async move {
        let result = gio::spawn_blocking(read_serial)
            .await
            .unwrap_or(Err("serialFailed"));
        READING.store(false, Ordering::SeqCst);
        let outcome = result.as_ref().err().copied().unwrap_or("success");
        super::logging::event(
            "serial_read_finished",
            serde_json::json!({
                "request_id": request_id,
                "ok": result.is_ok(),
                "outcome": outcome,
            }),
        );
        let payload = match result {
            Ok(serial) => serde_json::json!({"ok": true, "serial": serial}),
            Err(reason) => serde_json::json!({"ok": false, "reason": reason}),
        };
        let script = serde_json::to_string(&payload)
            .map(|json| format!("serialDone({json})").replace('<', "\\u003c"))
            .unwrap_or_else(|_| "serialDone({ok:false,reason:'serialFailed'})".into());
        if let Some(view) = web.upgrade() {
            view.evaluate_javascript(&script, None, None, None::<&gio::Cancellable>, |_| {});
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_helper_output() {
        assert_eq!(valid_serial(" S/N 123\n"), Some("S/N 123".into()));
        assert!(valid_serial("line1\nline2").is_none());
        assert!(valid_serial("Default String").is_none());
    }
}
