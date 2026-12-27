use gtk::{gdk, glib, prelude::*};
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

fn preferences() -> Value {
    fs::read(glib::user_config_dir().join("MechrevoCenterDistro/ui.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn mode() -> Option<String> {
    let mut stream = UnixStream::connect("/run/mechrevo/oem.sock").ok()?;
    // OSD is a display-only observer. Keep a short bounded query so a
    // temporary busy OEM transaction cannot make the next key feel late.
    let timeout = Some(Duration::from_millis(60));
    stream.set_read_timeout(timeout).ok()?;
    stream.set_write_timeout(timeout).ok()?;
    stream.write_all(b"GET\n").ok()?;
    let mut line = String::new();
    BufReader::new(stream.take(64)).read_line(&mut line).ok()?;
    let name = line.strip_prefix("OK ")?.split_whitespace().next()?;
    matches!(name, "power-saver" | "balanced" | "performance" | "custom").then(|| name.to_owned())
}

fn title(prefs: &Value, mode: &str) -> String {
    let languages = glib::language_names();
    let lang = prefs["lang"]
        .as_str()
        .or_else(|| languages.first().map(|s| s.as_str()));
    let xml = match lang.unwrap_or_default().get(..2) {
        Some("ru") => include_str!("../../../locales/ru.xml"),
        Some("de") => include_str!("../../../locales/de.xml"),
        Some("es") => include_str!("../../../locales/es.xml"),
        Some("fr") => include_str!("../../../locales/fr.xml"),
        Some("zh") => include_str!("../../../locales/zh-CN.xml"),
        _ => include_str!("../../../locales/en.xml"),
    };
    let id = match mode {
        "custom" => "customMode",
        "power-saver" => "eco",
        "balanced" => "balanced",
        _ => "perf",
    };
    roxmltree::Document::parse(xml)
        .unwrap()
        .descendants()
        .find(|n| n.attribute("id") == Some(id))
        .unwrap()
        .text()
        .unwrap()
        .to_owned()
}

struct Overlay {
    window: gtk::Window,
    image: gtk::Image,
    label: gtk::Label,
    layer: bool,
    timer: Option<glib::SourceId>,
}

impl Overlay {
    fn new() -> Option<Self> {
        let display = gdk::Display::default()?;
        let layer = display.type_().name() == "GdkWaylandDisplay";
        if layer && !gtk_layer_shell::is_supported() {
            eprintln!("zwlr_layer_shell_v1 unavailable");
            return None;
        }
        let window = gtk::Window::new(if layer {
            gtk::WindowType::Toplevel
        } else {
            gtk::WindowType::Popup
        });
        if layer {
            // Assign the layer role before realization: never create an xdg_toplevel.
            window.init_layer_shell();
            window.set_namespace("mechrevo-osd");
            window.set_layer(Layer::Overlay);
            window.set_keyboard_mode(KeyboardMode::None);
            window.set_anchor(Edge::Bottom, true);
            window.set_exclusive_zone(-1);
        }
        window.set_decorated(false);
        window.set_accept_focus(false);
        window.set_resizable(false);
        window.set_default_size(390, 123);
        window.set_visual(display.default_screen().rgba_visual().as_ref());
        window.connect_realize(|w| {
            if let Some(surface) = w.window() {
                surface.set_pass_through(true);
            }
        });
        let css = gtk::CssProvider::new();
        css.load_from_data(b"window, decoration {background:#181d22; border:none; box-shadow:none;} label {color:#f3f6f8; font-size:27px; font-weight:600;}").unwrap();
        gtk::StyleContext::add_provider_for_screen(
            &display.default_screen(),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 18);
        row.set_halign(gtk::Align::Center);
        row.set_margin_start(24);
        row.set_margin_end(24);
        let image = gtk::Image::new();
        image.set_pixel_size(66);
        let label = gtk::Label::new(None);
        row.add(&image);
        row.add(&label);
        window.add(&row);
        Some(Self {
            window,
            image,
            label,
            layer,
            timer: None,
        })
    }

    fn show(&mut self, current: &str, prefs: &Value) {
        if let Some(timer) = self.timer.take() {
            if let Some(source) = glib::MainContext::default().find_source_by_id(&timer) {
                source.destroy();
            }
        }
        let window = &self.window;
        let display = window.display();
        let Some(monitor) = display.primary_monitor().or_else(|| display.monitor(0)) else {
            return;
        };
        let area = monitor.geometry();
        let bottom = area.height() / 7;
        let icon = if current == "custom" {
            "preferences-system-symbolic".into()
        } else {
            format!("mechrevo-mode-{current}")
        };
        self.image
            .set_from_icon_name(Some(&icon), gtk::IconSize::Dialog);
        self.label.set_text(&title(prefs, current));
        if self.layer {
            window.set_monitor(&monitor);
            window.set_layer_shell_margin(Edge::Bottom, bottom);
        } else {
            let width = window.preferred_width().1.max(390);
            window.move_(
                area.x() + (area.width() - width) / 2,
                area.y() + area.height() - bottom - 123,
            );
        }
        let animate = prefs["motion"] != false
            && window
                .settings()
                .is_none_or(|s| s.is_gtk_enable_animations());
        window.set_opacity(if animate { 0.0 } else { 1.0 });
        window.show_all();
        let start = Instant::now();
        let w = window.clone();
        self.timer = Some(glib::timeout_add_local(
            Duration::from_millis(16),
            move || {
                let t = start.elapsed().as_secs_f64();
                if t >= 1.3 {
                    w.hide();
                    return glib::ControlFlow::Break;
                }
                if animate {
                    let fade = (t / 0.14).min((1.3 - t) / 0.32).min(1.0);
                    w.set_opacity(1.0 - (1.0 - fade).powi(2));
                }
                glib::ControlFlow::Continue
            },
        ));
    }
}

fn main() {
    gdk::set_allowed_backends("wayland,x11");
    gtk::init().expect("GTK");
    let Some(mut overlay) = Overlay::new() else {
        return;
    };
    glib::MainContext::default().spawn_local(async move {
        let mut previous = None;
        loop {
            let current = gtk::gio::spawn_blocking(mode).await.unwrap_or_default();
            if let (Some(old), Some(new)) = (&previous, &current) {
                if old != new {
                    let prefs = preferences();
                    if prefs["osd"] != false {
                        overlay.show(new, &prefs);
                    }
                }
            }
            if current.is_some() {
                previous = current;
            }
            glib::timeout_future(Duration::from_millis(60)).await;
        }
    });
    gtk::main();
}

#[test]
#[ignore = "requires a graphical desktop"]
fn overlay_preview() {
    gtk::init().unwrap();
    let mut overlay = Overlay::new().unwrap();
    let prefs = serde_json::json!({"lang":"ru"});
    glib::MainContext::default().block_on(async {
        for mode in ["balanced", "performance"] {
            overlay.show(mode, &prefs);
            glib::timeout_future(Duration::from_millis(750)).await;
            assert!(overlay.window.is_mapped());
        }
        glib::timeout_future(Duration::from_millis(700)).await;
        assert!(!overlay.window.is_visible());
    });
}
