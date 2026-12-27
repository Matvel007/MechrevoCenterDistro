//! KScreen mode changes are trials. A separate process owns rollback even
//! when WebKit or the whole GTK process exits before confirmation.
use gtk::{gio, glib};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{ChildStdin, Command, Stdio},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};
use webkit2gtk::{WebView, WebViewExt};

const SECONDS: u64 = 15;
const FAILED: &str = "rateFailed";
const RESTORED: &str = "rateRestored";
const KEPT: &str = "rateKept";

#[derive(Debug, PartialEq)]
struct Screen {
    name: String,
    output: u64,
    width: u64,
    height: u64,
    modes: Vec<(u32, f64)>,
    active: u32,
}

fn provider() -> Option<(PathBuf, PathBuf)> {
    if !std::env::var("XDG_CURRENT_DESKTOP")
        .ok()?
        .split(':')
        .any(|s| s.eq_ignore_ascii_case("KDE"))
    {
        return None;
    }
    let timeout = super::control::find_program("timeout")?;
    let doctor = super::control::find_program("kscreen-doctor")?;
    Some((timeout, doctor))
}

fn run_doctor(provider: &(PathBuf, PathBuf), arg: &str) -> Option<Vec<u8>> {
    let result = Command::new(&provider.0)
        .args(["-k", "1", "3"])
        .arg(&provider.1)
        .arg(arg)
        .output()
        .ok()?;
    result.status.success().then_some(result.stdout)
}

fn doctor(arg: &str) -> Option<Vec<u8>> {
    run_doctor(&provider()?, arg)
}

impl Screen {
    fn read_result() -> Result<Self, &'static str> {
        let provider = provider().ok_or("kdeOnly")?;
        let output = run_doctor(&provider, "-j").ok_or("layout")?;
        let config = serde_json::from_slice(&output).map_err(|_| "layout")?;
        Self::parse(&config).ok_or("layout")
    }

    fn read() -> Option<Self> {
        Self::read_result().ok()
    }

    fn parse(config: &Value) -> Option<Self> {
        let enabled: Vec<_> = config["outputs"]
            .as_array()?
            .iter()
            .filter(|o| o["enabled"] == true)
            .collect();
        // KScreen::Output::Panel (kscreen/output.h). Never guess from output
        // order or change a mirrored display group as if it were independent.
        let out = if let [single] = enabled.as_slice() {
            *single
        } else {
            if enabled.iter().any(|o| {
                o["replicationSource"] != 0 || !o["clones"].as_array().is_some_and(Vec::is_empty)
            }) {
                return None;
            }
            let mut panels = enabled.iter().filter(|o| o["type"] == 7);
            let panel = *panels.next()?;
            if panels.next().is_some() {
                return None;
            }
            panel
        };
        if out["connected"] != true || out["followPreferredMode"] == true {
            return None;
        }
        let name = out["name"].as_str()?;
        if name.is_empty()
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return None;
        }
        let active = out["currentModeId"].as_str()?.parse().ok()?;
        let all = out["modes"].as_array()?;
        let size = &all.iter().find(|m| m["id"] == out["currentModeId"])?["size"];
        let (width, height) = (size["width"].as_u64()?, size["height"].as_u64()?);
        if width == 0 || height == 0 {
            return None;
        }
        let mut modes = Vec::new();
        for mode in all.iter().filter(|m| m["size"] == *size) {
            let id = mode["id"].as_str()?.parse::<u32>().ok()?;
            let hz = mode["refreshRate"].as_f64()?;
            if hz <= 0. || modes.iter().any(|&(other, _)| other == id) {
                return None;
            }
            modes.push((id, hz));
        }
        modes.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        Some(Self {
            name: name.into(),
            output: out["id"].as_u64()?,
            width,
            height,
            modes,
            active,
        })
    }

    fn token(&self) -> String {
        format!(
            "{}:{}:{}x{}:{}:{:?}",
            self.name, self.output, self.width, self.height, self.active, self.modes
        )
    }

    fn requested(mut self, request: &str) -> Option<Self> {
        let (token, id) = request.rsplit_once(':')?;
        let id = id.parse().ok()?;
        if token != self.token() || id == self.active || !self.modes.iter().any(|m| m.0 == id) {
            return None;
        }
        self.active = id;
        Some(self)
    }

    fn set(&self) -> bool {
        doctor(&format!("output.{}.mode.{}", self.name, self.active)).is_some()
    }
}

