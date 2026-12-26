use gtk::{gio, glib, prelude::*};
use mechrevo_linux::Monitor;
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    fs,
    rc::Rc,
};
use webkit2gtk::{WebView, WebViewExt};

pub(super) fn active_profile() -> Option<String> {
    super::profiles::Profiles::read().map(|p| p.active)
}

// Timers stop in the tray. Signals only invalidate the sample; sysfs remains
// the source of truth even when suspend and a power transition overlap.
pub fn watch_power(window: &gtk::ApplicationWindow, view: glib::WeakRef<WebView>) {
    let weak = window.downgrade();
    glib::MainContext::default().spawn_local(async move {
        let Ok(bus) = gio::bus_get_future(gio::BusType::System).await else {
            super::logging::event(
                "power_signal_error",
                serde_json::json!({"stage": "bus_connect"}),
            );
            return;
        };
        let Some(window) = weak.upgrade() else {
            return;
        };
        let mut subscriptions = Vec::new();
        for (service, path, interface, signal, arg) in [
            (
                "org.freedesktop.UPower",
                "/org/freedesktop/UPower",
                "org.freedesktop.DBus.Properties",
                "PropertiesChanged",
                Some("org.freedesktop.UPower"),
            ),
            (
                "org.freedesktop.login1",
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
                "PrepareForSleep",
                None,
            ),
        ] {
            let view = view.clone();
            subscriptions.push(bus.signal_subscribe(
                Some(service),
                Some(interface),
                Some(signal),
                Some(path),
                arg,
                gio::DBusSignalFlags::NONE,
                move |_, _, _, _, _, args| {
                    if arg.is_none() && args.get::<(bool,)>() != Some((false,)) {
                        return;
                    }
                    if let Some(view) = view.upgrade() {
                        let code = if arg.is_none() {
                            "send('sample:resume')"
                        } else {
                            "if (!document.hidden || prefs.autoProfiles) send('sample:power')"
                        };
                        view.evaluate_javascript(
                            code,
                            None,
                            None,
                            None::<&gio::Cancellable>,
                            |_| {},
                        );
                    }
                },
            ));
        }
        super::logging::event(
            "power_signals_ready",
            serde_json::json!({"count": subscriptions.len()}),
        );
        let ids = Cell::new(subscriptions);
        window.connect_destroy(move |_| {
            for id in ids.take() {
                bus.signal_unsubscribe(id);
            }
        });
    });
}

// Taking the sampler permits only one in-flight request. Neither disk access,
// driver queries nor D-Bus round trips run on GTK's event loop.
#[derive(Clone)]
pub struct Reader {
    sampler: Rc<Cell<Option<Monitor>>>,
    pending: Rc<Cell<Option<&'static str>>>,
    cache: Rc<RefCell<Option<Value>>>,
}

fn cache_identity(data: &Value) {
    let identity = serde_json::json!({
        "vendor": data.get("vendor").cloned().unwrap_or(Value::Null),
        "model": data.get("model").cloned().unwrap_or(Value::Null),
        "cpu": data.get("cpu").cloned().unwrap_or(Value::Null),
        "gpus": data.get("gpus").cloned().unwrap_or(Value::Null),
    });
    let path = crate::identity_cache();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let temporary = path.with_extension("tmp");
    if let Ok(bytes) = serde_json::to_vec(&identity) {
        if fs::write(&temporary, bytes).is_ok() {
            let _ = fs::rename(temporary, path);
        }
    }
}

impl Reader {
    pub fn new() -> Self {
        Self {
            sampler: Rc::new(Cell::new(Some(Monitor::default()))),
            pending: Rc::default(),
            cache: Rc::default(),
        }
    }

