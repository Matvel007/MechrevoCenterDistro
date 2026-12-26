//! Linux LED class inventory. Zone discovery never implies write access.
use crate::{attribute, entries, name, number, text, Feature};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize)]
pub struct Zone {
    pub device: String,
    pub kind: &'static str,
    pub color: &'static str,
    pub channels: Vec<String>,
}

fn function(id: &str) -> Option<&'static str> {
    let tail = id.rsplit(':').next()?;
    // Both function enumerators (-N) and LED class name collisions (_N).
    let key = tail
        .rsplit_once(['-', '_'])
        .filter(|(_, suffix)| suffix.parse::<u32>().is_ok())
        .map_or(tail, |(key, _)| key);
    match key {
        "kbd_backlight" => Some("keyboard"),
        "lightbar" | "light_bar" => Some("lightBar"),
        "logo" => Some("lightLogo"),
        "hinge" => Some("lightHinge"),
        "touchpad" | "touchpad_backlight" => Some("lightTouchpad"),
        // uniwill-acpi.c: uniwill_led_init registers its lightbar as
        // rgb:status. Other status LEDs may be unrelated indicators.
        "status" if id.starts_with("uniwill:rgb:") => Some("lightBar"),
        _ => None,
    }
}

pub fn scan(root: &Path, features: &mut Vec<Feature>) -> Vec<Zone> {
    let mut zones = Vec::new();
    for dir in entries(&root.join("sys/class/leds")) {
        let id = name(&dir);
        let Some(kind) = function(id) else { continue };
        let channels: Vec<_> = text(dir.join("multi_index"))
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let color = match channels.as_slice() {
            [] if dir.join("multi_index").exists() || dir.join("multi_intensity").exists() => {
                "lightUnknown"
            }
            [] => match id.rsplit(':').nth(1) {
                Some("rgb") => "lightRgb",
                Some("multi") => "lightMulti",
                Some(
                    "white" | "red" | "green" | "blue" | "amber" | "yellow" | "purple" | "cyan"
                    | "orange" | "violet" | "lime" | "pink",
                ) => "lightMono",
                _ => "lightUnknown",
            },
            [_] => "lightMono",
            _ if ["red", "green", "blue"]
                .iter()
                .all(|c| channels.iter().any(|v| v == c)) =>
            {
                "lightRgb"
            }
            _ => "lightMulti",
        };
        let brightness = dir.join("brightness");
        let percent = number(dir.join("max_brightness"))
            .filter(|max| *max > 0)
            .and_then(|max| {
                number(&brightness)
                    .filter(|v| *v <= max)
                    .map(|v| 100. * v as f64 / max as f64)
            });
        features.push(Feature {
            device: id.into(),
            operation: kind,
            access: attribute(&brightness),
            percent,
        });
        zones.push(Zone {
            device: id.into(),
            kind,
            color,
            channels,
        });
    }
    zones
}