fn snapshot() -> Value {
    match Screen::read_result() {
        Ok(s) => json!({
            "token":s.token(), "active":s.active, "modes":s.modes, "name":s.name
        }),
        Err(reason) => json!({"unavailable": reason}),
    }
}

fn trial(request: &str) -> &'static str {
    let Some(mut target) = Screen::read() else {
        return FAILED;
    };
    let old = target.active;
    let Some(next) = target.requested(request) else {
        return FAILED;
    };
    target = next;
    let sent = target.set();
    let mut verified = false;
    for _ in 0..3 {
        if Screen::read().as_ref() == Some(&target) {
            verified = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    if sent && verified {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut answer = String::new();
            let _ = std::io::stdin().read_line(&mut answer);
            let _ = tx.send(answer);
        });
        // A broken parent pipe must not abort rollback.
        let _ = writeln!(std::io::stdout(), "ready");
        if rx.recv_timeout(Duration::from_secs(SECONDS)).as_deref() == Ok("keep\n") {
            return if Screen::read().as_ref() == Some(&target) {
                KEPT
            } else {
                FAILED
            };
        }
    }
    // Never override a later desktop change or a replacement output.
    if Screen::read().as_ref() != Some(&target) {
        return FAILED;
    }
    target.active = old;
    target.set();
    if Screen::read().as_ref() == Some(&target) {
        RESTORED
    } else {
        FAILED
    }
}

pub fn guard(request: &str) -> glib::ExitCode {
    let result = trial(request);
    let _ = writeln!(std::io::stdout(), "{result}");
    if result == FAILED {
        glib::ExitCode::FAILURE
    } else {
        glib::ExitCode::SUCCESS
    }
}

fn js(web: &glib::WeakRef<WebView>, script: &str) {
    if let Some(view) = web.upgrade() {
        view.evaluate_javascript(script, None, None, None::<&gio::Cancellable>, |_| {});
    }
}

#[derive(Default, Clone)]
pub struct Rates {
    reading: Rc<Cell<bool>>,
    answer: Rc<RefCell<Option<ChildStdin>>>,
}

impl Rates {
    pub fn query(&self, web: glib::WeakRef<WebView>) {
        if self.reading.replace(true) {
            super::logging::event("refresh_rate_query_skipped", json!({"reason": "busy"}));
            return;
        }
        let reading = self.reading.clone();
        glib::MainContext::default().spawn_local(async move {
            let request_id = super::logging::request_id();
            super::logging::event(
                "refresh_rate_query_started",
                json!({"request_id": request_id}),
            );
            let value = gio::spawn_blocking(snapshot).await.unwrap_or_default();
            reading.set(false);
            super::logging::event(
                "refresh_rate_query_finished",
                json!({
                    "request_id": request_id, "available": value.get("unavailable").is_none()
                }),
            );
            js(&web, &format!("showRates({value})"));
        });
    }

    pub fn finish(&self, keep: bool) {
        super::logging::event("refresh_rate_confirmation", json!({"keep": keep}));
        if let Some(mut pipe) = self.answer.borrow_mut().take() {
            if keep {
                let _ = writeln!(pipe, "keep");
            }
        }
    }

