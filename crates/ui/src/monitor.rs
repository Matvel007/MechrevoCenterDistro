use gtk::{gio, glib, prelude::*};
use mechrevo_linux::Monitor;
use std::{cell::Cell, rc::Rc};
use webkit2gtk::{WebView, WebViewExt};

pub(super) fn active_profile() -> Option<String> {
    super::profiles::Profiles::read().map(|p| p.active)
}

// Taking the sampler permits only one in-flight request. Neither disk access,
// driver queries nor D-Bus round trips run on GTK's event loop.
#[derive(Clone)]
pub struct Reader(Rc<Cell<Option<Monitor>>>);

impl Reader {
    pub fn new() -> Self {
        Self(Rc::new(Cell::new(Some(Monitor::default()))))
    }
    pub fn request(&self, window: &gtk::ApplicationWindow, view: &glib::WeakRef<WebView>) {
        let Some(mut sampler) = self.0.take() else {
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
        let slot = self.0.clone();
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
                data["hz"] = serde_json::json!(hz);
                data["panel"] = super::brightness::snapshot();
                (sampler, data)
            })
            .await;
            let (sampler, data) = result.unwrap_or_default();
            slot.set(Some(sampler));
            if let Some(view) = view.upgrade() {
                view.evaluate_javascript(
                    &format!("measure({data})"),
                    None,
                    None,
                    None::<&gio::Cancellable>,
                    |_| {},
                );
            }
        });
    }
}
