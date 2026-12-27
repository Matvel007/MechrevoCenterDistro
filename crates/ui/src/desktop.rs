use crate::{preferences, ID, NAME};
use gtk::{gio, glib, prelude::*};
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};
use webkit2gtk::{WebView, WebViewExt};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const ITEM: &str = "/StatusNotifierItem";
const MENU: &str = "/Menu";

fn tray_label(id: &str) -> String {
    let lang = fs::read(preferences().with_file_name("ui.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["lang"].as_str().map(str::to_owned))
        .unwrap_or_else(|| "en".into());
    let xml = match lang.as_str() {
        "ru" => include_str!("../../../locales/ru.xml"),
        "de" => include_str!("../../../locales/de.xml"),
        "es" => include_str!("../../../locales/es.xml"),
        "fr" => include_str!("../../../locales/fr.xml"),
        "zh-CN" => include_str!("../../../locales/zh-CN.xml"),
        _ => include_str!("../../../locales/en.xml"),
    };
    roxmltree::Document::parse(xml)
        .ok()
        .and_then(|doc| {
            doc.descendants()
                .find(|n| n.attribute("id") == Some(id))
                .and_then(|node| node.text())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| id.to_owned())
}

type MenuNode = (i32, HashMap<String, glib::Variant>, Vec<glib::Variant>);

fn menu_layout() -> (u32, MenuNode) {
    let startup_active = startup_read().map(|state| state.enabled).unwrap_or(false);
    let item = |id: i32, label: String, kind: Option<&str>, checked: Option<bool>| {
        let mut properties = HashMap::new();
        properties.insert("label".to_owned(), label.to_variant());
        properties.insert("enabled".to_owned(), true.to_variant());
        properties.insert("visible".to_owned(), true.to_variant());
        if let Some(kind) = kind {
            properties.insert("type".to_owned(), kind.to_variant());
        }
        if let Some(checked) = checked {
            properties.insert("toggle-type".to_owned(), "checkmark".to_variant());
            properties.insert("toggle-state".to_owned(), (checked as i32).to_variant());
        }
        (id, properties, Vec::<glib::Variant>::new())
    };
    let children = vec![
        item(1, tray_label("trayShow"), None, None).to_variant(),
        item(2, String::new(), Some("separator"), None).to_variant(),
        item(3, tray_label("trayAutostart"), None, Some(startup_active)).to_variant(),
        item(4, tray_label("trayEnabled"), None, Some(true)).to_variant(),
        item(5, String::new(), Some("separator"), None).to_variant(),
        item(6, tray_label("trayExit"), None, None).to_variant(),
    ];
    let root = (0i32, HashMap::<String, glib::Variant>::new(), children);
    (1u32, root)
}

fn menu_event(
    id: i32,
    web: &glib::SendWeakRef<WebView>,
    window: &glib::SendWeakRef<gtk::ApplicationWindow>,
) {
    match id {
        1 => {
            if let Some(window) = window.upgrade() {
                window.present();
            }
        }
        3 => script(
            &web.upgrade()
                .map(|view| view.downgrade())
                .unwrap_or_default(),
            &format!(
                "trayMenuAction('startup',{})",
                !startup_read().map(|state| state.enabled).unwrap_or(false)
            ),
        ),
        4 => script(
            &web.upgrade()
                .map(|view| view.downgrade())
                .unwrap_or_default(),
            "trayMenuAction('tray',false)",
        ),
        6 => {
            if let Some(window) = window.upgrade() {
                if let Some(app) = window.application() {
                    app.quit();
                }
            }
        }
        _ => {}
    }
}

fn startup_path() -> PathBuf {
    let base = if cfg!(test) {
        std::env::temp_dir().join(format!("{NAME}-autostart-test-{}", std::process::id()))
    } else {
        glib::user_config_dir()
    };
    base.join("autostart").join(format!("{ID}.desktop"))
}

fn entry(exe: &Path, start_in_tray: bool) -> Option<String> {
    let path = exe.to_str()?;
    if !exe.is_absolute() || path.contains(char::is_control) {
        return None;
    }
    let mut quoted = String::new();
    for c in path.chars() {
        match c {
            '%' => quoted.push('%'),
            '\\' => quoted.push_str(r"\\\"),
            '"' | '$' | '`' => quoted.push_str(r"\\"),
            _ => {}
        }
        quoted.push(c);
    }
    let extra = if start_in_tray { " --tray" } else { "" };
    Some(format!("[Desktop Entry]\nType=Application\nName={NAME}\nExec=\"{quoted}\"{extra}\nIcon={ID}\nTerminal=false\n"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StartupState {
    enabled: bool,
    tray: bool,
}

fn startup_read() -> Option<StartupState> {
    let path = startup_path();
    let exe = std::env::current_exe().ok()?;
    let plain = entry(&exe, false)?;
    let tray = entry(&exe, true)?;
    match fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() => {
            let content = fs::read_to_string(&path).ok()?;
            if content == plain {
                Some(StartupState {
                    enabled: true,
                    tray: false,
                })
            } else if content == tray {
                Some(StartupState {
                    enabled: true,
                    tray: true,
                })
            } else {
                None
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(StartupState {
            enabled: false,
            tray: false,
        }),
        _ => None,
    }
}

// Only manage the exact entry we created. Respect edits made in desktop settings.
fn startup_set(enabled: bool, start_in_tray: bool) -> Option<StartupState> {
    let path = startup_path();
    let exe = std::env::current_exe().ok()?;
    let current = startup_read()?;
    if !enabled {
        if current.enabled {
            fs::remove_file(&path).ok()?;
        }
        return startup_read();
    }
    let content = entry(&exe, start_in_tray)?;
    let parent = path.parent()?;
    fs::create_dir_all(parent).ok()?;
    let temp = parent.join(format!(".{ID}.desktop.tmp"));
    {
        use std::io::Write;
        let mut file = fs::File::create(&temp).ok()?;
        if file.write_all(content.as_bytes()).is_err() {
            let _ = fs::remove_file(&temp);
            return None;
        }
    }
    if fs::rename(&temp, &path).is_err() {
        let _ = fs::remove_file(&temp);
        return None;
    }
    let state = startup_read()?;
    (state.enabled && state.tray == start_in_tray).then_some(state)
}

async fn call_with_flags(
    bus: &gio::DBusConnection,
    name: &str,
    path: &str,
    interface: &str,
    method: &str,
    args: glib::Variant,
    flags: gio::DBusCallFlags,
) -> Option<glib::Variant> {
    bus.call_future(
        Some(name),
        path,
        interface,
        method,
        Some(&args),
        None,
        flags,
        1500,
    )
    .await
    .ok()
}

async fn call(
    bus: &gio::DBusConnection,
    name: &str,
    path: &str,
    interface: &str,
    method: &str,
    args: glib::Variant,
) -> Option<glib::Variant> {
    call_with_flags(
        bus,
        name,
        path,
        interface,
        method,
        args,
        gio::DBusCallFlags::NO_AUTO_START,
    )
    .await
}

async fn call_startable(
    bus: &gio::DBusConnection,
    name: &str,
    path: &str,
    interface: &str,
    method: &str,
    args: glib::Variant,
) -> Option<glib::Variant> {
    call_with_flags(
        bus,
        name,
        path,
        interface,
        method,
        args,
        gio::DBusCallFlags::NONE,
    )
    .await
}

fn notification_flags(want_alerts: bool) -> gio::DBusCallFlags {
    if want_alerts {
        gio::DBusCallFlags::NONE
    } else {
        gio::DBusCallFlags::NO_AUTO_START
    }
}

async fn watcher(bus: &gio::DBusConnection) -> Option<HashMap<String, glib::Variant>> {
    let reply = call(
        bus,
        WATCHER,
        "/StatusNotifierWatcher",
        "org.freedesktop.DBus.Properties",
        "GetAll",
        (WATCHER,).to_variant(),
    )
    .await?;
    let (props,) = reply.get::<(HashMap<String, glib::Variant>,)>()?;
    props
        .get("IsStatusNotifierHostRegistered")?
        .get::<bool>()?
        .then_some(props)
}

async fn registered(bus: &gio::DBusConnection) -> bool {
    let Some(name) = bus.unique_name() else {
        return false;
    };
    watcher(bus)
        .await
        .and_then(|p| p.get("RegisteredStatusNotifierItems")?.get::<Vec<String>>())
        .is_some_and(|items| items.contains(&format!("{name}{ITEM}")))
}

async fn register(
    window: glib::WeakRef<gtk::ApplicationWindow>,
    web: glib::WeakRef<WebView>,
) -> Option<gio::DBusConnection> {
    // Private connection: closing it removes only this item from the watcher.
    let address =
        gio::dbus_address_get_for_bus_sync(gio::BusType::Session, None::<&gio::Cancellable>)
            .ok()?;
    let bus = gio::DBusConnection::for_address_future(
        &address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
    )
    .await
    .ok()?;
    let info = gio::DBusNodeInfo::for_xml(r#"<node><interface name="org.kde.StatusNotifierItem">
      <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
      <method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
      <property name="Category" type="s" access="read"/>
      <property name="Id" type="s" access="read"/>
      <property name="Title" type="s" access="read"/>
      <property name="Status" type="s" access="read"/>
      <property name="IconName" type="s" access="read"/>
      <property name="ItemIsMenu" type="b" access="read"/>
      <property name="Menu" type="o" access="read"/>
    </interface></node>"#).ok()?;
    let menu_info = gio::DBusNodeInfo::for_xml(
        r#"<node><interface name="com.canonical.dbusmenu">
      <method name="GetLayout"><arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/><arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/></method>
      <method name="GetGroupProperties"><arg type="ai" direction="in"/><arg type="as" direction="in"/><arg type="a(ia{sv})" direction="out"/></method>
      <method name="Event"><arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="in"/><arg type="u" direction="in"/></method>
      <method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
      <property name="Version" type="u" access="read"/>
      <property name="TextDirection" type="s" access="read"/>
      <property name="Status" type="s" access="read"/>
      <property name="IconThemePath" type="s" access="read"/>
    </interface></node>"#,
    )
    .ok()?;
    let weak = glib::SendWeakRef::from(window);
    let menu_window = weak.clone();
    let menu_web = glib::SendWeakRef::from(web);
    bus.register_object(
        MENU,
        &menu_info.lookup_interface("com.canonical.dbusmenu")?,
        move |_, _, _, _, method, parameters, invocation| match method {
            "GetLayout" => {
                let (revision, node) = menu_layout();
                invocation.return_value(Some(&(revision, node).to_variant()));
            }
            "GetGroupProperties" => {
                invocation.return_value(Some(
                    &(Vec::<(i32, HashMap<String, glib::Variant>)>::new(),).to_variant(),
                ));
            }
            "AboutToShow" => invocation.return_value(Some(&(false,).to_variant())),
            "Event" => {
                if let Some((id, _, _, _)) = parameters.get::<(i32, String, glib::Variant, u32)>() {
                    menu_event(id, &menu_web, &menu_window);
                }
                invocation.return_value(None);
            }
            _ => invocation.return_value(None),
        },
        |_, _, _, _, key| match key {
            "Version" => 3u32.to_variant(),
            "TextDirection" => "ltr".to_variant(),
            "Status" => "normal".to_variant(),
            "IconThemePath" => "".to_variant(),
            _ => "".to_variant(),
        },
        |_, _, _, _, _, _| false,
    )
    .ok()?;
    bus.register_object(
        ITEM,
        &info.lookup_interface("org.kde.StatusNotifierItem")?,
        move |_, _, _, _, method, _parameters, invocation| {
            if let Some(window) = weak.upgrade() {
                if method != "ContextMenu" {
                    window.present();
                }
            }
            invocation.return_value(None);
        },
        |_, _, _, _, key| match key {
            "Category" => "Hardware".to_variant(),
            "Title" => NAME.to_variant(),
            "Status" => "Active".to_variant(),
            "ItemIsMenu" => false.to_variant(),
            "Menu" => glib::Variant::parse(Some(glib::VariantTy::OBJECT_PATH), "'/Menu'")
                .unwrap_or_else(|_| MENU.to_variant()),
            _ => ID.to_variant(),
        },
        |_, _, _, _, _, _| false,
    )
    .ok()?;
    call(
        &bus,
        WATCHER,
        "/StatusNotifierWatcher",
        WATCHER,
        "RegisterStatusNotifierItem",
        (ITEM,).to_variant(),
    )
    .await?;
    for _ in 0..5 {
        if registered(&bus).await {
            return Some(bus);
        }
        glib::timeout_future(std::time::Duration::from_millis(100)).await;
    }
    let _ = bus.close_future().await;
    None
}

async fn alert(message: String) -> bool {
    let Ok(bus) = gio::bus_get_future(gio::BusType::Session).await else {
        return false;
    };
    let hints = HashMap::<String, glib::Variant>::new();
    let escaped = glib::markup_escape_text(&message);
    let args = (
        NAME,
        0u32,
        ID,
        NAME,
        escaped.as_str(),
        Vec::<String>::new(),
        hints,
        -1i32,
    );
    call_startable(
        &bus,
        NOTIFICATIONS,
        "/org/freedesktop/Notifications",
        NOTIFICATIONS,
        "Notify",
        args.to_variant(),
    )
    .await
    .and_then(|v| v.get::<(u32,)>())
    .is_some_and(|(id,)| id != 0)
}

#[derive(Default)]
pub struct Desktop {
    tray: RefCell<Option<gio::DBusConnection>>,
    alerts: Cell<bool>,
    start_in_tray: Cell<bool>,
    launch_in_tray: Cell<bool>,
    busy: Cell<bool>,
}

#[cfg(test)]
pub async fn verify_tray(window: &gtk::ApplicationWindow, view: &WebView, state: &Desktop) {
    let run = |code: &str| view.evaluate_javascript_future(code, None, None);
    assert_eq!(
        run("go('settings');page").await.unwrap().to_string(),
        "settings"
    );
    let item = register(window.downgrade(), view.downgrade())
        .await
        .expect("tray host");
    let name = item.unique_name().unwrap();
    state.tray.replace(Some(item.clone()));
    window.close();
    glib::timeout_future(std::time::Duration::from_millis(200)).await;
    assert!(!window.is_visible() && registered(&item).await);
    let bus = gio::bus_get_future(gio::BusType::Session).await.unwrap();
    // Plasma only builds a tray menu when Menu is an object path and GetLayout
    // answers (u revision, (ia{sv}av) item) as two separate arguments.
    let menu = call(
        &bus,
        &name,
        ITEM,
        "org.freedesktop.DBus.Properties",
        "Get",
        ("org.kde.StatusNotifierItem", "Menu").to_variant(),
    )
    .await
    .expect("tray menu property");
    assert_eq!(
        menu.get::<(glib::Variant,)>().unwrap().0.type_().as_str(),
        "o"
    );
    let layout = call(
        &bus,
        &name,
        MENU,
        "com.canonical.dbusmenu",
        "GetLayout",
        (0i32, 1i32, Vec::<String>::new()).to_variant(),
    )
    .await
    .expect("tray menu layout");
    assert_eq!(layout.child_value(0).type_().as_str(), "u");
    assert_eq!(layout.child_value(1).type_().as_str(), "(ia{sv}av)");
    call(
        &bus,
        &name,
        ITEM,
        "org.kde.StatusNotifierItem",
        "Activate",
        (0i32, 0i32).to_variant(),
    )
    .await
    .expect("tray activation");
    assert!(window.is_visible());
    assert_eq!(
        run("page + ':' + document.querySelectorAll('.tile').length")
            .await
            .unwrap()
            .to_string(),
        "home:6"
    );
    state.tray.take();
    item.close_future().await.unwrap();
    assert!(alert(NAME.to_owned()).await);
    println!("StatusNotifier: hide, activate, Notify OK");
}

fn script(web: &glib::WeakRef<WebView>, code: &str) {
    if let Some(view) = web.upgrade() {
        view.evaluate_javascript(code, None, None, None::<&gio::Cancellable>, |_| {});
    }
}

impl Desktop {
    pub fn attach(
        window: &gtk::ApplicationWindow,
        web: glib::WeakRef<WebView>,
        launch_in_tray: bool,
    ) -> Rc<Self> {
        let state = Rc::new(Self::default());
        state.launch_in_tray.set(launch_in_tray);
        let close = state.clone();
        let hidden_view = web.clone();
        window.connect_delete_event(move |w, _| {
            if close.tray.borrow().as_ref().is_some_and(|b| !b.is_closed()) {
                w.hide();
                script(&hidden_view, "trayHome()");
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        let weak = window.downgrade();
        let watch = state.clone();
        glib::MainContext::default().spawn_local(async move {
            while weak.upgrade().is_some() {
                glib::timeout_future(std::time::Duration::from_secs(5)).await;
                let bus = watch.tray.borrow().clone();
                if let Some(bus) = bus {
                    if !registered(&bus).await && watch.tray.borrow().as_ref() == Some(&bus) {
                        watch.tray.take();
                        let _ = bus.close_future().await;
                        if let Some(w) = weak.upgrade() {
                            w.present();
                        }
                        script(&web, "trayLost()");
                    }
                }
            }
        });
        state
    }

    pub fn request(
        self: &Rc<Self>,
        window: &gtk::ApplicationWindow,
        web: glib::WeakRef<WebView>,
        request: &str,
    ) {
        if let Some(text) = request.strip_prefix("notify:") {
            if self.alerts.get() && !cfg!(test) {
                let text = text.to_owned();
                glib::MainContext::default().spawn_local(async move {
                    if !alert(text).await {
                        script(&web, "notify('noAlerts')");
                    }
                });
            }
            return;
        }
        if self.busy.replace(true) {
            return;
        }
        let state = self.clone();
        let window = window.downgrade();
        let request = request.to_owned();
        glib::MainContext::default().spawn_local(async move {
            let config = preferences().with_file_name("desktop.json");
            let stored: serde_json::Value = fs::read(&config)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            let mut error = "";
            let old_alerts = state.alerts.get();
            let want_alerts = match request.as_str() {
                "init" => stored["alerts"] == true,
                "alerts:on" => true,
                "alerts:off" => false,
                _ => old_alerts,
            };
            let bus = gio::bus_get_future(gio::BusType::Session).await.ok();
            let mut has_tray = false;
            let mut has_alerts = false;
            if let Some(bus) = bus {
                has_tray = watcher(&bus).await.is_some();
                has_alerts = call_with_flags(
                    &bus,
                    NOTIFICATIONS,
                    "/org/freedesktop/Notifications",
                    NOTIFICATIONS,
                    "GetCapabilities",
                    ().to_variant(),
                    notification_flags(want_alerts),
                )
                .await
                .is_some();
            }
            let startup_change = match request.as_str() {
                "startup:on" => Some(true),
                "startup:off" => Some(false),
                _ => None,
            };
            let old_start_in_tray = state.start_in_tray.get();
            let want_start_in_tray = match request.as_str() {
                "init" => stored["startInTray"] == true,
                "startInTray:on" => true,
                "startInTray:off" => false,
                "tray:off" => false,
                _ => old_start_in_tray,
            };
            let want_tray = match request.as_str() {
                "init" => {
                    stored["tray"] == true || want_start_in_tray || state.launch_in_tray.get()
                }
                "tray:on" => true,
                "tray:off" => false,
                "startInTray:on" => true,
                _ => state.tray.borrow().is_some(),
            };
            let mut pending = None;
            if want_tray && state.tray.borrow().is_none() {
                if has_tray {
                    pending = register(window.clone(), web.clone()).await;
                }
                if pending.is_none() {
                    error = "noTray";
                    has_tray = false;
                    if request == "init" && state.launch_in_tray.get() {
                        if let Some(w) = window.upgrade() {
                            w.show_all();
                            w.present();
                        }
                    }
                }
            }
            if want_alerts && !has_alerts && request == "alerts:on" {
                error = "noAlerts";
            }
            let mut startup_state = startup_read();
            if let Some(enabled) = startup_change {
                startup_state = startup_set(enabled, want_start_in_tray);
                if startup_state.is_none() {
                    error = "startupFailed";
                }
            } else if error.is_empty()
                && matches!(
                    request.as_str(),
                    "startInTray:on" | "startInTray:off" | "tray:off"
                )
            {
                if matches!(startup_state,Some(s) if s.enabled) {
                    startup_state = startup_set(true, want_start_in_tray);
                    if startup_state.is_none() {
                        error = "startupFailed";
                    }
                }
            } else if request == "init"
                && want_start_in_tray
                && matches!(startup_state,Some(s) if s.enabled && !s.tray)
            {
                startup_state = startup_set(true, true).or(startup_state);
            }
            if error.is_empty()
                && matches!(
                    request.as_str(),
                    "tray:on"
                        | "tray:off"
                        | "startInTray:on"
                        | "startInTray:off"
                        | "alerts:on"
                        | "alerts:off"
                )
            {
                let data =
                    json!({"tray":want_tray,"startInTray":want_start_in_tray,"alerts":want_alerts})
                        .to_string();
                if fs::create_dir_all(config.parent().unwrap()).is_err()
                    || glib::file_set_contents(&config, data.as_bytes()).is_err()
                    || fs::read_to_string(&config).ok() != Some(data)
                {
                    error = "saveError";
                }
            }
            if error.is_empty() || request == "init" {
                state.alerts.set(want_alerts && has_alerts);
                if let Some(bus) = pending.take() {
                    state.tray.replace(Some(bus));
                }
                if !want_tray {
                    pending = state.tray.take();
                }
                state.start_in_tray.set(want_start_in_tray);
            }
            if let Some(bus) = pending {
                let _ = bus.close_future().await;
            }
            let status = json!({"startup":startup_state.map(|s| s.enabled).unwrap_or(false),
                "startInTray":state.start_in_tray.get(),"tray":state.tray.borrow().is_some(),
                "alerts":state.alerts.get(),"hasStartup":startup_state.is_some(),
                "hasTray":has_tray,"hasAlerts":has_alerts});
            state.busy.set(false);
            script(&web, &format!("desktopDone({status},'{error}')"));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_is_atomic_and_only_owns_its_entry() {
        let path = startup_path();
        let _ = fs::remove_file(&path);
        let empty = StartupState {
            enabled: false,
            tray: false,
        };
        let tray = StartupState {
            enabled: true,
            tray: true,
        };
        assert_eq!(startup_read(), Some(empty));
        assert_eq!(startup_set(true, true), Some(tray));
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("Type=Application"));
        assert!(content.contains("\" --tray\n"));
        // Migrate the entry created by the previous version without the flag.
        let exe = std::env::current_exe().unwrap();
        fs::write(&path, entry(&exe, false).unwrap()).unwrap();
        assert_eq!(
            startup_read(),
            Some(StartupState {
                enabled: true,
                tray: false
            })
        );
        assert_eq!(startup_set(true, true), Some(tray));
        assert!(fs::read_to_string(&path).unwrap().contains(" --tray"));
        // Never overwrite an entry edited by the user.
        fs::write(&path, "custom\n").unwrap();
        assert_eq!(startup_read(), None);
        assert_eq!(startup_set(true, false), None);
        assert_eq!(fs::read_to_string(&path).unwrap(), "custom\n");
        fs::write(&path, entry(&exe, false).unwrap()).unwrap();
        assert_eq!(startup_set(false, false), Some(empty));
        assert_eq!(startup_read(), Some(empty));
        let _ = fs::remove_dir_all(
            std::env::temp_dir().join(format!("{NAME}-autostart-test-{}", std::process::id())),
        );
    }

    #[test]
    fn notifications_activate_only_when_requested() {
        assert_eq!(
            notification_flags(true),
            gio::DBusCallFlags::NONE,
            "notifications must be activatable for notify: and alerts:on"
        );
        assert_eq!(
            notification_flags(false),
            gio::DBusCallFlags::NO_AUTO_START,
            "opening the app must not spawn a notification daemon"
        );
    }

    #[test]
    fn startup_rejects_relative_executables() {
        assert!(entry(Path::new("mechrevo"), false).is_none());
        assert!(entry(Path::new("mechrevo"), true).is_none());
        assert!(entry(Path::new("/usr/bin/mechrevo"), false)
            .unwrap()
            .contains("Exec=\""));
        assert!(entry(Path::new("/usr/bin/mechrevo"), true)
            .unwrap()
            .ends_with(" --tray\nIcon=io.github.Matvel007.MechrevoCenterDistro\nTerminal=false\n"));
    }
}