    pub fn start(&self, web: glib::WeakRef<WebView>, busy: Rc<Cell<bool>>, request: String) {
        let request_id = super::logging::request_id();
        super::logging::event(
            "refresh_rate_change_started",
            json!({
                "request_id": request_id, "requested_token": "[redacted]"
            }),
        );
        if busy.replace(true) {
            super::logging::event(
                "refresh_rate_change_finished",
                json!({
                    "request_id": request_id, "outcome": "busy"
                }),
            );
            js(&web, "rateDone('controlBusy')");
            return;
        }
        let rates = self.clone();
        glib::MainContext::default().spawn_local(async move {
            let launch = gio::spawn_blocking(move || {
                let mut child = Command::new(std::env::current_exe().ok()?)
                    .args(["--rate-trial", &request])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
                    .ok()?;
                let mut lines = BufReader::new(child.stdout.take()?).lines();
                let first = lines.next().and_then(Result::ok);
                Some((child, lines, first))
            })
            .await;
            let mut result = FAILED;
            if let Ok(Some((mut child, mut lines, first))) = launch {
                let ready = first.as_deref() == Some("ready");
                if ready && web.upgrade().is_some() {
                    *rates.answer.borrow_mut() = child.stdin.take();
                    js(&web, &format!("confirmRate({SECONDS})"));
                } else {
                    drop(child.stdin.take());
                }
                result = gio::spawn_blocking(move || {
                    let line = if ready {
                        lines.next().and_then(Result::ok)
                    } else {
                        first
                    };
                    let _ = child.wait();
                    match line.as_deref() {
                        Some(KEPT) => KEPT,
                        Some(RESTORED) => RESTORED,
                        _ => FAILED,
                    }
                })
                .await
                .unwrap_or(FAILED);
            }
            rates.finish(false);
            busy.set(false);
            super::logging::event("refresh_rate_change_finished", json!({
                "request_id": request_id, "result": result,
                "outcome": if result == KEPT { "success" } else if result == RESTORED { "restored" } else { "failed" }
            }));
            js(&web, &format!("rateDone('{result}')"));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_other_resolutions_and_stale_topology() {
        let output = json!({"connected":true,"enabled":true,"id":5,"name":"panel-7",
        "currentModeId":"4","modes":[
            {"id":"3","size":{"width":1280,"height":720},"refreshRate":75},
            {"id":"4","size":{"width":1920,"height":1080},"refreshRate":59.94},
            {"id":"5","size":{"width":1920,"height":1080},"refreshRate":120}
        ]});
        let mut config = json!({"outputs":[output]});
        let panel = Screen::parse(&config).unwrap();
        let token = panel.token();
        assert_eq!(panel.modes, [(4, 59.94), (5, 120.)]);
        assert!(panel.requested(&format!("{token}:3")).is_none());
        config["outputs"][0]["currentModeId"] = json!("5");
        assert!(Screen::parse(&config)
            .unwrap()
            .requested(&format!("{token}:4"))
            .is_none());
        config["outputs"].as_array_mut().unwrap().push(output);
        assert!(Screen::parse(&config).is_none());
    }

    #[test]
    fn extended_desktop_selects_only_an_independent_panel() {
        let mut config = json!({"outputs":[
            {"id":5,"enabled":true,"type":6,"clones":[],"replicationSource":0},
            {"id":9,"enabled":true,"connected":true,"name":"panel-3","type":7,
             "clones":[],"replicationSource":0,"currentModeId":"2","modes":[
             {"id":"2","size":{"width":1280,"height":720},"refreshRate":60}]}
        ]});
        assert_eq!(Screen::parse(&config).unwrap().output, 9);
        config["outputs"][0]["replicationSource"] = json!(9);
        assert!(Screen::parse(&config).is_none());
        config["outputs"][0]["replicationSource"] = json!(0);
        config["outputs"][0]["type"] = json!(7);
        assert!(Screen::parse(&config).is_none());
    }

    #[test]
    fn laptop_timeout() {
        let Ok(binary) = std::env::var("MECHREVO_VERIFY_RATE_BINARY") else {
            return;
        };
        let old = Screen::read().unwrap();
        let alt = old.modes.iter().find(|m| m.0 != old.active).unwrap();
        let mut child = Command::new(binary)
            .args(["--rate-trial", &format!("{}:{}", old.token(), alt.0)])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let first = lines.next().unwrap().unwrap();
        let during = Screen::read();
        // Keep stdin open so only the watchdog timeout can trigger rollback.
        let last = lines.next();
        let status = child.wait().unwrap();
        let after = Screen::read().unwrap();
        println!("Before: {old:?}; during: {during:?}; after: {after:?}");
        assert_eq!(after, old);
        assert_eq!(first, "ready");
        assert_eq!(during.unwrap().active, alt.0);
        assert_eq!(last.unwrap().unwrap(), RESTORED);
        assert!(status.success());
    }
}
