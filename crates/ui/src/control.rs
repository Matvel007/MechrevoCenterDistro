use gtk::{gio, glib};
use std::{cell::Cell, rc::Rc};
use webkit2gtk::{WebView, WebViewExt};

pub fn error(e: glib::Error, fallback: &'static str) -> &'static str {
    if e.matches(gio::IOErrorEnum::PermissionDenied)
        || e.message()
            .starts_with("GDBus.Error:org.freedesktop.DBus.Error.AccessDenied:")
        || e.message()
            .starts_with("GDBus.Error:org.freedesktop.DBus.Error.AuthFailed:")
    {
        "denied"
    } else {
        fallback
    }
}

// Each adapter validates against a fresh snapshot and verifies its own readback.
// Only fixed operation names and translation keys cross back to WebKit.
type Apply = fn(&str) -> Result<(), &'static str>;

fn charging(request: &str) -> Result<(), &'static str> {
    let (id, op, before, value): (&str, &str, &str, &str) =
        serde_json::from_str(request).map_err(|_| "chargeFailed")?;
    let result = mechrevo_linux::set_charging(id, op, before, value);
    if result != Err("authorize") {
        return result;
    }
    let status = std::process::Command::new("/usr/bin/pkexec")
        .args([
            "--disable-internal-agent",
            mechrevo_linux::CHARGE_HELPER,
            id,
            op,
            before,
            value,
        ])
        .status()
        .map_err(|_| "denied")?;
    match status.code() {
        Some(0) => Ok(()),
        Some(2) => Err("chargeMismatch"),
        Some(126 | 127) => Err("denied"),
        _ => Err("chargeFailed"),
    }
}

pub fn change(view: &glib::WeakRef<WebView>, busy: Rc<Cell<bool>>, message: &str) {
    let Some((kind, value)) = message.split_once(':') else {
        return;
    };
    let (callback, success, failure, apply): (_, _, _, Apply) = match kind {
        "charging" => ("chargeDone", "chargeChanged", "chargeFailed", charging),
        "profile" => (
            "profileDone",
            "profileChanged",
            "profileFailed",
            super::profiles::Profiles::apply,
        ),
        "oem" => (
            "oemModeDone",
            "oemModeChanged",
            "oemModeFailed",
            super::oem::apply,
        ),
        "brightness" => (
            "brightnessDone",
            "brightnessChanged",
            "brightnessFailed",
            super::brightness::apply,
        ),
        _ => return,
    };
    let view = view.clone();
    let value = value.to_owned();
    let blocked = busy.replace(true);
    glib::MainContext::default().spawn_local(async move {
        let key = if blocked {
            "controlBusy"
        } else {
            let result = gio::spawn_blocking(move || apply(&value))
                .await
                .unwrap_or(Err(failure));
            busy.set(false);
            result.err().unwrap_or(success)
        };
        if let Some(view) = view.upgrade() {
            view.evaluate_javascript(
                &format!("{callback}('{key}')"),
                None,
                None,
                None::<&gio::Cancellable>,
                |_| {},
            );
        }
    });
}
