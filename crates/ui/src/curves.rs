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
pub(super) fn templates() -> serde_json::Value {
    let dir = glib::user_data_dir()
        .join(super::NAME)
        .join("UserFanTables");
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

fn store(file: &Path, json: &str) -> Option<()> {
    if json.len() as u64 > LIMIT {
        return None;
    }
    let draft = validate(serde_json::from_str(json).ok()?)?;
    let bytes = serde_json::to_vec(&draft).ok()?;
    fs::create_dir_all(file.parent()?).ok()?;
    glib::file_set_contents(file, &bytes).ok()?;
    (fs::read(file).ok()? == bytes).then_some(())
}

fn callback(web: &glib::WeakRef<WebView>, script: &str) {
    if let Some(view) = web.upgrade() {
        view.evaluate_javascript(script, None, None, None::<&gio::Cancellable>, |_| {});
    }
}

pub(super) fn save(web: &glib::WeakRef<WebView>, json: &str) {
    let web = web.clone();
    let json = json.to_owned();
    glib::MainContext::default().spawn_local(async move {
        let ok = gio::spawn_blocking(move || store(&path(), &json).is_some())
            .await
            .unwrap_or(false);
        callback(&web, &format!("curveSaved({ok})"));
    });
}

pub(super) fn apply(web: &glib::WeakRef<WebView>, json: &str) {
    let web = web.clone();
    let json = json.to_owned();
    glib::MainContext::default().spawn_local(async move {
        let result = gio::spawn_blocking(move || super::oem::apply_curve(&json))
            .await
            .unwrap_or(Err("fanWriteFailed"));
        let script = match result {
            Ok(()) => "curveApplied('curveApplied')".to_owned(),
            Err(key) => format!("curveApplied('{key}')"),
        };
        callback(&web, &script);
    });
}

pub(super) fn restore(web: &glib::WeakRef<WebView>) {
    let web = web.clone();
    glib::MainContext::default().spawn_local(async move {
        let result = gio::spawn_blocking(super::oem::restore_fan_auto)
            .await
            .unwrap_or(Err("fanRestoreFailed"));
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
