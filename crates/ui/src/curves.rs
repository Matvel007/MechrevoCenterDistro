//! Fan-curve editor and guarded controller apply path.
use gtk::{gio, glib, prelude::*};
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::Path};
use webkit2gtk::{WebView, WebViewExt};

const LIMIT: u64 = 256 * 1024;
const LEVELS: usize = 16; // UserFanTables JSON v1.5, not a hardware limit

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Point {
    up: Option<u8>,
    down: Option<u8>,
    duty: u8,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    version: u8,
    source: String,
    cpu: Vec<Point>,
    gpu: Vec<Point>,
}

#[derive(Deserialize)]
struct Level {
    #[serde(rename = "ID")]
    id: usize,
    #[serde(rename = "UpT")]
    up: u8,
    #[serde(rename = "DownT")]
    down: u8,
    #[serde(rename = "Duty")]
    duty: u8,
}

#[derive(Deserialize)]
struct Factory {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "CpuTemp_DefaultMaxLevel")]
    cpu_count: usize,
    #[serde(rename = "GpuTemp_DefaultMaxLevel")]
    gpu_count: usize,
    #[serde(rename = "CPU")]
    cpu: [Level; LEVELS],
    #[serde(rename = "GPU")]
    gpu: [Level; LEVELS],
}

fn channel(rows: [Level; LEVELS], count: usize) -> Option<Vec<Point>> {
    if count > LEVELS || rows.iter().enumerate().any(|(i, r)| i != r.id) {
        return None;
    }
    // Keep all 16 slots (255 = unused): the EC table is always 16 levels and
    // a draft built from only DefaultMaxLevel rows cannot be written back.
    Some(
        rows.into_iter()
            .map(|row| Point {
                up: (row.up != 255).then_some(row.up),
                down: (row.down != 255).then_some(row.down),
                duty: row.duty,
            })
            .collect(),
    )
}

fn pad(mut points: Vec<Point>) -> Vec<Point> {
    while points.len() < LEVELS {
        points.push(Point {
            up: None,
            down: None,
            duty: 0,
        });
    }
    points
}

fn validate(mut d: Draft) -> Option<Draft> {
    if d.version != 1
        || d.source.len() > 256
        || d.source.chars().any(char::is_control)
        || d.cpu.len().max(d.gpu.len()) > LEVELS
        || d.cpu
            .iter()
            .chain(&d.gpu)
            .any(|p| p.duty > 100 || p.up == Some(255) || p.down == Some(255))
    {
        return None;
    }
    // Older local saves may contain only the active levels. The EC table is
    // fixed at 16 rows, so pad unused rows instead of blocking Apply forever.
    d.cpu = pad(d.cpu);
    d.gpu = pad(d.gpu);
    Some(d)
}

fn decode(bytes: &[u8]) -> Option<Draft> {
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    if let Ok(local) = serde_json::from_slice::<Draft>(bytes) {
        return validate(local);
    }
    let f: Factory = serde_json::from_slice(bytes).ok()?;
    if f.cpu_count == 0 && f.gpu_count == 0 {
        return None;
    }
    validate(Draft {
        version: 1,
        source: f.name,
        cpu: channel(f.cpu, f.cpu_count)?,
        gpu: channel(f.gpu, f.gpu_count)?,
    })
}

pub(super) fn read(path: &Path) -> Option<Draft> {
    if !path.is_file() {
        return None;
    }
    let mut bytes = vec![];
    fs::File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    decode(&bytes)
}

fn path() -> std::path::PathBuf {
    super::preferences().with_file_name("curves.json")
}

pub(super) fn initial() -> serde_json::Value {
    let file = path();
    if matches!(file.try_exists(), Ok(false)) {
        return serde_json::Value::Null;
    }
    read(&file).map_or(serde_json::Value::Bool(false), |draft| {
        serde_json::json!(draft)
    })
}

// Original Control Center presets are editor seeds, not EC readback.
fn templates_from(dir: &Path) -> serde_json::Value {
    let mut result = serde_json::json!({});
    for (mode, name) in [
        ("power-saver", "Office"),
        ("balanced", "Gaming"),
        ("performance", "Turbo"),
    ] {
        let source = format!("DefaultFanTable_{name}");
        if let Some(mut draft) = read(&dir.join(format!("{source}.json")))
            .filter(|d| d.source == source && !(d.cpu.is_empty() && d.gpu.is_empty()))
        {
            draft.source = name.into();
            result[mode] = serde_json::json!(draft);
        }
    }
    result
}

pub(super) fn templates() -> serde_json::Value {
    templates_from(
        &glib::user_data_dir()
            .join(super::NAME)
            .join("UserFanTables"),
    )
}