    pub fn diagnostic_snapshot(&self) -> Option<Value> {
        self.cache.borrow().clone()
    }
    pub fn request(
        &self,
        window: &gtk::ApplicationWindow,
        view: &glib::WeakRef<WebView>,
        message: &str,
    ) {
        if let (Some(snapshot), Some(view)) = (self.cache.borrow().clone(), view.upgrade()) {
            view.evaluate_javascript(
                &format!("measure({snapshot},false)"),
                None,
                None,
                None::<&gio::Cancellable>,
                |_| {},
            );
        }
        let full = self.cache.borrow().is_none();
        let quick = full || message == "sample:quick";
        let additional = full || message == "sample:additional";
        let resume = message == "sample:resume";
        let request_id = super::logging::request_id();
        super::logging::event(
            "monitor_request_start",
            serde_json::json!({"request_id": request_id, "kind": message, "full": full}),
        );
        let Some(mut sampler) = self.sampler.take() else {
            if resume {
                self.pending.set(Some("sample:resume"));
            } else if message == "sample:power" && self.pending.get().is_none() {
                self.pending.set(Some("sample:power"));
            }
            return;
        };
        let monitor = window
            .window()
            .and_then(|w| window.display().monitor_at_window(&w));
        let hz = monitor
            .map(|m| m.refresh_rate())
            .filter(|v| *v > 0)
            .map(|v| v as f64 / 1000.);
        let view = view.clone();
        let slot = self.sampler.clone();
        let pending = self.pending.clone();
        let cache = self.cache.clone();
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || {
                let mut snapshot = sampler.snapshot();
                if snapshot.pwm.is_none()
                    && !snapshot.gpus.is_empty()
                    && snapshot.gpus.iter().all(|g| g.temp.is_none())
                {
                    snapshot.controller_gpu_temp = super::oem::gpu_temperature().map(f64::from);
                }
                let mut data = serde_json::json!(snapshot);
                if let Some((state, bytes)) = mechrevo_linux::mux::probe() {
                    data["mux"] = serde_json::json!(state);
                    data["cpuMenu"] = serde_json::json!(mechrevo_linux::mux::cpu_menu(&bytes));
                }
                if let Some(p) = super::profiles::Profiles::read() {
                    data["profile"] = serde_json::json!(p.active);
                    data["profiles"] = serde_json::json!(p.choices);
                }
                match super::oem::read() {
                    Ok((mode, choices)) => {
                        if data["pwm"].is_null() {
                            data["pwm"] = serde_json::json!(super::oem::pwm(&mode));
                        }
                        data["oemMode"] = serde_json::json!(mode);
                        data["oemModes"] = serde_json::json!(choices);
                    }
                    Err(key) => data["oemError"] = serde_json::json!(key),
                }
                data["fanStatus"] = serde_json::json!(super::oem::fan_status());
                data["keyboard"] = serde_json::json!(super::oem::keyboard());
                data["hz"] = serde_json::json!(hz);
                data["panel"] = super::brightness::snapshot();
                if quick {
                    data["win"] = serde_json::json!(super::oem::key_lock(false));
                    data["fnLock"] = serde_json::json!(super::oem::key_lock(true));
                    data["camera"] = serde_json::json!(mechrevo_linux::camera::probe());
                    data["pad"] = super::touchpad::snapshot();
                    data["mic"] = serde_json::json!(super::quick::microphone());
                }
                if additional {
                    data["setup"] = serde_json::json!(super::quick::setup());
                }
                (sampler, data)
            })
            .await;
            let (sampler, data) = match result {
                Ok(value) => value,
                Err(_error) => {
                    super::logging::event(
                        "monitor_request_error",
                        serde_json::json!({"request_id": request_id, "kind": "worker_panic"}),
                    );
                    super::logging::event(
                        "monitor_worker_join_error",
                        serde_json::json!({"request_id": request_id, "kind": "worker_panic"}),
                    );
                    slot.set(Some(Monitor::default()));
                    return;
                }
            };
            super::logging::event(
                "monitor_request_finish",
                serde_json::json!({
                    "request_id": request_id,
                    "cpu": data.get("cpu").is_some(),
                    "gpus": data.get("gpus").and_then(Value::as_array).map_or(0, Vec::len),
                }),
            );
            slot.set(Some(sampler));
            let data = {
                let mut stored = cache.borrow_mut();
                if let Some(previous) = stored.as_mut() {
                    if let (Some(previous), Some(current)) =
                        (previous.as_object_mut(), data.as_object())
                    {
                        previous.extend(current.clone());
                    }
                } else {
                    *stored = Some(data.clone());
                }
                stored.as_ref().cloned().unwrap_or(data)
            };
            cache_identity(&data);
            if let Some(view) = view.upgrade() {
                let retry = pending
                    .take()
                    .map(|request| format!(";send('{request}')"))
                    .unwrap_or_default();
                view.evaluate_javascript(
                    &format!("measure({data},{resume}){retry}"),
                    None,
                    None,
                    None::<&gio::Cancellable>,
                    |_| {},
                );
            }
        });
    }
}
