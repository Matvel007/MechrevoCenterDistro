use gtk::{gio, glib};
use std::{cell::Cell, path::PathBuf, rc::Rc};
use webkit2gtk::{WebView, WebViewExt};

pub(crate) fn find_program(name: &str) -> Option<PathBuf> {
    mechrevo_linux::find_program(name)
}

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

fn mux(action: &str) -> Result<(), &'static str> {
    if action == "restart" && !cfg!(test) {
        let (state, _) = mechrevo_linux::mux::probe().ok_or("muxRestartError")?;
        if state.active != state.requested
            && !state.failed
            && find_program("systemctl").is_some_and(|systemctl| {
                std::process::Command::new(systemctl)
                    .arg("reboot")
                    .status()
                    .is_ok_and(|s| s.success())
            })
        {
            return Ok(());
        }
        return Err("muxRestartError");
    }
    if !matches!(action, "hybrid" | "dgpu" | "cancel") || cfg!(test) {
        return Err("muxError");
    }
    let status = std::process::Command::new(find_program("pkexec").ok_or("denied")?)
        .args([
            "--disable-internal-agent",
            mechrevo_linux::mux::HELPER,
            action,
        ])
        .status()
        .map_err(|_| "denied")?;
    match status.code() {
        Some(0) => Ok(()),
        Some(126 | 127) => Err("denied"),
        _ => Err("muxError"),
    }
}

fn cpu_menu(request: &str) -> Result<(), &'static str> {
    use mechrevo_linux::mux::{probe, HELPER};
    let failed = "menuFailed";
    let before = request.parse::<bool>().map_err(|_| failed)?;
    let read = || probe().and_then(|(_, bytes)| mechrevo_linux::mux::cpu_menu(&bytes));
    if cfg!(test) || read() != Some(before) {
        return Err(failed);
    }
    let status = std::process::Command::new(find_program("pkexec").ok_or("denied")?)
        .args([
            "--disable-internal-agent",
            HELPER,
            if before { "menu-off" } else { "menu-on" },
        ])
        .status()
        .map_err(|_| "denied")?;
    match status.code() {
        Some(0) if read() == Some(!before) => Ok(()),
        Some(126 | 127) => Err("denied"),
        _ => Err(failed),
    }
}

fn charging(request: &str) -> Result<(), &'static str> {
    let request_id = super::logging::request_id();
    let (id, op, before, value): (&str, &str, &str, &str) = match serde_json::from_str(request) {
        Ok(value) => value,
        Err(_) => {
            super::logging::event(
                "charge_request_rejected",
                serde_json::json!({
                    "request_id": request_id,
                    "reason": "invalid_request",
                }),
            );
            return Err("chargeFailed");
        }
    };
    super::logging::event(
        "charge_started",
        serde_json::json!({
            "request_id": request_id,
            "device": id,
            "operation": op,
            "before": before,
            "requested": value,
        }),
    );
    let result = mechrevo_linux::set_charging(id, op, before, value);
    if result != Err("authorize") {
        super::logging::event(
            "charge_finished",
            serde_json::json!({
                "request_id": request_id,
                "backend": "direct",
                "outcome": result.as_ref().err().copied().unwrap_or("success"),
                "readback": result.is_ok().then_some(value),
            }),
        );
        return result;
    }
    super::logging::event(
        "charge_helper_started",
        serde_json::json!({
            "request_id": request_id,
            "helper": "pkexec",
        }),
    );
    let status = match find_program("pkexec").ok_or("denied").and_then(|pkexec| {
        std::process::Command::new(pkexec)
            .args([
                "--disable-internal-agent",
                mechrevo_linux::CHARGE_HELPER,
                id,
                op,
                before,
                value,
            ])
            .status()
            .map_err(|_| "denied")
    }) {
        Ok(status) => status,
        Err(reason) => {
            super::logging::event(
                "charge_finished",
                serde_json::json!({
                    "request_id": request_id,
                    "backend": "helper",
                    "outcome": reason,
                    "readback": null,
                }),
            );
            return Err(reason);
        }
    };
    let result = match status.code() {
        Some(0) => Ok(()),
        Some(2) => Err("chargeMismatch"),
        Some(126 | 127) => Err("denied"),
        _ => Err("chargeFailed"),
    };
    super::logging::event(
        "charge_finished",
        serde_json::json!({
            "request_id": request_id,
            "backend": "helper",
            "exit": status.code(),
            "outcome": result.as_ref().err().copied().unwrap_or("success"),
            "readback": result.is_ok().then_some(value),
        }),
    );
    result
}