pub(super) fn store(file: &Path, json: &str) -> Option<()> {
    if json.len() as u64 > LIMIT {
        return None;
    }
    let draft = validate(serde_json::from_str(json).ok()?)?;
    let bytes = serde_json::to_vec(&draft).ok()?;
    glib::file_set_contents(file, &bytes).ok()?;
    (fs::read(file).ok()? == bytes).then_some(())
}

fn callback(web: &glib::WeakRef<WebView>, script: &str) {
    if let Some(view) = web.upgrade() {
        view.evaluate_javascript(script, None, None, None::<&gio::Cancellable>, |_| {});
    }
}

pub(super) fn save(parent: &gtk::ApplicationWindow, web: &glib::WeakRef<WebView>, json: &str) {
    let dialog = gtk::FileChooserNative::new(
        Some(super::NAME),
        Some(parent),
        gtk::FileChooserAction::Save,
        None,
        None,
    );
    dialog.set_current_name("mechrevo-curve.json");
    dialog.set_do_overwrite_confirmation(true);
    dialog.set_modal(true);
    let filter = gtk::FileFilter::new();
    filter.add_pattern("*.json");
    filter.add_pattern("*.JSON");
    dialog.add_filter(filter);
    let web = web.clone();
    let json = json.to_owned();
    glib::MainContext::default().spawn_local(async move {
        if dialog.run_future().await != gtk::ResponseType::Accept {
            callback(&web, "curveSaved(null)");
            return;
        }
        let file = dialog.filename();
        let ok = gio::spawn_blocking(move || file.is_some_and(|p| store(&p, &json).is_some()))
            .await
            .unwrap_or(false);
        callback(&web, &format!("curveSaved({ok})"));
    });
}

pub(super) fn apply(web: &glib::WeakRef<WebView>, json: &str) {
    let web = web.clone();
    let json = json.to_owned();
    let request_id = super::logging::request_id();
    super::logging::event(
        "fan_curve_apply_start",
        serde_json::json!({"request_id": request_id}),
    );
    glib::MainContext::default().spawn_local(async move {
        let result = match gio::spawn_blocking(move || super::oem::apply_curve(&json)).await {
            Ok(result) => result,
            Err(_error) => {
                super::logging::event(
                    "fan_curve_apply_error",
                    serde_json::json!({"request_id": request_id, "kind": "worker_panic"}),
                );
                super::logging::event(
                    "fan_curve_apply_finish",
                    serde_json::json!({"request_id": request_id, "ok": false, "kind": "worker_panic"}),
                );
                Err("fanWriteFailed")
            }
        };
        super::logging::event(
            "fan_curve_apply_finish",
            serde_json::json!({"request_id": request_id, "ok": result.is_ok()}),
        );
        let script = match result {
            Ok(()) => "curveApplied('curveApplied')".to_owned(),
            Err(key) => format!("curveApplied('{key}')"),
        };
        callback(&web, &script);
    });
}

pub(super) fn boost(web: &glib::WeakRef<WebView>, enabled: bool) {
    let web = web.clone();
    let request_id = super::logging::request_id();
    super::logging::event(
        "fan_boost_start",
        serde_json::json!({"request_id": request_id, "enabled": enabled}),
    );
    glib::MainContext::default().spawn_local(async move {
        let ok = match gio::spawn_blocking(move || super::oem::boost(enabled)).await {
            Ok(ok) => ok,
            Err(_error) => {
                super::logging::event(
                    "fan_boost_error",
                    serde_json::json!({"request_id": request_id, "kind": "worker_panic"}),
                );
                super::logging::event(
                    "fan_boost_finish",
                    serde_json::json!({"request_id": request_id, "ok": false, "kind": "worker_panic"}),
                );
                false
            }
        };
        super::logging::event(
            "fan_boost_finish",
            serde_json::json!({"request_id": request_id, "ok": ok}),
        );
        callback(&web, &format!("boostDone({ok})"));
    });
}

pub(super) fn restore(web: &glib::WeakRef<WebView>) {
    let web = web.clone();
    let request_id = super::logging::request_id();
    super::logging::event(
        "fan_restore_start",
        serde_json::json!({"request_id": request_id}),
    );
    glib::MainContext::default().spawn_local(async move {
        let result = match gio::spawn_blocking(super::oem::restore_fan_auto).await {
            Ok(result) => result,
            Err(_error) => {
                super::logging::event(
                    "fan_restore_error",
                    serde_json::json!({"request_id": request_id, "kind": "worker_panic"}),
                );
                super::logging::event(
                    "fan_restore_finish",
                    serde_json::json!({"request_id": request_id, "ok": false, "kind": "worker_panic"}),
                );
                Err("fanRestoreFailed")
            }
        };
        super::logging::event(
            "fan_restore_finish",
            serde_json::json!({"request_id": request_id, "ok": result.is_ok()}),
        );
        let script = match result {
            Ok(()) => "curveRestored('fanRestored')".to_owned(),
            Err(key) => format!("curveRestored('{key}')"),
        };
        callback(&web, &script);
    });
}

