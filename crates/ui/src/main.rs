use gtk::{gdk, gio, glib, prelude::*};
use std::{cell::Cell, fs, path::PathBuf, rc::Rc};
use webkit2gtk::{
    NavigationPolicyDecision, NavigationPolicyDecisionExt, PolicyDecisionExt, URIRequestExt,
    UserContentManager, UserContentManagerExt, WebView, WebViewExt,
};

const ID: &str = "io.github.Matvel007.MechrevoCenterDistro";
const NAME: &str = "MechrevoCenterDistro";
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn preferences() -> PathBuf {
    let folder = if cfg!(test) {
        format!("{NAME}-test-{}", std::process::id())
    } else {
        NAME.to_owned()
    };
    glib::user_config_dir().join(folder).join("ui.json")
}

fn settings() -> serde_json::Value {
    fs::read(preferences())
        .ok()
        .and_then(|v| serde_json::from_slice::<serde_json::Value>(&v).ok())
        .unwrap_or_default()
}

fn document() -> String {
    let settings = settings();
    let data = serde_json::json!({
        "version": VERSION.replace("-beta.1"," b"),
        "prefs": settings,
        "curves": curves::initial(),
        "templates": curves::templates(),
        "locale": glib::language_names().first().map(|s|s.as_str()),
        "motion": gtk::Settings::default().is_none_or(|s|s.is_gtk_enable_animations()),
        "backend":gdk::Display::default().map(|d|d.type_().name()),
        "xml": {
            "ru":include_str!("../../../locales/ru.xml"),
            "en":include_str!("../../../locales/en.xml"),
            "zh-CN":include_str!("../../../locales/zh-CN.xml")
        },
        "art": {
            "laptop":include_str!("../../../assets/laptop.svg"),
            "track":include_str!("../../../assets/apex-track.svg"),
            "keyboard":include_str!("../../../assets/keyboard.svg"),
            "light":include_str!("../../../assets/icon-lighting.svg"),
            "system":include_str!("../../../assets/icon-system.svg"),
            "fan":include_str!("../../../assets/icon-cooling.svg"),
            "github":include_str!("../../../assets/github.svg")
        }
    });
    format!(
        r#"<!doctype html><meta charset="utf-8">
        <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:">
        <style>{}</style><body><header></header><main></main><footer class="stats" data-live="telemetry"></footer><output role="status"></output>
        <script>const app={};</script><script>{}</script><script>{}</script><script>{}</script>"#,
        include_str!("apex.css"),
        data.to_string().replace('<', "\\u003c"),
        concat!(include_str!("demo.js"), "\n", include_str!("curves.js")),
        include_str!("monitor.js"),
        include_str!("app.js")
    )
}

fn save(value: &str) -> std::io::Result<()> {
    let path = preferences();
    fs::create_dir_all(path.parent().unwrap())?;
    let temp = path.with_extension("tmp");
    fs::write(&temp, value)?;
    fs::rename(temp, path)
}

fn export_report(parent: &gtk::ApplicationWindow, web: &glib::WeakRef<WebView>, report: String) {
    let dialog = gtk::FileChooserNative::new(
        Some(NAME),
        Some(parent),
        gtk::FileChooserAction::Save,
        None,
        None,
    );
    dialog.set_current_name("mechrevo-report.txt");
    dialog.set_do_overwrite_confirmation(true);
    dialog.set_modal(true);
    let web = web.clone();
    glib::MainContext::default().spawn_local(async move {
        if dialog.run_future().await != gtk::ResponseType::Accept {
            return;
        }
        let path = dialog.filename();
        let ok = gio::spawn_blocking(move || {
            path.is_some_and(|p| glib::file_set_contents(p, report.as_bytes()).is_ok())
        })
        .await
        .unwrap_or(false);
        if let Some(view) = web.upgrade() {
            let script = if ok {
                "notify('reportSaved')"
            } else {
                "notify('reportError')"
            };
            view.evaluate_javascript(script, None, None, None::<&gio::Cancellable>, |_| {});
        }
    });
}

fn activate(app: &gtk::Application) {
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }
    create_window(app);
}