fn turbo(request: &str) -> Result<(), &'static str> {
    let request_id = super::logging::request_id();
    let (before, target): (bool, bool) = match serde_json::from_str(request) {
        Ok(value) => value,
        Err(_) => {
            super::logging::event(
                "turbo_request_rejected",
                serde_json::json!({
                    "request_id": request_id,
                    "reason": "invalid_request",
                }),
            );
            return Err("turboFailed");
        }
    };
    super::logging::event(
        "turbo_started",
        serde_json::json!({
            "request_id": request_id,
            "before": before,
            "requested": target,
        }),
    );
    let result = mechrevo_linux::turbo::set(before, target);
    if result != Err("authorize") {
        super::logging::event(
            "turbo_finished",
            serde_json::json!({
                "request_id": request_id,
                "backend": "direct",
                "outcome": result.as_ref().err().copied().unwrap_or("success"),
                "readback": result.is_ok().then_some(target),
            }),
        );
        return result;
    }
    super::logging::event(
        "turbo_helper_started",
        serde_json::json!({
            "request_id": request_id,
            "helper": "pkexec",
        }),
    );
    let helper = mechrevo_linux::turbo::TURBO_HELPER;
    let status = match find_program("pkexec").ok_or("denied").and_then(|pkexec| {
        std::process::Command::new(pkexec)
            .args([
                "--disable-internal-agent",
                helper,
                if before { "true" } else { "false" },
                if target { "true" } else { "false" },
            ])
            .status()
            .map_err(|_| "denied")
    }) {
        Ok(status) => status,
        Err(reason) => {
            super::logging::event(
                "turbo_finished",
                serde_json::json!({
                    "request_id": request_id,
                    "backend": "helper",
                    "outcome": reason,
                    "readback": null,
                }),
            );
            return Err(reason);
        }
    };
    let result = match status.code() {
        Some(0) => Ok(()),
        Some(2) => Err("turboMismatch"),
        Some(3) => Err("turboChanged"),
        Some(126 | 127) => Err("denied"),
        _ => Err("turboFailed"),
    };
    super::logging::event(
        "turbo_finished",
        serde_json::json!({
            "request_id": request_id,
            "backend": "helper",
            "exit": status.code(),
            "outcome": result.as_ref().err().copied().unwrap_or("success"),
            "readback": result.is_ok().then_some(target),
        }),
    );
    result
}

pub fn change(view: &glib::WeakRef<WebView>, busy: Rc<Cell<bool>>, message: &str) {
    let Some((kind, value)) = message.split_once(':') else {
        return;
    };
    let (callback, success, failure, apply): (_, _, _, Apply) = match kind {
        "win" => ("winDone", "winApplied", "winFailed", super::oem::toggle_win),
        "fnLock" => ("quickDone", "fnApplied", "fnFailed", super::oem::toggle_fn),
        "cpuMenu" => ("quickDone", "menuApplied", "menuFailed", cpu_menu),
        "camera" => (
            "quickDone",
            "cameraApplied",
            "cameraFailed",
            super::quick::change_camera,
        ),
        "mic" => (
            "quickDone",
            "micApplied",
            "micFailed",
            super::quick::change_mic,
        ),
        "setup" => (
            "quickDone",
            "setupApplied",
            "setupFailed",
            super::quick::change_setup,
        ),
        "touchpad" => ("padDone", "padApplied", "padFailed", super::touchpad::apply),
        "keyboard" => (
            "keyboardDone",
            "keyboardApplied",
            "keyboardFailed",
            super::oem::set_keyboard,
        ),
        "mux" => (
            "muxDone",
            if value == "cancel" {
                "muxCancelled"
            } else {
                "muxSaved"
            },
            "muxError",
            mux,
        ),
        "charging" => ("chargeDone", "chargeChanged", "chargeFailed", charging),
        "turbo" => ("turboDone", "turboApplied", "turboFailed", turbo),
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
