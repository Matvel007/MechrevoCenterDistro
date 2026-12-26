//! Fan-table validation and capability reporting.
//! Validation is deliberately independent from the EC writer. A valid JSON
//! table is not evidence that this firmware accepts the same layout.
use serde::Deserialize;

const LEVELS: usize = 16;

#[derive(Debug, Deserialize)]
struct Point {
    up: Option<u8>,
    down: Option<u8>,
    duty: u8,
}

#[derive(Debug, Deserialize)]
struct Draft {
    version: u8,
    #[allow(dead_code)]
    source: String,
    cpu: Vec<Point>,
    gpu: Vec<Point>,
}

fn channel(points: &[Point]) -> Result<(), &'static str> {
    if points.len() != LEVELS {
        return Err("fanCurveNeeds16Levels");
    }
    if points
        .iter()
        .any(|p| p.duty > 100 || p.up.is_some_and(|v| v > 254) || p.down.is_some_and(|v| v > 254))
    {
        return Err("fanCurveRange");
    }
    Ok(())
}

pub fn validate(json: &str) -> Result<(), &'static str> {
    let draft: Draft = serde_json::from_str(json).map_err(|_| "fanCurveInvalid")?;
    if draft.version != 1 {
        return Err("fanCurveVersion");
    }
    channel(&draft.cpu)?;
    channel(&draft.gpu)?;
    Err("fanWriteUnverified")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(cpu: usize, gpu: usize) -> String {
        let point = || serde_json::json!({"up": 50, "down": 45, "duty": 50});
        serde_json::json!({
            "version": 1, "source": "test",
            "cpu": (0..cpu).map(|_| point()).collect::<Vec<_>>(),
            "gpu": (0..gpu).map(|_| point()).collect::<Vec<_>>()
        })
        .to_string()
    }

    #[test]
    fn validates_hardware_shape_before_refusing_unverified_write() {
        assert_eq!(validate(&draft(16, 16)), Err("fanWriteUnverified"));
        assert_eq!(validate(&draft(8, 16)), Err("fanCurveNeeds16Levels"));
        assert_eq!(validate(&draft(16, 15)), Err("fanCurveNeeds16Levels"));
        let mut value: serde_json::Value = serde_json::from_str(&draft(16, 16)).unwrap();
        value["cpu"][3]["duty"] = 101.into();
        assert_eq!(validate(&value.to_string()), Err("fanCurveRange"));
    }
}