fn create_window(app: &gtk::Application) -> (gtk::ApplicationWindow, WebView) {
    gtk::Window::set_default_icon_name(ID);
    let window = gtk::ApplicationWindow::new(app);
    window.set_title(NAME);
    window.set_default_size(1280, 810);
    window.set_size_request(640, 480);
    window.set_titlebar(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
    let manager = UserContentManager::new();
    let view = WebView::with_user_content_manager(&manager);
    // The local document is the only client of the native message bridge.
    view.connect_decide_policy(|_, decision, _| {
        let Some(nav) = decision.downcast_ref::<NavigationPolicyDecision>() else {
            return false;
        };
        let uri = nav
            .navigation_action()
            .and_then(|a| a.request())
            .and_then(|r| r.uri());
        if uri.as_deref() == Some("about:blank") {
            return false;
        }
        decision.ignore();
        true
    });
    let region = Rc::new(Cell::new([0.0; 3]));
    let drag = region.clone();
    let host = window.downgrade();
    view.connect_button_press_event(move |_, event| {
        let [left, right, bottom] = drag.get();
        let (x, y) = event.position();
        if event.button() == 1 && y < bottom && (left..right).contains(&x) {
            if let Some(window) = host.upgrade() {
                if event.event_type() == gdk::EventType::DoubleButtonPress {
                    toggle_maximized(&window);
                } else {
                    let (x, y) = event.root();
                    window.begin_move_drag(1, x as i32, y as i32, event.time());
                }
                return glib::Propagation::Stop;
            }
        }
        glib::Propagation::Proceed
    });
    let weak = window.downgrade();
    let web = view.downgrade();
    let reader = monitor::Reader::new();
    let changing = Rc::new(Cell::new(false));
    let rates = rates::Rates::default();
    let cancel = rates.clone();
    window.connect_destroy(move |_| cancel.finish(false));
    let desktop = desktop::Desktop::attach(&window, web.clone());
    let desktop_state = desktop.clone();
    manager.connect_script_message_received(Some("ui"), move |_, result| {
        let (Some(w), Some(value)) = (weak.upgrade(), result.js_value()) else {
            return;
        };
        let message = value.to_string();
        match message.as_str() {
            "sample" => reader.request(&w, &web),
            "openCurve" => curves::open(&w, &web),
            "restoreCurve" => curves::restore(&web),
            "rates" => rates.query(web.clone()),
            "rateKeep" => rates.finish(true),
            "rateCancel" => rates.finish(false),
            "close" => w.close(),
            "min" => w.iconify(),
            "max" => toggle_maximized(&w),
            "github" => {
                let _ = gio::AppInfo::launch_default_for_uri(
                    "https://github.com/Matvel007/MechrevoCenterDistro",
                    None::<&gio::AppLaunchContext>,
                );
            }
            _ => {
                if let Some(json) = message.strip_prefix("saveCurve:") {
                    curves::save(&web, json);
                } else if let Some(json) = message.strip_prefix("applyCurve:") {
                    curves::apply(&web, json);
                } else if let Some(request) = message.strip_prefix("desktop:") {
                    desktop_state.request(&w, web.clone(), request);
                } else if let Some(request) = message.strip_prefix("rate:") {
                    rates.start(web.clone(), changing.clone(), request.into());
                } else if message.starts_with("profile:")
                    || message.starts_with("oem:")
                    || message.starts_with("brightness:")
                    || message.starts_with("charging:")
                {
                    control::change(&web, changing.clone(), &message);
                } else if let Some(json) = message.strip_prefix("drag:") {
                    if let Ok(rect) = serde_json::from_str(json) {
                        region.set(rect)
                    }
                } else if let Some(text) = message.strip_prefix("export:") {
                    export_report(&w, &web, text.to_owned());
                } else if let Some(text) = message.strip_prefix("copy:") {
                    let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
                    clipboard.set_text(text);
                    clipboard.store();
                } else if let Some(json) = message.strip_prefix("save:") {
                    if save(json).is_err() {
                        if let Some(v) = web.upgrade() {
                            v.evaluate_javascript(
                                "notify('saveError')",
                                None,
                                None,
                                None::<&gio::Cancellable>,
                                |_| {},
                            );
                        }
                    }
                }
            }
        }
    });
    assert!(manager.register_script_message_handler("ui"));
    view.connect_context_menu(|_, _, _, _| true);
    view.load_html(&document(), None);
    window.add(&view);
    window.show_all();
    (window, view)
}

fn toggle_maximized(window: &gtk::ApplicationWindow) {
    if window.is_maximized() {
        window.unmaximize()
    } else {
        window.maximize()
    }
}

mod brightness;
mod control;
mod desktop;
mod probe;
mod profiles;
mod rates;
fn main() -> glib::ExitCode {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--rate-trial")) {
        return rates::guard(&std::env::args().nth(2).unwrap_or_default());
    }
    if std::env::args_os()
        .skip(1)
        .eq([std::ffi::OsString::from("probe")])
    {
        probe::run();
        return glib::ExitCode::SUCCESS;
    }
    gdk::set_allowed_backends("wayland,x11");
    glib::set_prgname(Some(ID));
    glib::set_application_name(NAME);
    let app = gtk::Application::new(Some(ID), Default::default());
    app.connect_activate(activate);
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use webkit2gtk::{SnapshotOptions, SnapshotRegion};

    // Run once per GDK backend, with an isolated XDG_CONFIG_HOME.
    #[test]
    #[ignore = "requires a graphical desktop"]
    fn desktop() {
        gtk::init().unwrap();
        let app = gtk::Application::new(Some(ID), gio::ApplicationFlags::NON_UNIQUE);
        app.register(None::<&gio::Cancellable>).unwrap();
        save("{broken").unwrap();
        assert!(settings().is_null());
        let (w, v) = create_window(&app);
        let ctx = glib::MainContext::default();
        ctx.block_on(async {
            let wait = |ms| glib::timeout_future(std::time::Duration::from_millis(ms));
            let run = |script: &str| v.evaluate_javascript_future(script, None, None);
            while v.is_loading() {
                wait(25).await;
            }
            for _ in 0..60 {
                if run("historyPoints.length >= 2").await.unwrap().to_string()=="true"{break}
                wait(100).await;
            }
            let healthy = run("window.__mcdDebug()")
                .await.unwrap().to_string();
            assert_eq!(healthy, "[2,[]]", "browser debug: {healthy}");
            println!("{}",run("JSON.stringify([data.profile,data.cpu_load,data.cpu_temp,data.power.batteries.length,data.gpus.length])").await.unwrap());
            println!(
                "{}",
                run("app.backend+' '+innerWidth+'x'+innerHeight")
                    .await
                    .unwrap()
            );
            assert_eq!(
                run("document.querySelectorAll('.tile').length")
                    .await
                    .unwrap()
                    .to_string(),
                "6"
            );
            let screenshots = std::env::var_os("CARBON_SHOTS").map(PathBuf::from);
            if let Some(dir) = screenshots {
                fs::create_dir_all(&dir).unwrap();
                if let Some(file) = std::env::var_os("MECHREVO_CURVE_PREVIEW") {
                    let draft = curves::read(&PathBuf::from(file)).unwrap();
                    run(&format!("importCurve({});true",serde_json::to_string(&draft).unwrap())).await.unwrap();
                }
                for id in ["home", "system","caps", "power", "mode","cpu","gpu", "curve","auto","display","additional", "light", "settings", "console","report","search","zh-light"] {
                    let script=if id=="zh-light"{"prefs.lang='zh-CN';prefs.theme='bright';go('home');true".to_string()}else{format!("go('{id}');true")};
                    run(&script).await.unwrap();
                    if id=="home"{run("$('.tile').focus();true").await.unwrap();}
                    if id=="curve" {run("$('[data-point=\"4\"]')?.click();true").await.unwrap();}
                    wait(260).await;
                    let surface = v
                        .snapshot_future(SnapshotRegion::Visible, SnapshotOptions::NONE)
                        .await
                        .unwrap();
                    let (width, height) = (v.allocated_width(), v.allocated_height());
                    let scale = v.scale_factor();
                    gdk::pixbuf_get_from_surface(&surface, 0, 0, width * scale, height * scale)
                        .unwrap()
                        .scale_simple(width, height, gtk::gdk_pixbuf::InterpType::Bilinear)
                        .unwrap()
                        .savev(dir.join(format!("{id}.png")), "png", &[])
                        .unwrap();
                    if id=="curve" {run("curveAction('reset');true").await.unwrap();}
                }
            }
            for (width, height) in [(1280, 810), (1280, 720), (950, 650), (860, 540), (640, 480)] {
                w.resize(width, height);
                wait(160).await;
                let result = run(include_str!("desktop-test.js"))
                    .await
                    .unwrap()
                    .to_string();
                assert_eq!(result, "ok");
            }
            let path = preferences();
            let stored: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(stored["lang"], "zh-CN");
            assert_eq!(settings(),stored);
            assert_eq!(stored["motion"],true);
            run("go('curve');importCurve({version:1,source:'test',cpu:[{up:55,down:48,duty:61}],gpu:[]});$('[data-action=\"saveCurve\"]').click();true").await.unwrap();
            for _ in 0..50 {
                if run("pendingCurve===null && !dirtyCurve()").await.unwrap().to_string()=="true" {break;}
                wait(20).await;
            }
            assert_eq!(curves::initial()["cpu"][0]["duty"],61);
            v.load_html(&document(), None);
            wait(100).await;
            while v.is_loading() {wait(25).await;}
            assert_eq!(run("go('cool');$('[data-point]').getAttribute('aria-valuenow')").await.unwrap().to_string(),"61");
            run("go('auto');true").await.unwrap();
            wait(100).await;
            assert_eq!(settings()["coolingTab"],"auto");
            v.load_html(&document(), None);
            wait(100).await;
            while v.is_loading() {wait(25).await;}
            assert_eq!(run("go('cool');page").await.unwrap().to_string(),"auto");
            fs::remove_file(path.with_file_name("curves.json")).unwrap();
            fs::remove_file(&path).unwrap();
            fs::remove_dir(path.parent().unwrap()).unwrap();
            w.close();
        });
    }
}
mod curves;
mod monitor;
mod oem;