pub(super) fn open(parent: &gtk::ApplicationWindow, web: &glib::WeakRef<WebView>) {
    let dialog = gtk::FileChooserNative::new(
        Some(super::NAME),
        Some(parent),
        gtk::FileChooserAction::Open,
        None,
        None,
    );
    let filter = gtk::FileFilter::new();
    filter.add_pattern("*.json");
    filter.add_pattern("*.JSON");
    dialog.add_filter(filter);
    dialog.set_modal(true);
    let web = web.clone();
    glib::MainContext::default().spawn_local(async move {
        if dialog.run_future().await != gtk::ResponseType::Accept {
            return;
        }
        let file = dialog.filename();
        let draft = gio::spawn_blocking(move || file.and_then(|p| read(&p)))
            .await
            .ok()
            .flatten();
        let json = serde_json::to_string(&draft).unwrap();
        callback(&web, &format!("importCurve({json})"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_keeps_thresholds_without_copying_power_settings() {
        let rows: Vec<_> = (0..LEVELS)
            .map(|i| serde_json::json!({"ID":i,"UpT":40+i,"DownT":255,"Duty":30+i}))
            .collect();
        let unused: Vec<_> = (0..LEVELS)
            .map(|i| serde_json::json!({"ID":i,"UpT":255,"DownT":255,"Duty":50}))
            .collect();
        let mut input = serde_json::json!({"Name":"test","PL1":"50","CpuTemp_DefaultMaxLevel":3,
            "GpuTemp_DefaultMaxLevel":0,"CPU":rows,"GPU":unused});
        let draft = decode(input.to_string().as_bytes()).unwrap();
        assert_eq!(draft.gpu.len(), LEVELS);
        assert!(draft.gpu.iter().all(|p| p.up.is_none()));
        assert_eq!(draft.cpu.len(), LEVELS);
        assert_eq!(draft.cpu[2].up, Some(42));
        assert_eq!(draft.cpu[15].up, Some(55));
        assert_eq!(draft.cpu[0].down, None);
        assert!(!serde_json::to_string(&draft).unwrap().contains("PL1"));
        input["CPU"][1]["ID"] = 0.into();
        assert!(decode(input.to_string().as_bytes()).is_none());
    }

    #[test]
    fn legacy_short_local_curve_is_padded_to_16() {
        let input = serde_json::json!({"version":1,"source":"old",
            "cpu":[{"up":0,"down":48,"duty":0},{"up":80,"down":70,"duty":90}],
            "gpu":[{"up":0,"down":48,"duty":0}]});
        let draft = decode(input.to_string().as_bytes()).unwrap();
        assert_eq!(draft.cpu.len(), LEVELS);
        assert_eq!(draft.gpu.len(), LEVELS);
        assert_eq!(draft.cpu[1].up, Some(80));
        assert!(draft.cpu[2].up.is_none());
        assert!(draft.gpu[1].up.is_none());
    }

    #[test]
    fn loads_named_local_presets_and_rejects_mismatched_sources() {
        let dir = std::env::temp_dir().join(format!(
            "mechrevo-curves-{}-{}",
            std::process::id(),
            "templates"
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let rows: Vec<_> = (0..LEVELS)
            .map(|i| {
                serde_json::json!({
                    "ID": i,
                    "UpT": if i == 0 { 0 } else { 255 },
                    "DownT": 255,
                    "Duty": 50
                })
            })
            .collect();
        let table = |name: &str| {
            serde_json::json!({
                "Name": name,
                "CpuTemp_DefaultMaxLevel": 1,
                "GpuTemp_DefaultMaxLevel": 1,
                "CPU": rows.clone(),
                "GPU": rows.clone()
            })
            .to_string()
        };
        fs::write(
            dir.join("DefaultFanTable_Gaming.json"),
            table("DefaultFanTable_Gaming"),
        )
        .unwrap();
        fs::write(dir.join("DefaultFanTable_Office.json"), table("NotOffice")).unwrap();
        let loaded = templates_from(&dir);
        assert_eq!(loaded["balanced"]["source"], "Gaming");
        assert_eq!(loaded["balanced"]["cpu"].as_array().unwrap().len(), 16);
        assert!(loaded.get("power-saver").is_none());
        assert!(loaded.get("performance").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn all_supplied_tables() {
        let Some(dir) = std::env::var_os("MECHREVO_TEST_TABLES") else {
            return;
        };
        let mut count = 0;
        for folder in fs::read_dir(dir).unwrap().flatten() {
            for entry in fs::read_dir(folder.path()).unwrap().flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|s| s == "json") {
                    assert!(read(&path).is_some(), "{path:?}");
                    count += 1;
                }
            }
        }
        assert!(count > 0);
        println!("Imported {count} tables");
    }
}
