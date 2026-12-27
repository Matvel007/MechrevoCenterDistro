use mechrevo_linux::{Access, Monitor, Snapshot};
use std::collections::HashMap;

pub fn run() {
    let prefs = super::settings();
    let languages = gtk::glib::language_names();
    let lang = prefs["lang"]
        .as_str()
        .filter(|s| matches!(*s, "ru" | "en" | "de" | "es" | "fr" | "zh-CN"))
        .or_else(|| languages.first().map(|s| s.as_str()))
        .unwrap_or("en");
    let mut monitor = Monitor::default();
    monitor.snapshot();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let snapshot = monitor.snapshot();
    println!(
        "{}",
        report(&snapshot, lang, super::monitor::active_profile().as_deref())
    );
}

fn report(s: &Snapshot, lang: &str, profile: Option<&str>) -> String {
    let xml = match lang.split(['_', '-', '.']).next() {
        Some("ru") => include_str!("../../../locales/ru.xml"),
        Some("de") => include_str!("../../../locales/de.xml"),
        Some("es") => include_str!("../../../locales/es.xml"),
        Some("fr") => include_str!("../../../locales/fr.xml"),
        Some("zh") => include_str!("../../../locales/zh-CN.xml"),
        _ => include_str!("../../../locales/en.xml"),
    };
    let doc = roxmltree::Document::parse(xml).unwrap();
    let strings: HashMap<_, _> = doc
        .descendants()
        .filter_map(|n| Some((n.attribute("id")?, n.text()?)))
        .collect();
    let t = |key: &str| strings[key];
    let value = |v: Option<&str>| v.unwrap_or(t("none")).replace(char::is_control, " ");
    let temp = |v: Option<f64>| v.map_or_else(|| t("none").into(), |v| format!("{v:.1} °C"));
    let mut out = vec![format!(
        "{} · {} {}",
        t("report"),
        super::NAME,
        super::VERSION
    )];
    let mut row = |k: &str, v: String| out.push(format!("{}: {v}", t(k)));
    row("model", value(s.model.as_deref()));
    row("os", value(s.os.as_deref()));
    row("kernel", value(s.kernel.as_deref()));
    row("bios", value(s.bios.as_deref()));
    row("cpu", value(s.cpu.as_deref()));
    row("temperature", temp(s.cpu_temp));
    row(
        "load",
        s.cpu_load
            .map_or_else(|| t("none").into(), |v| format!("{v:.1}%")),
    );
    let gib = |v: Option<u64>| {
        v.map_or_else(
            || t("none").into(),
            |v| t("gib").replace("{n}", &format!("{:.1}", v as f64 / 1073741824.)),
        )
    };
    row(
        "memory",
        format!("{} / {}", gib(s.used_bytes), gib(s.total_bytes)),
    );
    if s.gpus.is_empty() {
        row("gpu", t("unknown").into())
    }
    for g in &s.gpus {
        let state = if g.sleeping {
            t("sleeping").into()
        } else {
            temp(g.temp)
        };
        row("gpu", format!("{} · {state}", value(Some(&g.name))));
    }
    row(
        "power",
        t(match s.power.online {
            Some(true) => "ac",
            Some(false) => "dc",
            None => "none",
        })
        .into(),
    );
    row("linux", value(profile));
    if s.power.batteries.is_empty() {
        row("battery", t("noBattery").into())
    }
    for b in &s.power.batteries {
        row(
            "battery",
            format!(
                "{} · {}",
                value(Some(&b.id)),
                b.percent
                    .map_or_else(|| t("none").into(), |n| format!("{n}%"))
            ),
        );
        row(
            "wear",
            b.wear
                .map_or_else(|| t("none").into(), |n| format!("{n:.1}%")),
        );
        row("charging", value(b.charge_mode.as_deref()));
        if let Some(kind) = &b.charge_type {
            row("chargeType", value(Some(kind)));
        }
        if let Some(mode) = &b.behaviour {
            row("chargeBehaviour", value(Some(mode)));
        }
        for (key, n) in [("start", b.start), ("end", b.end)] {
            if let Some(n) = n {
                row(key, format!("{n}%"));
            }
        }
    }
    row("caps", t("accessInfo").into());
    if s.fans.is_empty() {
        row("fanSensors", t("noFans").into())
    }
    for f in &s.fans {
        row(
            "fanSensors",
            format!(
                "{} · {}",
                value(Some(&f.label)),
                f.rpm.map_or_else(
                    || t("none").into(),
                    |v| t("rpm").replace("{n}", &v.to_string())
                )
            ),
        );
    }
    for zone in &s.lighting {
        row(
            zone.kind,
            format!("{} · {}", value(Some(&zone.device)), t(zone.color)),
        );
    }
    for op in [
        "brightness",
        "keyboard",
        "platform",
        "start",
        "end",
        "charging",
    ] {
        let label = if op == "keyboard" {
            "keyboardLight"
        } else {
            op
        };
        let mut found = false;
        for f in s.features.iter().filter(|f| f.operation == op) {
            found = true;
            let access = t(match f.access {
                Access::Denied => "denied",
                Access::Unknown => "unknown",
                Access::ReadOnly => "readOnly",
                Access::Writable => "writable",
                Access::Authorize => "authorize",
            });
            row(label, format!("{} · {access}", value(Some(&f.device))));
        }
        if !found {
            row(label, t("unknown").into())
        }
    }
    out.join("\n")
}

#[test]
fn missing_inventory_is_explicit() {
    let s = Monitor::new(std::path::Path::new("/dev/null")).snapshot();
    for (lang, expected) in [
        ("ru_RU", "Нет данных"),
        ("zh-CN", "暂无数据"),
        ("de", "Nicht verfügbar"),
        ("es", "No disponible"),
        ("fr", "Indisponible"),
        ("pt_BR", "Unavailable"),
    ] {
        let text = report(&s, lang, None);
        assert!(text.contains(expected) && !text.contains("0%") && !text.contains("{n}"));
    }
}
